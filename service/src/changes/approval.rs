//! Proposals that the owner decides on another device, such as a phone.
//!
//! The other device signs a short statement that names one exact change. This
//! module writes the statement again from its own record and checks the
//! signature against a key that the owner put in the policy. Whoever carries
//! the messages in between can neither change what was approved nor use an
//! approval twice. The keys never leave the other device.
//!
//! The device may hold a second key that works without a fingerprint. The
//! approver's own key vouches for it once, and it can only turn changes down.

use ring::signature::{UnparsedPublicKey, ECDSA_P256_SHA256_ASN1};
use serde::Deserialize;
use serde_json::{json, Value};

use super::{args, parse_id, Changes, Kind, Record, State, NEEDS};
use crate::changes::arrange::REMOVE;
use crate::clock;
use crate::fault::{Fault, Outcome};
use crate::policy::{Approver, Policy};
use crate::receipts::{hex, unhex};

pub const NAMES: [&str; 3] = ["decide_proposal", "list_proposals", "read_proposal"];

/// How long a signed decision may stay on its way.
pub const MAX_LIFE: i64 = 300;
const MAX_LISTED: usize = 100;
const PART_BYTES: usize = 256 * 1024;
/// What comes before the point in every P-256 key as Android exports it.
const KEY_START: &str = "3059301306072a8648ce3d020106082a8648ce3d030107034200";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct NoArgs {}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadArgs {
    change: String,
    part: Option<Part>,
    #[serde(default)]
    offset: usize,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Part {
    Before,
    After,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    Apply,
    Discard,
}

impl Decision {
    pub fn name(self) -> &'static str {
        match self {
            Self::Apply => "apply",
            Self::Discard => "discard",
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecideArgs {
    pub change: String,
    pub decision: Decision,
    until: String,
    signature: String,
    /// Only for turning down: the device's second key, and the approver's
    /// signature that vouches for it.
    pub deny_key: Option<String>,
    vouched: Option<String>,
}

impl DecideArgs {
    /// Whose key signed this decision about exactly this statement.
    pub fn approver<'a>(
        &self,
        approvers: &'a [Approver],
        statement: &str,
        now: i64,
    ) -> Outcome<&'a Approver> {
        let until = clock::parse_utc(&self.until)
            .ok_or_else(|| Fault::invalid("until must look like 2026-12-31T00:00:00Z."))?;
        if until <= now {
            return Err(Fault::denied("That decision came too late. Decide again."));
        }
        if until.saturating_sub(now) > MAX_LIFE {
            return Err(Fault::denied("That decision would stay open for too long."));
        }
        let signed = format!(
            "{statement}decision: {}\nuntil: {}\n",
            self.decision.name(),
            self.until
        );
        let found = match (&self.deny_key, &self.vouched) {
            (None, None) => approvers
                .iter()
                .find(|approver| signed_by(&approver.key, &signed, &self.signature)),
            // A key that needs no fingerprint can never make a change happen.
            (Some(key), Some(vouched))
                if self.decision == Decision::Discard
                    && signed_by(key, &signed, &self.signature) =>
            {
                approvers
                    .iter()
                    .find(|approver| signed_by(&approver.key, &vouch(key), vouched))
            }
            _ => None,
        };
        found.ok_or_else(|| {
            Fault::denied(
                "The signature does not match this change, this decision and an approved device.",
            )
        })
    }
}

/// A decision whose signature was checked.
#[derive(Debug)]
pub struct Decided {
    pub id: u64,
    pub decision: Decision,
    pub approver: String,
    /// Signed with the key that can only turn changes down.
    pub by_deny_key: bool,
}

/// The public point in a key, or nothing if it is not a P-256 key.
pub fn point(key: &str) -> Option<Vec<u8>> {
    let point = unhex(key.strip_prefix(KEY_START)?)?;
    (point.len() == 65 && point.first() == Some(&4)).then_some(point)
}

/// Whether `signature` was made with `key` over exactly `text`.
fn signed_by(key: &str, text: &str, signature: &str) -> bool {
    let signature = unhex(signature).unwrap_or_default();
    point(key).is_some_and(|point| {
        UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, point)
            .verify(text.as_bytes(), &signature)
            .is_ok()
    })
}

/// What an approver's key signs to vouch for a second key of the same device.
/// The first line differs from every statement, so neither can stand in for the other.
fn vouch(key: &str) -> String {
    format!("GoreeCloud Commander deny key 1\nkey: {key}\n")
}

/// Every fact about a change, one on each line. Text is quoted, so that no
/// name can pretend to be another line.
fn statement(record: &Record) -> Outcome<String> {
    let nonce = record.nonce.as_deref().ok_or_else(|| {
        Fault::unavailable("That proposal can only be decided on the device itself.")
    })?;
    let quote = |text: &str| Value::from(text).to_string();
    let item = if record.folder || record.kind == Kind::CreateFolder {
        "folder"
    } else {
        "file"
    };
    let program = record.executable && record.before_sha256.is_none();
    Ok(format!(
        "GoreeCloud Commander approval 1\nchange: {}\nnonce: {nonce}\nasked: {}\nclient: {}\ngrant: {}\naction: {}\nitem: {item}\npath: {}\nto: {}\nbefore: {}\nafter: {}\nprogram: {}\n",
        record.name(),
        record.time,
        quote(&record.client),
        quote(&record.grant),
        record.kind_name(),
        quote(&record.path),
        record.to.as_deref().map_or_else(|| "-".to_owned(), quote),
        record.before_sha256.as_deref().unwrap_or("-"),
        record.after_sha256.as_deref().unwrap_or("-"),
        if program { "yes" } else { "no" },
    ))
}

impl Changes {
    /// A proposal in a grant that is still open.
    fn waiting(&self, policy: &Policy, name: &str, now: i64) -> Outcome<Record> {
        if policy.approvers.is_empty() {
            return Err(Fault::denied(
                "The device owner has not set up approval from another device.",
            ));
        }
        let record = self.load(parse_id(name)?)?;
        let needs = if record.kind == Kind::Remove {
            REMOVE
        } else {
            NEEDS
        };
        policy.grant(&record.grant, needs, now)?;
        if record.state != State::Proposed {
            return Err(Fault::invalid(format!(
                "That change is {}, not waiting.",
                record.state.name()
            )));
        }
        Ok(record)
    }

    pub fn proposals(&self, policy: &Policy, arguments: &Value, now: i64) -> Outcome<Value> {
        let NoArgs {} = args(arguments)?;
        if policy.approvers.is_empty() {
            return Err(Fault::denied(
                "The device owner has not set up approval from another device.",
            ));
        }
        let mut found = Vec::new();
        for id in self.ids()?.into_iter().rev() {
            if found.len() == MAX_LISTED {
                break;
            }
            match self.waiting(policy, &format!("e{id}"), now) {
                Ok(record) if record.nonce.is_some() => {
                    let mut entry = record.summary();
                    entry["client"] = json!(record.client);
                    found.push(entry);
                }
                _ => {}
            }
        }
        Ok(json!({"device": policy.device_label, "proposals": found}))
    }

    /// The statement to sign, or a piece of the contents it names.
    pub fn proposal(&self, policy: &Policy, arguments: &Value, now: i64) -> Outcome<Value> {
        let a: ReadArgs = args(arguments)?;
        let record = self.waiting(policy, &a.change, now)?;
        let Some(part) = a.part else {
            return Ok(
                json!({"change": record.name(), "statement": statement(&record)?, "longest_wait_seconds": MAX_LIFE, "deny_keys": true}),
            );
        };
        let (name, sha256) = match part {
            Part::Before => ("before", &record.before_sha256),
            Part::After => ("after", &record.after_sha256),
        };
        let sha256 = sha256
            .as_ref()
            .ok_or_else(|| Fault::new("not_found", "That change has no such part."))?;
        let data = self.blob(record.id, name, sha256)?;
        let start = a.offset.min(data.len());
        let end = start.saturating_add(PART_BYTES).min(data.len());
        Ok(json!({
            "change": record.name(), "part": name, "size": data.len(), "offset": start,
            "hex": hex(data.get(start..end).unwrap_or_default()),
            "next_offset": (end < data.len()).then_some(end)
        }))
    }

    /// Check a signed decision. Nothing happens here yet.
    pub fn decide(&self, policy: &Policy, arguments: &Value, now: i64) -> Outcome<Decided> {
        let a: DecideArgs = args(arguments)?;
        let record = self.waiting(policy, &a.change, now)?;
        let approver = a.approver(&policy.approvers, &statement(&record)?, now)?;
        Ok(Decided {
            id: record.id,
            decision: a.decision,
            approver: approver.name.clone(),
            by_deny_key: a.deny_key.is_some(),
        })
    }
}

pub fn catalog() -> Value {
    let change = json!({"type": "string", "description": "Change id, such as e12."});
    let tool = |name: &str,
                title: &str,
                description: &str,
                properties: Value,
                required: Value,
                reads: bool| {
        json!({
            "name": name, "title": title, "description": description,
            "inputSchema": {"type": "object", "properties": properties, "required": required, "additionalProperties": false},
            "annotations": {"readOnlyHint": reads, "destructiveHint": false, "idempotentHint": reads, "openWorldHint": false}
        })
    };
    json!([
        tool("decide_proposal", "Approve or turn down a change",
            "Send a decision that was signed on the owner's device. The signature covers the statement from read_proposal, followed by the lines decision and until.",
            json!({"change": change, "decision": {"type": "string", "enum": ["apply", "discard"]},
                "until": {"type": "string", "description": "When the decision lapses, at most 300 seconds from now, such as 2026-12-31T00:00:00Z."},
                "signature": {"type": "string", "description": "ECDSA P-256 with SHA-256, DER, in hexadecimal."},
                "deny_key": {"type": "string", "description": "Only with discard: a second key of the device that made the signature."},
                "vouched": {"type": "string", "description": "With deny_key: the approver key's signature for it."}}),
            json!(["change", "decision", "until", "signature"]), false),
        tool("list_proposals", "List changes that wait",
            "Show the changes that wait for the owner, newest first.", json!({}), json!([]), true),
        tool("read_proposal", "Read one waiting change",
            "Return the exact statement to sign, or with part, the contents from before or after in hexadecimal pieces. Check the contents against the SHA-256 in the statement before showing them.",
            json!({"change": change, "part": {"type": "string", "enum": ["before", "after"]},
                "offset": {"type": "integer", "minimum": 0, "description": "Use next_offset from the last answer. Default 0."}}),
            json!(["change"]), true)
    ])
}
