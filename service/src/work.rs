//! The work area: where a build may write.
//!
//! A command sees the granted folder with a private layer on top. Whatever it
//! writes, changes or deletes stays in that layer, so the real folder is never
//! touched. The layer is kept between commands, which makes repeated builds
//! fast. A finished file reaches the real folder only through `save_result`,
//! with the same review and undo as any other change.

use std::fs::{self, DirBuilder, File};
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

use rustix::fs::{flistxattr, flock, statvfs, FileType, FlockOperation};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::access::{kind_name, Scope};
use crate::changes::{private_file, private_folder};
use crate::clock;
use crate::fault::{Fault, Outcome};
use crate::policy::{Capability, Grant, Policy};
use crate::tools;

pub const NAMES: [&str; 3] = ["clear_work_area", "list_results", "save_result"];
pub const MAX_RESULT_BYTES: u64 = 64 * 1024 * 1024;
/// A build is stopped before the computer itself runs out of space.
const SPARE_BYTES: u64 = 2 * 1024 * 1024 * 1024;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ListArgs {
    grant: String,
    path: Option<String>,
    limit: Option<usize>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ClearArgs {
    grant: String,
}

fn failed<E>(_: E) -> Fault {
    Fault::unavailable("The work area cannot be used.")
}

/// Held by one command, or one request, at a time.
#[derive(Debug)]
pub struct Area {
    folder: PathBuf,
    limit: u64,
    _lock: File,
}

/// A file made by a command.
#[derive(Debug)]
pub struct Made {
    pub data: Vec<u8>,
    pub executable: bool,
}

impl Made {
    pub fn text(text: String) -> Self {
        Self {
            data: text.into_bytes(),
            executable: false,
        }
    }
}

impl Area {
    pub fn open(state: Option<&Path>, grant: &Grant) -> Outcome<Self> {
        let build = grant
            .build
            .as_ref()
            .ok_or_else(|| Fault::denied("That grant has no work area."))?;
        let area = Self::locked(state, grant, build.disk_bytes())?;
        if area
            .folder
            .canonicalize()
            .map_err(failed)?
            .starts_with(&grant.root)
        {
            return Err(Fault::denied(
                "The granted folder holds Commander's own files, so it cannot have a work area.",
            ));
        }
        let root = grant.root.as_os_str().as_encoded_bytes();
        let note = area.folder.join("root");
        match fs::read(&note) {
            Ok(before) if before == root => {}
            Ok(_) => {
                return Err(Fault::new(
                    "work_area_outdated",
                    "The work area belongs to another folder. Clear it first.",
                ));
            }
            Err(_) => area.reset(root)?,
        }
        Ok(area)
    }

    fn locked(state: Option<&Path>, grant: &Grant, limit: u64) -> Outcome<Self> {
        let folder = private_folder(state)?.join(format!("work-{}", grant.id));
        match DirBuilder::new().mode(0o700).create(&folder) {
            Err(error) if error.kind() != std::io::ErrorKind::AlreadyExists => {
                return Err(failed(error))
            }
            _ => {}
        }
        if !fs::symlink_metadata(&folder).map_err(failed)?.is_dir() {
            return Err(failed(()));
        }
        let lock = private_file(&folder.join("lock"), false).map_err(failed)?;
        flock(&lock, FlockOperation::NonBlockingLockExclusive)
            .map_err(|_| Fault::new("busy", "Another command is using this work area."))?;
        Ok(Self {
            folder,
            limit,
            _lock: lock,
        })
    }

    fn reset(&self, root: &[u8]) -> Outcome<()> {
        let note = self.folder.join("root");
        if note.exists() {
            fs::remove_file(&note).map_err(failed)?;
        }
        for name in ["upper", "scratch"] {
            let path = self.folder.join(name);
            remove_tree(&path).map_err(failed)?;
            DirBuilder::new().mode(0o700).create(path).map_err(failed)?;
        }
        // Written last: without it, the next use starts over.
        fs::write(note, root).map_err(failed)
    }

    /// The two folders an overlay needs. The second must be empty each time.
    pub fn layers(&self) -> Outcome<(PathBuf, PathBuf)> {
        let scratch = self.folder.join("scratch");
        remove_tree(&scratch).map_err(failed)?;
        DirBuilder::new()
            .mode(0o700)
            .create(&scratch)
            .map_err(failed)?;
        Ok((self.upper(), scratch))
    }

    fn upper(&self) -> PathBuf {
        self.folder.join("upper")
    }

    pub fn is_full(&self) -> bool {
        let free =
            statvfs(&self.folder).map_or(0, |disk| disk.f_bavail.saturating_mul(disk.f_frsize));
        free < SPARE_BYTES || size_of(&self.upper()) > self.limit
    }

    /// Read a file that a command made or changed.
    pub fn read(&self, path: &str, hidden: &[String]) -> Outcome<Made> {
        let scope = Scope::at(&self.upper(), hidden)?;
        let path = scope.clean(path)?;
        let stat = scope.stat(&path).map_err(|fault| match fault.code {
            "not_found" => Fault::new(
                "not_found",
                "No command has made or changed a file at that path.",
            ),
            _ => fault,
        })?;
        let file = scope.open_file(&path)?;
        // Such an entry holds only a note about a file, not its contents.
        let mut names = [0_u8; 4_096];
        let length = flistxattr(&file, &mut names).map_err(failed)?;
        if names
            .get(..length)
            .unwrap_or_default()
            .split(|b| *b == 0)
            .any(|name| name.ends_with(b"overlay.metacopy"))
        {
            return Err(Fault::unavailable(
                "That file is not stored completely in the work area.",
            ));
        }
        Ok(Made {
            data: scope.read_file(&path, MAX_RESULT_BYTES)?,
            executable: stat.st_mode & 0o100 != 0,
        })
    }
}

pub fn list(state: Option<&Path>, policy: &Policy, arguments: &Value, now: i64) -> Outcome<Value> {
    let a: ListArgs = ListArgs::deserialize(arguments)
        .map_err(|_| Fault::invalid("The arguments do not match this tool."))?;
    let limit = a.limit.unwrap_or(200);
    if !(1..=1_000).contains(&limit) {
        return Err(Fault::invalid("limit must be 1 to 1000."));
    }
    let grant = policy.grant(&a.grant, &[Capability::Run, Capability::Read], now)?;
    let area = Area::open(state, grant)?;
    let scope = Scope::at(&area.upper(), &policy.deny_names)?;
    let path = scope.clean(a.path.as_deref().unwrap_or("."))?;
    let found = tools::folder(&scope, &path)?;
    let entries: Vec<Value> = found
        .entries
        .iter()
        .take(limit)
        .map(|entry| {
            let kind = FileType::from_raw_mode(entry.stat.st_mode);
            // An overlay notes a deletion as a device numbered zero.
            let deleted = kind == FileType::CharacterDevice && entry.stat.st_rdev == 0;
            json!({
                "name": entry.name,
                "kind": if deleted { "deleted" } else { kind_name(kind) },
                "size": if kind == FileType::RegularFile { json!(entry.stat.st_size) } else { Value::Null },
                "changed": clock::format_utc(entry.stat.st_mtime)
            })
        })
        .collect();
    Ok(
        json!({"path": path, "entries": entries, "total": found.entries.len(), "protected_names_hidden": found.hidden}),
    )
}

pub fn clear(state: Option<&Path>, policy: &Policy, arguments: &Value, now: i64) -> Outcome<Value> {
    let a: ClearArgs = ClearArgs::deserialize(arguments)
        .map_err(|_| Fault::invalid("The arguments do not match this tool."))?;
    let grant = policy.grant(&a.grant, &[Capability::Run], now)?;
    let build = grant
        .build
        .as_ref()
        .ok_or_else(|| Fault::denied("That grant has no work area."))?;
    Area::locked(state, grant, build.disk_bytes())?
        .reset(grant.root.as_os_str().as_encoded_bytes())?;
    Ok(json!({"grant": grant.id, "state": "cleared"}))
}

fn size_of(folder: &Path) -> u64 {
    let mut total = 0_u64;
    let mut stack = vec![folder.to_owned()];
    while let Some(folder) = stack.pop() {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            let Ok(info) = fs::symlink_metadata(entry.path()) else {
                continue;
            };
            total = total.saturating_add(info.blocks().saturating_mul(512));
            if info.is_dir() {
                stack.push(entry.path());
            }
        }
    }
    total
}

/// Delete a folder of our own, even where a command took away our access.
/// Links are removed, never followed.
fn remove_tree(path: &Path) -> std::io::Result<()> {
    let info = match fs::symlink_metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        other => other?,
    };
    if !info.is_dir() || info.file_type().is_symlink() || info.file_type().is_char_device() {
        return fs::remove_file(path);
    }
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    for entry in fs::read_dir(path)? {
        remove_tree(&entry?.path())?;
    }
    fs::remove_dir(path)
}
