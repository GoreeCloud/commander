//! Contained file access.
//!
//! The kernel enforces the boundary: every open goes through `openat2` with
//! `RESOLVE_BENEATH` and `RESOLVE_NO_SYMLINKS`, relative to a descriptor for
//! the granted folder. There is no check-then-open step to race against.

use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::time::{Duration, Instant};

use rustix::fs::{
    fstat, openat2, statat, AtFlags, Dir, FileType, Mode, OFlags, ResolveFlags, Stat, CWD,
};
use rustix::io::Errno;

use crate::commands::{join, Covered};
use crate::fault::{Fault, Outcome};
use crate::policy::Grant;

const MAX_PATH_BYTES: usize = 4_096;
const COVER_ENTRIES: usize = 500_000;
const COVER_ITEMS: usize = 4_000;
const COVER_TIME: Duration = Duration::from_secs(10);

const SENSITIVE_NAMES: &[&str] = &[
    ".ssh",
    ".gnupg",
    ".aws",
    ".azure",
    ".kube",
    ".docker",
    ".netrc",
    ".pgpass",
    ".npmrc",
    ".pypirc",
    ".git-credentials",
    ".password-store",
    ".vault-token",
    ".mozilla",
    ".env",
    ".envrc",
    ".bash_history",
    ".zsh_history",
    ".python_history",
    "keyrings",
    "shadow",
    "gshadow",
    "secrets",
];
const SENSITIVE_PREFIXES: &[&str] = &[".env.", "id_rsa", "id_ed25519", "id_ecdsa", "credentials"];
const SENSITIVE_SUFFIXES: &[&str] = &[
    ".pem",
    ".key",
    ".p12",
    ".pfx",
    ".kdbx",
    ".jks",
    ".keystore",
    ".age",
    ".gpg",
    ".ovpn",
    ".env",
];

/// True for names that usually hold credentials. No policy can turn this off.
pub fn is_sensitive(name: &str) -> bool {
    let name = name.to_lowercase();
    SENSITIVE_NAMES.contains(&name.as_str())
        || SENSITIVE_PREFIXES
            .iter()
            .any(|prefix| name.starts_with(prefix))
        || SENSITIVE_SUFFIXES
            .iter()
            .any(|suffix| name.ends_with(suffix))
}

#[derive(Debug)]
pub struct Scope {
    root: OwnedFd,
    extra: Vec<String>,
}

impl Scope {
    pub fn open(grant: &Grant, extra: &[String]) -> Outcome<Self> {
        Self::at(&grant.root, extra)
    }

    pub fn at(root: &Path, extra: &[String]) -> Outcome<Self> {
        let root = openat2(
            CWD,
            root,
            OFlags::PATH | OFlags::DIRECTORY | OFlags::CLOEXEC,
            Mode::empty(),
            ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_MAGICLINKS,
        )
        .map_err(|error| match error {
            Errno::NOENT | Errno::NOTDIR => Fault::unavailable("The granted folder is not there."),
            other => Fault::from_errno(other),
        })?;
        Ok(Self {
            root,
            extra: extra.iter().map(|name| name.to_lowercase()).collect(),
        })
    }

    pub fn root(&self) -> &OwnedFd {
        &self.root
    }

    pub fn hides(&self, name: &str) -> bool {
        is_sensitive(name) || self.extra.contains(&name.to_lowercase())
    }

    /// Clean a client path. The result is always relative to the grant.
    pub fn clean(&self, path: &str) -> Outcome<String> {
        if path.len() > MAX_PATH_BYTES || path.contains('\0') {
            return Err(Fault::invalid("That path is not usable."));
        }
        if path.starts_with('/') {
            return Err(Fault::invalid(
                "Give a path relative to the granted folder.",
            ));
        }
        let mut parts = Vec::new();
        for part in path.split('/') {
            match part {
                "" | "." => {}
                ".." => return Err(Fault::denied("That path leaves the granted folder.")),
                name if self.hides(name) => {
                    return Err(Fault::denied("That name is protected and is never shared."));
                }
                name => parts.push(name),
            }
        }
        Ok(if parts.is_empty() {
            ".".into()
        } else {
            parts.join("/")
        })
    }

    fn open_at(&self, clean: impl AsRef<OsStr>, flags: OFlags) -> Outcome<OwnedFd> {
        let resolve =
            ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_MAGICLINKS;
        let mut tries = 0;
        loop {
            match openat2(
                &self.root,
                clean.as_ref(),
                flags | OFlags::CLOEXEC,
                Mode::empty(),
                resolve,
            ) {
                Ok(fd) => return Ok(fd),
                // The kernel asks for a retry when a rename races the lookup.
                Err(Errno::AGAIN | Errno::INTR) if tries < 8 => tries += 1,
                Err(error) => return Err(Fault::from_errno(error)),
            }
        }
    }

    pub fn stat(&self, clean: &str) -> Outcome<Stat> {
        let fd = self.open_at(clean, OFlags::PATH)?;
        fstat(&fd).map_err(Fault::from_errno)
    }

    pub fn open_dir(&self, clean: impl AsRef<OsStr>) -> Outcome<OwnedFd> {
        self.open_at(clean, OFlags::RDONLY | OFlags::DIRECTORY)
    }

    /// Find everything below the grant that a sandboxed command must not see:
    /// protected names, and sockets or pipes that lead out of the sandbox.
    pub fn covered(&self) -> Outcome<Vec<Covered>> {
        let limit = || {
            Fault::new(
                "too_large",
                "That folder is too large to protect for a command.",
            )
        };
        let began = Instant::now();
        let mut found = Vec::new();
        let mut entries = 0_usize;
        let mut stack = vec![OsString::from(".")];
        while let Some(path) = stack.pop() {
            let fd = match self.open_dir(&path) {
                Ok(fd) => fd,
                Err(fault) if path == "." => return Err(fault),
                // The command runs as the same account, so it cannot open
                // this folder either. A folder that just vanished is fine.
                Err(fault) if fault.code == "denied" || fault.code == "not_found" => continue,
                Err(fault) => return Err(fault),
            };
            for entry in Dir::read_from(&fd).map_err(Fault::from_errno)? {
                let entry = entry.map_err(Fault::from_errno)?;
                let name = OsStr::from_bytes(entry.file_name().to_bytes());
                if name == "." || name == ".." {
                    continue;
                }
                entries += 1;
                if entries > COVER_ENTRIES
                    || found.len() > COVER_ITEMS
                    || began.elapsed() > COVER_TIME
                {
                    return Err(limit());
                }
                let kind = match statat(&fd, entry.file_name(), AtFlags::SYMLINK_NOFOLLOW) {
                    Ok(stat) => FileType::from_raw_mode(stat.st_mode),
                    Err(Errno::NOENT) => continue,
                    Err(error) => return Err(Fault::from_errno(error)),
                };
                let hidden = self.hides(&name.to_string_lossy());
                match kind {
                    // A link only leads to what the sandbox shows anyway.
                    FileType::Symlink => {}
                    FileType::Directory if hidden => found.push(Covered {
                        path: join(&path, name),
                        folder: true,
                    }),
                    FileType::Directory => stack.push(join(&path, name)),
                    FileType::RegularFile if !hidden => {}
                    _ => found.push(Covered {
                        path: join(&path, name),
                        folder: false,
                    }),
                }
            }
        }
        Ok(found)
    }

    pub fn open_file(&self, clean: &str) -> Outcome<OwnedFd> {
        require_file(&self.stat(clean)?)?;
        self.open_at(clean, OFlags::RDONLY | OFlags::NONBLOCK | OFlags::NOCTTY)
    }

    /// Read one regular file whole, or refuse it if it is larger than `limit`.
    pub fn read_file(&self, clean: &str, limit: u64) -> Outcome<Vec<u8>> {
        // Look first without opening for reading, so that devices, sockets
        // and pipes are never opened. NONBLOCK covers a swap in between.
        require_file(&self.stat(clean)?)?;
        let fd = self.open_at(clean, OFlags::RDONLY | OFlags::NONBLOCK | OFlags::NOCTTY)?;
        require_file(&fstat(fd.as_fd()).map_err(Fault::from_errno)?)?;
        let mut data = Vec::new();
        std::fs::File::from(fd)
            .take(limit.saturating_add(1))
            .read_to_end(&mut data)
            .map_err(|_| Fault::new("io_error", "The file could not be read."))?;
        if data.len() as u64 > limit {
            return Err(Fault::new(
                "too_large",
                format!("Files over {limit} bytes are not read."),
            ));
        }
        Ok(data)
    }
}

fn require_file(stat: &Stat) -> Outcome<()> {
    match FileType::from_raw_mode(stat.st_mode) {
        FileType::RegularFile => Ok(()),
        FileType::Directory => Err(Fault::invalid("That is a folder, not a file.")),
        _ => Err(Fault::denied("Only regular files can be read.")),
    }
}

pub fn kind_name(kind: FileType) -> &'static str {
    match kind {
        FileType::RegularFile => "file",
        FileType::Directory => "folder",
        FileType::Symlink => "link",
        _ => "other",
    }
}
