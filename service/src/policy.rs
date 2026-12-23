//! The owner's policy: what may be read, where, and until when.
//!
//! The file is loaded for every call, so editing or deleting it takes effect
//! on the next request without restarting anything.

use std::io::Read;
use std::path::{Component, Path, PathBuf};

use rustix::fs::{fstat, open, FileType, Mode, OFlags};
use serde::{Deserialize, Serialize};

use crate::clock;
use crate::fault::{Fault, Outcome};

const MAX_POLICY_BYTES: u64 = 256 * 1024;
const MAX_GRANTS: usize = 64;
const MAX_PROGRAMS: usize = 32;
/// No grant may outlive this, so a forgotten one always ends by itself.
pub const MAX_GRANT_SECONDS: i64 = 90 * 86_400;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
    List,
    Read,
    Search,
    Run,
    Write,
}

/// What happens when a client asks to change a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeMode {
    /// Keep it as a proposal until the owner approves it.
    Review,
    /// Make it at once. It can still be undone.
    Apply,
}

impl Capability {
    pub fn name(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Read => "read",
            Self::Search => "search",
            Self::Run => "run",
            Self::Write => "write",
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grant {
    pub id: String,
    pub root: PathBuf,
    pub capabilities: Vec<Capability>,
    /// Programs that `run` may start, as full paths under /usr.
    #[serde(default)]
    pub programs: Vec<String>,
    /// How `write` works. Without it, the owner reviews every change.
    #[serde(default)]
    pub changes: Option<ChangeMode>,
    pub expires_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub schema: u32,
    pub device_label: String,
    /// The emergency stop. When true, every call is refused.
    #[serde(default)]
    pub disabled: bool,
    #[serde(default)]
    pub allow_device_status: bool,
    /// Extra file or folder names to hide, on top of the built-in list.
    #[serde(default)]
    pub deny_names: Vec<String>,
    #[serde(default)]
    pub grants: Vec<Grant>,
}

impl Policy {
    pub fn load(path: &Path, now: i64) -> Outcome<Self> {
        let refuse = |why: &str| Fault::denied(format!("No access: {why}"));
        let fd = open(
            path,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map_err(|_| refuse("the policy file is missing or unreadable."))?;
        let stat = fstat(&fd).map_err(|_| refuse("the policy file cannot be checked."))?;
        if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile {
            return Err(refuse("the policy is not a regular file."));
        }
        if stat.st_uid != rustix::process::geteuid().as_raw() || stat.st_mode & 0o022 != 0 {
            return Err(refuse(
                "the policy must belong to this account and be writable only by it.",
            ));
        }
        let mut text = String::new();
        std::fs::File::from(fd)
            .take(MAX_POLICY_BYTES + 1)
            .read_to_string(&mut text)
            .map_err(|_| refuse("the policy is not readable text."))?;
        if text.len() as u64 > MAX_POLICY_BYTES {
            return Err(refuse("the policy file is too large."));
        }
        let policy: Self =
            serde_json::from_str(&text).map_err(|_| refuse("the policy file is not valid."))?;
        policy.validate(now).map_err(|why| refuse(&why))?;
        Ok(policy)
    }

    fn validate(&self, now: i64) -> Result<(), String> {
        if self.schema != 1 {
            return Err("the policy schema is not supported.".into());
        }
        if self.device_label.trim().is_empty() || self.device_label.chars().count() > 64 {
            return Err("the policy needs a device label of 1 to 64 characters.".into());
        }
        if self.grants.len() > MAX_GRANTS {
            return Err("the policy has too many grants.".into());
        }
        if self
            .deny_names
            .iter()
            .any(|name| name.is_empty() || name.contains('/'))
        {
            return Err("each denied name must be one file or folder name.".into());
        }
        for (index, grant) in self.grants.iter().enumerate() {
            grant.validate(now)?;
            if self
                .grants
                .iter()
                .take(index)
                .any(|other| other.id == grant.id)
            {
                return Err(format!("grant {} is listed twice.", grant.id));
            }
        }
        Ok(())
    }

    pub fn ensure_enabled(&self) -> Outcome<()> {
        if self.disabled {
            return Err(Fault::denied("The device owner has stopped all access."));
        }
        Ok(())
    }

    /// Find a live grant that carries every capability the call needs.
    pub fn grant(&self, id: &str, needs: &[Capability], now: i64) -> Outcome<&Grant> {
        self.ensure_enabled()?;
        let grant = self
            .grants
            .iter()
            .find(|grant| grant.id == id)
            .ok_or_else(|| Fault::denied("There is no such grant."))?;
        if grant.expired(now) {
            return Err(Fault::denied("That grant has expired."));
        }
        for need in needs {
            if !grant.capabilities.contains(need) {
                return Err(Fault::denied(format!(
                    "That grant does not allow {}.",
                    need.name()
                )));
            }
        }
        Ok(grant)
    }
}

impl Grant {
    pub fn change_mode(&self) -> ChangeMode {
        self.changes.unwrap_or(ChangeMode::Review)
    }

    pub fn expired(&self, now: i64) -> bool {
        clock::parse_utc(&self.expires_at).is_none_or(|end| end <= now)
    }

    fn validate(&self, now: i64) -> Result<(), String> {
        let id_ok = (1..=32).contains(&self.id.len())
            && self
                .id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        if !id_ok {
            return Err("grant ids use 1 to 32 lowercase letters, digits or hyphens.".into());
        }
        let id = &self.id;
        let mut parts = self.root.components();
        let rooted = parts.next() == Some(Component::RootDir);
        let names: Vec<_> = parts.collect();
        if !rooted || names.is_empty() || !names.iter().all(|c| matches!(c, Component::Normal(_))) {
            return Err(format!("grant {id} needs an absolute folder below /."));
        }
        if ["/proc", "/sys", "/dev"]
            .iter()
            .any(|top| self.root.starts_with(top))
        {
            return Err(format!("grant {id} points at a system interface."));
        }
        for name in &names {
            let Some(name) = name.as_os_str().to_str() else {
                return Err(format!("grant {id} has a folder name that is not text."));
            };
            if crate::access::is_sensitive(name) {
                return Err(format!("grant {id} points inside a protected folder."));
            }
        }
        if self.capabilities.is_empty() {
            return Err(format!("grant {id} allows nothing."));
        }
        let runs = self.capabilities.contains(&Capability::Run);
        if runs && !self.capabilities.contains(&Capability::Read) {
            return Err(format!("grant {id} allows run, which also needs read."));
        }
        if runs == self.programs.is_empty() || self.programs.len() > MAX_PROGRAMS {
            return Err(format!(
                "grant {id} needs both run and 1 to {MAX_PROGRAMS} programs, or neither."
            ));
        }
        let writes = self.capabilities.contains(&Capability::Write);
        if writes && !self.capabilities.contains(&Capability::Read) {
            return Err(format!("grant {id} allows write, which also needs read."));
        }
        if self.changes.is_some() && !writes {
            return Err(format!(
                "grant {id} says how to change files but does not allow write."
            ));
        }
        for program in &self.programs {
            let plain = program.strip_prefix("/usr/").is_some_and(|rest| {
                rest.split('/')
                    .all(|part| !part.is_empty() && part != "." && part != "..")
                    && !rest.contains('\0')
            });
            if !plain {
                return Err(format!(
                    "grant {id} needs programs as full paths under /usr."
                ));
            }
        }
        match clock::parse_utc(&self.expires_at) {
            None => Err(format!(
                "grant {id} needs an end time like 2026-12-31T00:00:00Z."
            )),
            Some(end) if end.saturating_sub(now) > MAX_GRANT_SECONDS => {
                Err(format!("grant {id} lasts longer than 90 days."))
            }
            Some(_) => Ok(()),
        }
    }
}
