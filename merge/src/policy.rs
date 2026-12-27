//! The owner's policy: which projects may be merged into, and until when.
//! It is read again for every call.

use std::path::{Path, PathBuf};

use gc_commander::clock;
use gc_commander::fault::{Fault, Outcome};
use gc_commander::policy::{check_approvers, good_id, policy_text, Approver, MAX_GRANT_SECONDS};
use serde::{Deserialize, Serialize};

pub const GITHUB: &str = "https://api.github.com";
/// Whatever is in here decides which tests run, so it always counts as one.
const ALWAYS_GUARDED: &str = ".github/";
const MAX_GRANTS: usize = 64;

/// Both leave the main version with exactly the files that were tested.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    Merge,
    Squash,
}

impl Method {
    pub fn name(self) -> &'static str {
        match self {
            Self::Merge => "merge",
            Self::Squash => "squash",
        }
    }
}

fn main_branch() -> String {
    "main".into()
}

fn plain_merge() -> Method {
    Method::Merge
}

/// A website that Cloudflare Pages builds from the main version of the project.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Publishes {
    /// Where visitors see it, such as `www.example.com`.
    pub address: String,
    /// What the address of every trial version ends in, such as `garden.pages.dev`.
    pub preview: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grant {
    pub id: String,
    /// Owner and name, such as `GoreeCloud/commander`.
    pub repository: String,
    #[serde(default = "main_branch")]
    pub branch: String,
    #[serde(default = "plain_merge")]
    pub method: Method,
    /// Files and folders that protect the project, such as `scripts/`.
    #[serde(default)]
    pub guard: Vec<String>,
    /// Set this if a merge also changes a website that anyone can see.
    #[serde(default)]
    pub publishes: Option<Publishes>,
    pub expires_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub schema: u32,
    pub device_label: String,
    #[serde(default)]
    pub disabled: bool,
    /// Holds nothing but the key for GitHub.
    pub token_file: PathBuf,
    #[serde(default)]
    pub approvers: Vec<Approver>,
    #[serde(default)]
    pub grants: Vec<Grant>,
    /// Only for tests: a stand-in for GitHub on this computer.
    #[serde(default)]
    pub test_api: Option<String>,
}

fn good_name(name: &str) -> bool {
    (1..=100).contains(&name.len())
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

fn good_branch(name: &str) -> bool {
    (1..=100).contains(&name.len()) && name.split('/').all(good_name) && !name.contains("..")
}

fn good_address(name: &str) -> bool {
    name.len() <= 200
        && name.contains('.')
        && name.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && label
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
}

fn on_this_computer(api: &str) -> bool {
    api.strip_prefix("http://127.0.0.1:")
        .is_some_and(|port| port.parse::<u16>().is_ok_and(|port| port > 0))
}

impl Grant {
    pub fn expired(&self, now: i64) -> bool {
        clock::parse_utc(&self.expires_at).is_none_or(|end| end <= now)
    }

    /// Whether a file decides how the project is tested.
    pub fn guards(&self, path: &str) -> bool {
        std::iter::once(ALWAYS_GUARDED)
            .chain(self.guard.iter().map(String::as_str))
            .any(|guarded| {
                if guarded.ends_with('/') {
                    path.starts_with(guarded)
                } else {
                    path == guarded
                }
            })
    }

    fn validate(&self, now: i64) -> Result<(), String> {
        if !good_id(&self.id) {
            return Err("grant ids use 1 to 32 lowercase letters, digits or hyphens.".into());
        }
        let id = &self.id;
        let parts: Vec<_> = self.repository.split('/').collect();
        if parts.len() != 2 || !parts.iter().all(|part| good_name(part)) {
            return Err(format!("grant {id} needs a repository like OWNER/NAME."));
        }
        if !good_branch(&self.branch) {
            return Err(format!("grant {id} has an unusable branch name."));
        }
        if self
            .guard
            .iter()
            .any(|g| g.is_empty() || g.starts_with('/'))
        {
            return Err(format!("grant {id} has an unusable guarded path."));
        }
        if self.publishes.as_ref().is_some_and(|site| {
            !good_address(&site.address)
                || !good_address(&site.preview)
                || !site.preview.ends_with(".pages.dev")
        }) {
            return Err(format!("grant {id} has an unusable website."));
        }
        let end = clock::parse_utc(&self.expires_at)
            .ok_or_else(|| format!("grant {id} needs an end like 2026-12-31T00:00:00Z."))?;
        if end.saturating_sub(now) > MAX_GRANT_SECONDS {
            return Err(format!("grant {id} may last 90 days at most."));
        }
        Ok(())
    }
}

impl Policy {
    pub fn load(path: &Path, now: i64) -> Outcome<Self> {
        let refuse = |why: &str| Fault::denied(format!("No access: {why}"));
        let policy: Self = serde_json::from_str(&policy_text(path)?)
            .map_err(|_| refuse("the policy file is not valid."))?;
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
        if !self.token_file.is_absolute() {
            return Err("token_file must be a full path.".into());
        }
        if self
            .test_api
            .as_deref()
            .is_some_and(|api| !on_this_computer(api))
        {
            return Err("test_api may only name this computer.".into());
        }
        if self.grants.len() > MAX_GRANTS {
            return Err("the policy has too many grants.".into());
        }
        check_approvers(&self.approvers)?;
        for (index, grant) in self.grants.iter().enumerate() {
            grant.validate(now)?;
            if self
                .grants
                .iter()
                .take(index)
                .any(|other| other.id == grant.id || other.repository == grant.repository)
            {
                return Err(format!("grant {} is listed twice.", grant.id));
            }
        }
        Ok(())
    }

    pub fn ensure_enabled(&self) -> Outcome<()> {
        if self.disabled {
            return Err(Fault::denied("The owner has stopped all merges."));
        }
        Ok(())
    }

    fn live(&self, found: Option<&Grant>, now: i64) -> Outcome<Grant> {
        self.ensure_enabled()?;
        let grant = found
            .ok_or_else(|| Fault::denied("The owner did not allow merges in that project."))?;
        if grant.expired(now) {
            return Err(Fault::denied(
                "The owner's permission for that project has ended.",
            ));
        }
        Ok(grant.clone())
    }

    pub fn grant(&self, id: &str, now: i64) -> Outcome<Grant> {
        self.live(self.grants.iter().find(|grant| grant.id == id), now)
    }

    pub fn grant_for(&self, repository: &str, now: i64) -> Outcome<Grant> {
        let found = self
            .grants
            .iter()
            .find(|grant| grant.repository == repository);
        self.live(found, now)
    }

    pub fn api(&self) -> &str {
        self.test_api.as_deref().unwrap_or(GITHUB)
    }
}
