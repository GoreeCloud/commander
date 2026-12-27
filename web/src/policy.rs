//! The owner's policy: which domains and websites may be changed, and until
//! when. It is read again for every call.

use std::path::{Path, PathBuf};

use gc_commander::clock;
use gc_commander::fault::{Fault, Outcome};
use gc_commander::policy::{check_approvers, good_id, policy_text, Approver, MAX_GRANT_SECONDS};
use serde::Deserialize;

const MAX_GRANTS: usize = 16;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Domain {
    pub id: String,
    pub domain: String,
    /// Holds nothing but the two keys for Porkbun.
    pub keys_file: PathBuf,
    /// Names that something important needs, such as sign-in. The phone asks twice about them.
    #[serde(default)]
    pub careful: Vec<String>,
    pub expires_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Site {
    pub id: String,
    /// The name of the project at Cloudflare Pages.
    pub site: String,
    /// Holds nothing but the account and the key for Cloudflare.
    pub keys_file: PathBuf,
    pub expires_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub schema: u32,
    pub device_label: String,
    #[serde(default)]
    pub disabled: bool,
    #[serde(default)]
    pub approvers: Vec<Approver>,
    #[serde(default)]
    pub domains: Vec<Domain>,
    #[serde(default)]
    pub sites: Vec<Site>,
    /// Only for tests: a stand-in for both services on this computer.
    #[serde(default)]
    pub test_api: Option<String>,
}

fn on_this_computer(api: &str) -> bool {
    api.strip_prefix("http://127.0.0.1:")
        .is_some_and(|port| port.parse::<u16>().is_ok_and(|port| port > 0))
}

pub fn good_domain(name: &str) -> bool {
    let labels: Vec<_> = name.split('.').collect();
    name.len() <= 190
        && labels.len() >= 2
        && labels.iter().all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
}

pub fn good_site(name: &str) -> bool {
    (1..=63).contains(&name.len())
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

pub fn expired(end: &str, now: i64) -> bool {
    clock::parse_utc(end).is_none_or(|end| end <= now)
}

fn grant(id: &str, keys: &Path, end: &str, now: i64) -> Result<(), String> {
    if !good_id(id) {
        return Err("grant ids use 1 to 32 lowercase letters, digits or hyphens.".into());
    }
    if !keys.is_absolute() {
        return Err(format!("grant {id} needs a full path as keys_file."));
    }
    let end = clock::parse_utc(end)
        .ok_or_else(|| format!("grant {id} needs an end like 2026-12-31T00:00:00Z."))?;
    if end.saturating_sub(now) > MAX_GRANT_SECONDS {
        return Err(format!("grant {id} may last 90 days at most."));
    }
    Ok(())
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
        if self
            .test_api
            .as_deref()
            .is_some_and(|api| !on_this_computer(api))
        {
            return Err("test_api may only name this computer.".into());
        }
        if self.domains.len() + self.sites.len() > MAX_GRANTS {
            return Err("the policy has too many grants.".into());
        }
        check_approvers(&self.approvers)?;
        let mut seen = std::collections::BTreeSet::new();
        for d in &self.domains {
            grant(&d.id, &d.keys_file, &d.expires_at, now)?;
            if !good_domain(&d.domain) {
                return Err(format!("grant {} needs a domain like example.com.", d.id));
            }
            for name in &d.careful {
                if crate::dns::full_name(name, &d.domain).as_deref() != Some(name.as_str()) {
                    return Err(format!("grant {} has an unusable careful name.", d.id));
                }
            }
            if !seen.insert(&d.id) || !seen.insert(&d.domain) {
                return Err(format!("grant {} is listed twice.", d.id));
            }
        }
        for s in &self.sites {
            grant(&s.id, &s.keys_file, &s.expires_at, now)?;
            if !good_site(&s.site) {
                return Err(format!("grant {} needs the name of a Pages project.", s.id));
            }
            if !seen.insert(&s.id) {
                return Err(format!("grant {} is listed twice.", s.id));
            }
        }
        for (n, s) in self.sites.iter().enumerate() {
            if self.sites.iter().take(n).any(|other| other.site == s.site) {
                return Err(format!("grant {} is listed twice.", s.id));
            }
        }
        Ok(())
    }

    pub fn ensure_enabled(&self) -> Outcome<()> {
        if self.disabled {
            return Err(Fault::denied("The owner has stopped all of these changes."));
        }
        Ok(())
    }

    pub fn domain(&self, name: &str, now: i64) -> Outcome<&Domain> {
        self.ensure_enabled()?;
        let found = self
            .domains
            .iter()
            .find(|d| d.domain == name)
            .ok_or_else(|| Fault::denied("The owner did not allow changes to that domain."))?;
        if expired(&found.expires_at, now) {
            return Err(Fault::denied(
                "The owner's permission for that domain has ended.",
            ));
        }
        Ok(found)
    }

    pub fn site(&self, name: &str, now: i64) -> Outcome<&Site> {
        self.ensure_enabled()?;
        let found = self
            .sites
            .iter()
            .find(|s| s.site == name)
            .ok_or_else(|| Fault::denied("The owner did not allow changes to that website."))?;
        if expired(&found.expires_at, now) {
            return Err(Fault::denied(
                "The owner's permission for that website has ended.",
            ));
        }
        Ok(found)
    }
}
