//! DNS records at Porkbun: what is there, what one change would do, and the
//! change itself.

use std::net::{Ipv4Addr, Ipv6Addr};

use gc_commander::changes::digest;
use gc_commander::fault::{Fault, Outcome};
use gc_merge::web;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::policy::{Domain, Policy};

const PORKBUN: &str = "https://api.porkbun.com/api/json/v3";
/// Name server and signing records are missing on purpose: a mistake there takes the whole domain down.
const KINDS: [&str; 8] = ["A", "AAAA", "ALIAS", "CAA", "CNAME", "MX", "SRV", "TXT"];
const MIN_TTL: u32 = 600;
const MAX_TTL: u32 = 86_400;
const MAX_VALUE: usize = 2_048;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Add,
    Change,
    Remove,
}

impl Action {
    pub fn name(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Change => "change",
            Self::Remove => "remove",
        }
    }
}

/// What a name leads to, and for how long others may remember it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setting {
    pub value: String,
    pub ttl: u32,
    pub priority: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Rec {
    pub kind: String,
    pub name: String,
    pub setting: Setting,
    number: String,
}

/// One change, completely described.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DnsChange {
    pub domain: String,
    pub action: Action,
    pub kind: String,
    pub name: String,
    pub before: Option<Setting>,
    pub after: Option<Setting>,
    /// How many records the domain has now.
    pub records: usize,
    /// SHA-256 of every record with this name. If one of them changes, the approval counts no more.
    pub near: String,
    /// Why the phone asks twice.
    pub careful: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DnsArgs {
    pub domain: String,
    action: Action,
    #[serde(rename = "type")]
    kind: String,
    name: String,
    value: Option<String>,
    new_value: Option<String>,
    ttl: Option<u32>,
    priority: Option<u32>,
}

/// The complete name in small letters, if it belongs to this domain.
pub fn full_name(name: &str, domain: &str) -> Option<String> {
    let name = name.trim_end_matches('.').to_ascii_lowercase();
    if name == domain {
        return Some(name);
    }
    let own = name.strip_suffix(domain)?.strip_suffix('.')?;
    let good = |(place, label): (usize, &str)| {
        place == 0 && label == "*"
            || (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label.bytes().all(|b| {
                    b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_')
                })
    };
    (name.len() <= 253 && own.split('.').enumerate().all(good)).then_some(name)
}

fn good_host(value: &str) -> bool {
    let value = value.trim_end_matches('.');
    value.len() <= 253
        && value.contains('.')
        && value.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        })
}

/// Only values that make sense for their type, so nothing odd reaches the phone or Porkbun.
fn good_value(kind: &str, value: &str) -> bool {
    if value.is_empty()
        || value.len() > MAX_VALUE
        || value.trim() != value
        || !value.bytes().all(|b| (0x20..0x7f).contains(&b))
    {
        return false;
    }
    let words: Vec<_> = value.split(' ').collect();
    match kind {
        "A" => value.parse::<Ipv4Addr>().is_ok(),
        "AAAA" => value.parse::<Ipv6Addr>().is_ok(),
        "ALIAS" | "CNAME" | "MX" => good_host(value),
        "SRV" => {
            matches!(words.as_slice(), [weight, port, host] if weight.parse::<u16>().is_ok() && port.parse::<u16>().is_ok() && good_host(host))
        }
        "CAA" => words.len() >= 3 && words.first().is_some_and(|flag| flag.parse::<u8>().is_ok()),
        _ => true,
    }
}

fn ordered(kind: &str) -> bool {
    matches!(kind, "MX" | "SRV")
}

fn odd() -> Fault {
    Fault::unavailable("Porkbun gave an answer that makes no sense.")
}

fn same(rec: &Rec, kind: &str, name: &str, value: &str) -> bool {
    rec.kind == kind && rec.name == name && rec.setting.value == value
}

pub fn near(zone: &[Rec], name: &str) -> String {
    let mut lines: Vec<String> = zone
        .iter()
        .filter(|rec| rec.name == name)
        .map(|rec| json!([rec.kind, rec.setting]).to_string())
        .collect();
    lines.sort();
    digest(lines.join("\n").as_bytes())
}

fn mail(kind: &str, name: &str, settings: [Option<&Setting>; 2]) -> bool {
    kind == "MX"
        || name
            .split('.')
            .any(|label| matches!(label, "_dmarc" | "_domainkey" | "_mta-sts"))
        || settings.into_iter().flatten().any(|setting| {
            let value = setting.value.to_ascii_lowercase();
            ["v=spf1", "v=dmarc1", "v=dkim1", "v=stsv1"]
                .iter()
                .any(|start| value.trim_start_matches('"').starts_with(start))
        })
}

/// Why this change deserves a second thought, in words that the phone knows.
pub fn careful(grant: &Domain, change: &DnsChange) -> Vec<String> {
    let mut why = Vec::new();
    let settings = [change.before.as_ref(), change.after.as_ref()];
    if change.action == Action::Remove {
        why.push("remove");
    }
    if mail(&change.kind, &change.name, settings) {
        why.push("mail");
    }
    if change.name == grant.domain {
        why.push("main");
    }
    if change.name.starts_with("*.") {
        why.push("many");
    }
    if change.kind == "CAA" {
        why.push("certificates");
    }
    if grant.careful.contains(&change.name) {
        why.push("listed");
    }
    why.into_iter().map(str::to_owned).collect()
}

/// Turn what was asked into one exact change, or say why it cannot be made.
pub fn plan(grant: &Domain, zone: &[Rec], a: &DnsArgs) -> Outcome<DnsChange> {
    let kind = a.kind.to_ascii_uppercase();
    if !KINDS.contains(&kind.as_str()) {
        return Err(Fault::denied(format!(
            "Records of that type cannot be changed here. Possible are {}.",
            KINDS.join(", ")
        )));
    }
    let name = full_name(&a.name, &grant.domain).ok_or_else(|| {
        Fault::invalid(format!(
            "name must be complete and belong to {}.",
            grant.domain
        ))
    })?;
    if a.ttl.is_some_and(|ttl| !(MIN_TTL..=MAX_TTL).contains(&ttl)) {
        return Err(Fault::invalid(format!(
            "ttl must be from {MIN_TTL} to {MAX_TTL} seconds."
        )));
    }
    if a.priority.is_some() && !ordered(&kind) || a.priority.is_some_and(|p| p > 65_535) {
        return Err(Fault::invalid(
            "priority is only for MX and SRV, up to 65535.",
        ));
    }
    let usable = |value: &Option<String>, what: &str| -> Outcome<String> {
        let value = value
            .clone()
            .ok_or_else(|| Fault::invalid(format!("{what} is missing.")))?;
        if good_value(&kind, &value) {
            Ok(value)
        } else {
            Err(Fault::invalid(format!(
                "{what} is not possible for a record of type {kind}."
            )))
        }
    };
    let wrong = |what: &str| Fault::invalid(format!("Leave out {what} for this action."));
    let old = || -> Outcome<Setting> {
        let value = a
            .value
            .as_deref()
            .ok_or_else(|| Fault::invalid("value is missing."))?;
        let mut found = zone.iter().filter(|rec| same(rec, &kind, &name, value));
        match (found.next(), found.next()) {
            (Some(rec), None) => Ok(rec.setting.clone()),
            (None, _) => Err(Fault::new(
                "not_found",
                "There is no record with that type, name and value.",
            )),
            _ => Err(Fault::new(
                "conflict",
                "That record exists more than once. Remove the double at Porkbun first.",
            )),
        }
    };
    let (before, after) = match a.action {
        Action::Add => {
            if a.new_value.is_some() {
                return Err(wrong("new_value"));
            }
            let priority = if ordered(&kind) {
                Some(
                    a.priority
                        .ok_or_else(|| Fault::invalid("priority is missing."))?,
                )
            } else {
                None
            };
            let setting = Setting {
                value: usable(&a.value, "value")?,
                ttl: a.ttl.unwrap_or(MIN_TTL),
                priority,
            };
            (None, Some(setting))
        }
        Action::Change => {
            let before = old()?;
            let value = match &a.new_value {
                Some(_) => usable(&a.new_value, "new_value")?,
                None => before.value.clone(),
            };
            let after = Setting {
                value,
                ttl: a.ttl.unwrap_or(before.ttl),
                priority: a.priority.or(before.priority),
            };
            if after == before {
                return Err(Fault::invalid("That would change nothing."));
            }
            (Some(before), Some(after))
        }
        Action::Remove => {
            if a.new_value.is_some() || a.ttl.is_some() || a.priority.is_some() {
                return Err(wrong("new_value, ttl and priority"));
            }
            (Some(old()?), None)
        }
    };
    let stays = |rec: &&Rec| {
        before
            .as_ref()
            .is_none_or(|old| !same(rec, &kind, &name, &old.value))
    };
    if let Some(after) = &after {
        let mut others = zone.iter().filter(|rec| rec.name == name).filter(stays);
        if others
            .clone()
            .any(|rec| same(rec, &kind, &name, &after.value))
        {
            return Err(Fault::new("conflict", "That record exists already."));
        }
        // A name with an alias can hold nothing else.
        if a.action == Action::Add && others.any(|rec| kind == "CNAME" || rec.kind == "CNAME") {
            return Err(Fault::new(
                "conflict",
                "A CNAME cannot share its name with another record.",
            ));
        }
    }
    let mut change = DnsChange {
        domain: grant.domain.clone(),
        action: a.action,
        kind,
        near: near(zone, &name),
        name,
        before,
        after,
        records: zone.len(),
        careful: Vec::new(),
    };
    change.careful = careful(grant, &change);
    Ok(change)
}

/// Whether the new record is there and the old one is gone.
pub fn there(zone: &[Rec], change: &DnsChange) -> bool {
    let holds = |setting: &Setting| {
        zone.iter().any(|rec| {
            rec.kind == change.kind && rec.name == change.name && rec.setting == *setting
        })
    };
    change.after.as_ref().is_none_or(holds) && !change.before.as_ref().is_some_and(holds)
}

pub struct Porkbun {
    api: String,
    headers: Vec<String>,
}

/// The keys stay out of anything that is printed.
impl std::fmt::Debug for Porkbun {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Porkbun")
            .field("api", &self.api)
            .finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Keys {
    api_key: String,
    secret_api_key: String,
}

fn number(value: Option<&Value>) -> Option<u32> {
    match value? {
        Value::String(text) => text.parse().ok(),
        value => value.as_u64()?.try_into().ok(),
    }
}

impl Porkbun {
    pub fn new(policy: &Policy, grant: &Domain) -> Outcome<Self> {
        let what = "The key for Porkbun";
        let keys: Keys = serde_json::from_str(&web::private_text(&grant.keys_file, what)?)
            .map_err(|_| Fault::unavailable(format!("{what} does not look like one.")))?;
        let good = |key: &str| {
            (20..=200).contains(&key.len())
                && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        };
        if !good(&keys.api_key) || !good(&keys.secret_api_key) {
            return Err(Fault::unavailable(format!(
                "{what} does not look like one."
            )));
        }
        Ok(Self {
            api: policy
                .test_api
                .as_ref()
                .map_or_else(|| PORKBUN.to_owned(), |api| format!("{api}/porkbun")),
            headers: vec![
                format!("X-API-Key: {}", keys.api_key),
                format!("X-Secret-API-Key: {}", keys.secret_api_key),
                "Accept: application/json".into(),
                "User-Agent: gc-web".into(),
            ],
        })
    }

    fn send(
        &self,
        method: &str,
        path: &str,
        body: Option<&Value>,
        once: Option<&str>,
    ) -> Outcome<Value> {
        let mut headers = self.headers.clone();
        headers.extend(once.map(|key| format!("Idempotency-Key: {key}")));
        let (status, answer) = web::request(
            "Porkbun",
            method,
            &format!("{}{path}", self.api),
            &headers,
            body,
        )?;
        if status == 200 && answer.get("status").and_then(Value::as_str) == Some("SUCCESS") {
            return Ok(answer);
        }
        Err(match status {
            400..=499 => Fault::new("refused", "Porkbun refused it."),
            _ => Fault::unavailable("Porkbun did not answer as expected."),
        })
    }

    /// Every record, and the same as Porkbun wrote it.
    pub fn zone(&self, domain: &str) -> Outcome<(Vec<Rec>, Value)> {
        let mut answer = self.send("GET", &format!("/dns/retrieve/{domain}"), None, None)?;
        let raw = answer.get_mut("records").map(Value::take).ok_or_else(odd)?;
        let zone = raw
            .as_array()
            .ok_or_else(odd)?
            .iter()
            .map(|rec| {
                let text = |key: &str| rec.get(key).and_then(Value::as_str).ok_or_else(odd);
                let kind = text("type")?.to_owned();
                Ok(Rec {
                    name: text("name")?.trim_end_matches('.').to_ascii_lowercase(),
                    setting: Setting {
                        value: text("content")?.to_owned(),
                        ttl: number(rec.get("ttl")).ok_or_else(odd)?,
                        priority: if ordered(&kind) {
                            Some(number(rec.get("prio")).ok_or_else(odd)?)
                        } else {
                            None // Porkbun sends a meaningless 0 for the others
                        },
                    },
                    number: match rec.get("id") {
                        Some(Value::String(id))
                            if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) =>
                        {
                            id.clone()
                        }
                        Some(Value::Number(id)) => id.to_string(),
                        _ => return Err(odd()),
                    },
                    kind,
                })
            })
            .collect::<Outcome<Vec<Rec>>>()?;
        if zone.is_empty() {
            return Err(odd()); // a working domain always has its name servers
        }
        Ok((zone, raw))
    }

    /// Porkbun's own look at whether it may change this domain at all.
    pub fn preflight(&self, domain: &str) -> Outcome<()> {
        let answer = self.send("GET", &format!("/dns/preflight/{domain}"), None, None)?;
        let none = |key: &str| match answer.get(key) {
            None | Some(Value::Null) => true,
            Some(Value::Array(list)) => list.is_empty(),
            _ => false,
        };
        if answer.get("safe").and_then(Value::as_bool) == Some(true)
            && none("blockers")
            && none("warnings")
        {
            return Ok(());
        }
        Err(Fault::new(
            "refused",
            "Porkbun says that this domain is not ready for a change.",
        ))
    }

    /// Make the change, or only try it. A real one carries a key, so Porkbun never makes it twice.
    pub fn write(&self, change: &DnsChange, zone: &[Rec], once: Option<&str>) -> Outcome<()> {
        let domain = &change.domain;
        let number = change.before.as_ref().map(|old| {
            zone.iter()
                .find(|rec| same(rec, &change.kind, &change.name, &old.value))
                .map(|rec| rec.number.clone())
        });
        let path = match (change.action, number) {
            (Action::Add, None) => format!("/dns/create/{domain}"),
            (Action::Change, Some(Some(number))) => format!("/dns/edit/{domain}/{number}"),
            (Action::Remove, Some(Some(number))) => format!("/dns/delete/{domain}/{number}"),
            _ => return Err(odd()),
        };
        let mut body = json!({});
        if let Some(after) = &change.after {
            let own = change
                .name
                .strip_suffix(domain.as_str())
                .unwrap_or_default()
                .trim_end_matches('.');
            body = json!({"name": own, "type": change.kind, "content": after.value, "ttl": after.ttl.to_string()});
            if let (Some(order), Some(body)) = (after.priority, body.as_object_mut()) {
                body.insert("prio".into(), json!(order.to_string()));
            }
        }
        if once.is_none() {
            if let Some(body) = body.as_object_mut() {
                body.insert("dryRun".into(), json!(true));
            }
        }
        let answer = self.send("POST", &path, Some(&body), once)?;
        let warned = answer
            .get("warnings")
            .is_some_and(|w| !w.is_null() && w.as_array().is_none_or(|list| !list.is_empty()));
        if once.is_none()
            && (warned || answer.get("wouldSucceed").and_then(Value::as_bool) != Some(true))
        {
            return Err(Fault::new(
                "refused",
                "Porkbun tried it first and says that it would not work.",
            ));
        }
        Ok(())
    }
}
