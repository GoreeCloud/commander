//! Changes that wait for the owner, and what became of them.

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

use gc_commander::changes::approval::{DecideArgs, MAX_LIFE};
use gc_commander::changes::{fresh_nonce, private_file, private_folder};
use gc_commander::clock;
use gc_commander::fault::{Fault, Outcome};
use rustix::fs::{flock, FlockOperation};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::dns::{self, DnsArgs, DnsChange, Porkbun, Setting};
use crate::policy::{expired, Policy};
use crate::site::{Pages, SiteArgs, SiteChange, Version};

const MAX_WAITING: usize = 20;
const MAX_LISTED: usize = 50;
/// How long to give a service before asking what became of a change.
const SETTLE_SECONDS: i64 = 180;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Waiting,
    /// A newer request about the same thing took its place.
    Replaced,
    Discarded,
    /// Approved and on its way. An approval is used up from here on.
    Working,
    Done,
    Failed,
}

impl State {
    pub fn name(self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Replaced => "replaced",
            Self::Discarded => "discarded",
            Self::Working => "working",
            Self::Done => "done",
            Self::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum What {
    Dns(DnsChange),
    Site(SiteChange),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    pub id: u64,
    pub state: State,
    pub nonce: String,
    pub asked: String,
    pub client: String,
    pub grant: String,
    pub what: What,
    decided: Option<String>,
    decided_at: Option<String>,
    /// Whether the service shows the new state. Unknown if it did not say.
    checked: Option<bool>,
    note: Option<String>,
}

fn quote(text: &str) -> String {
    Value::from(text).to_string()
}

impl Record {
    pub fn name(&self) -> String {
        format!("w{}", self.id)
    }

    fn decide(&mut self, by: &str) {
        self.decided = Some(by.to_owned());
        self.decided_at = Some(clock::format_utc(clock::now()));
    }

    /// For receipts, which must not hold the value of a record.
    pub fn target(&self) -> String {
        match &self.what {
            What::Dns(c) => format!(
                "{} {} {} ({})",
                c.action.name(),
                c.kind,
                c.name,
                self.name()
            ),
            What::Site(c) => {
                let back: String = c.back.id.chars().take(8).collect();
                format!("{} back to {back} ({})", c.site, self.name())
            }
        }
    }

    fn summary(&self) -> Value {
        let what = match &self.what {
            What::Dns(c) => {
                json!({"domain": c.domain, "action": c.action.name(), "type": c.kind, "name": c.name, "before": c.before, "after": c.after})
            }
            What::Site(c) => {
                json!({"site": c.site, "live": c.live.id.get(..8), "back_to": c.back.id.get(..8)})
            }
        };
        json!({"request": self.name(), "state": self.state.name(), "asked": self.asked, "what": what, "checked": self.checked, "note": self.note})
    }

    /// Every fact about the change, one on each line, as the phone signs it.
    /// The first line differs from every other kind, so none can stand in for another.
    fn statement(&self) -> String {
        let first = |about: &str| {
            format!(
                "GoreeCloud {about} approval 1\nchange: {}\nnonce: {}\nasked: {}\nclient: {}\ngrant: {}\n",
                self.name(), self.nonce, self.asked, quote(&self.client), quote(&self.grant)
            )
        };
        match &self.what {
            What::Dns(c) => {
                let side = |name: &str, setting: Option<&Setting>| match setting {
                    None => format!("{name}: -\n{name}-ttl: -\n{name}-priority: -\n"),
                    Some(s) => format!(
                        "{name}: {}\n{name}-ttl: {}\n{name}-priority: {}\n",
                        quote(&s.value),
                        s.ttl,
                        s.priority.map_or_else(|| "-".to_owned(), |p| p.to_string())
                    ),
                };
                let careful = if c.careful.is_empty() {
                    "-".to_owned()
                } else {
                    c.careful.join(",")
                };
                format!(
                    "{}domain: {}\naction: {}\ntype: {}\nname: {}\n{}{}records: {}\nnear: {}\ncareful: {careful}\n",
                    first("domain"), quote(&c.domain), c.action.name(), c.kind, quote(&c.name),
                    side("before", c.before.as_ref()), side("after", c.after.as_ref()), c.records, c.near
                )
            }
            What::Site(c) => {
                let side = |name: &str, v: &Version| {
                    format!(
                        "{name}: {}\n{name}-made: {}\n{name}-title: {}\n{name}-commit: {}\n",
                        v.id,
                        v.made,
                        quote(&v.title),
                        if v.commit.is_empty() { "-" } else { &v.commit }
                    )
                };
                format!(
                    "{}site: {}\naddresses: {}\n{}{}look: {}\n",
                    first("website"),
                    quote(&c.site),
                    json!(c.addresses),
                    side("live", &c.live),
                    side("back", &c.back),
                    quote(&c.look)
                )
            }
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct NoArgs {}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Part {
    Now,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadArgs {
    change: String,
    part: Option<Part>,
}

fn args<T: serde::de::DeserializeOwned>(value: &Value) -> Outcome<T> {
    T::deserialize(value).map_err(|_| Fault::invalid("The arguments do not match this tool."))
}

fn missing() -> Fault {
    Fault::new("not_found", "There is no such request.")
}

pub fn parse_id(name: &str) -> Outcome<u64> {
    name.strip_prefix('w')
        .filter(|number| !number.starts_with(['0', '+']))
        .and_then(|number| number.parse().ok())
        .ok_or_else(missing)
}

fn nobody() -> Fault {
    Fault::denied("The owner has not set up a phone for approvals.")
}

/// What the service holds now, compared with what was approved.
enum Found {
    /// Exactly as it was when the owner looked.
    AsBefore,
    /// The change is there.
    Arrived,
    Other,
}

struct Lock {
    _file: fs::File,
}

#[derive(Debug, Clone)]
pub struct Desk {
    folder: Option<PathBuf>,
}

impl Desk {
    pub fn new(folder: Option<PathBuf>) -> Self {
        Self { folder }
    }

    fn failed() -> Fault {
        Fault::unavailable("the requests cannot be saved.")
    }

    fn lock(&self) -> Outcome<Lock> {
        let file = private_file(&private_folder(self.folder.as_deref())?.join("lock"), false)
            .map_err(|_| Self::failed())?;
        flock(&file, FlockOperation::LockExclusive).map_err(|_| Self::failed())?;
        Ok(Lock { _file: file })
    }

    fn ids(&self) -> Outcome<Vec<u64>> {
        let entries =
            fs::read_dir(private_folder(self.folder.as_deref())?).map_err(|_| Self::failed())?;
        let mut ids: Vec<u64> = entries
            .filter_map(|entry| {
                let name = entry.ok()?.file_name();
                parse_id(name.to_str()?.strip_suffix(".json")?).ok()
            })
            .collect();
        ids.sort_unstable();
        Ok(ids)
    }

    fn load(&self, id: u64) -> Outcome<Record> {
        let path = private_folder(self.folder.as_deref())?.join(format!("w{id}.json"));
        let record: Record = serde_json::from_slice(&fs::read(path).map_err(|_| missing())?)
            .map_err(|_| missing())?;
        if record.id == id {
            Ok(record)
        } else {
            Err(missing())
        }
    }

    /// Write a private file completely, or not at all.
    fn put(&self, folder: PathBuf, name: &str, value: &impl Serialize) -> Outcome<()> {
        let text = serde_json::to_vec(value).map_err(|_| Self::failed())?;
        let folder = private_folder(Some(&folder))?;
        let fresh = folder.join("new");
        let _ = fs::remove_file(&fresh);
        private_file(&fresh, true)
            .and_then(|mut file| file.write_all(&text).and_then(|()| file.sync_all()))
            .and_then(|()| fs::rename(&fresh, folder.join(name)))
            .and_then(|()| fs::File::open(folder)?.sync_all())
            .map_err(|_| Self::failed())
    }

    fn save(&self, record: &Record) -> Outcome<()> {
        let folder = private_folder(self.folder.as_deref())?.to_path_buf();
        self.put(folder, &format!("{}.json", record.name()), record)
    }

    /// Move a record on, but only from the state it is expected to be in.
    fn step(&self, id: u64, from: State, change: impl FnOnce(&mut Record)) -> Outcome<Record> {
        let _lock = self.lock()?;
        let mut record = self.load(id)?;
        if record.state != from {
            return Err(Fault::invalid(format!(
                "That request is {}, not {}.",
                record.state.name(),
                from.name()
            )));
        }
        change(&mut record);
        self.save(&record)?;
        Ok(record)
    }

    pub fn access(&self, policy: &Policy, arguments: &Value, now: i64) -> Outcome<Value> {
        let NoArgs {} = args(arguments)?;
        let domains: Vec<Value> = policy
            .domains
            .iter()
            .map(|d| json!({"domain": d.domain, "active": !expired(&d.expires_at, now), "ends": d.expires_at}))
            .collect();
        let sites: Vec<Value> = policy
            .sites
            .iter()
            .map(|s| json!({"site": s.site, "active": !expired(&s.expires_at, now), "ends": s.expires_at}))
            .collect();
        Ok(
            json!({"device": policy.device_label, "approval": "The owner approves each change on a phone.",
            "phones": policy.approvers.len(), "domains": domains, "sites": sites}),
        )
    }

    pub fn request_dns(
        &self,
        policy: &Policy,
        arguments: &Value,
        client: &str,
        now: i64,
    ) -> Outcome<Record> {
        let a: DnsArgs = args(arguments)?;
        let grant = policy.domain(&a.domain, now)?;
        if policy.approvers.is_empty() {
            return Err(nobody());
        }
        let (zone, _) = Porkbun::new(policy, grant)?.zone(&grant.domain)?;
        let change = dns::plan(grant, &zone, &a)?;
        self.enter(&grant.id, What::Dns(change), client)
    }

    pub fn request_site(
        &self,
        policy: &Policy,
        arguments: &Value,
        client: &str,
        now: i64,
    ) -> Outcome<Record> {
        let a: SiteArgs = args(arguments)?;
        let grant = policy.site(&a.site, now)?;
        if policy.approvers.is_empty() {
            return Err(nobody());
        }
        let change = Pages::new(policy, grant)?.plan(&a)?;
        self.enter(&grant.id, What::Site(change), client)
    }

    fn enter(&self, grant: &str, what: What, client: &str) -> Outcome<Record> {
        let _lock = self.lock()?;
        let ids = self.ids()?;
        let mut waiting = 0;
        for id in &ids {
            let mut old = self.load(*id)?;
            if old.state != State::Waiting {
                continue;
            }
            let same = match (&old.what, &what) {
                (What::Dns(old), What::Dns(new)) => {
                    let value = |c: &DnsChange| {
                        c.before
                            .as_ref()
                            .or(c.after.as_ref())
                            .map(|s| s.value.clone())
                    };
                    old.domain == new.domain
                        && old.kind == new.kind
                        && old.name == new.name
                        && value(old) == value(new)
                }
                (What::Site(old), What::Site(new)) => old.site == new.site,
                _ => false,
            };
            if same {
                old.state = State::Replaced;
                self.save(&old)?;
            } else {
                waiting += 1;
            }
        }
        if waiting >= MAX_WAITING {
            return Err(Fault::unavailable(
                "Too many changes wait for the owner already.",
            ));
        }
        let record = Record {
            id: ids.last().map_or(1, |last| last.saturating_add(1)),
            state: State::Waiting,
            nonce: fresh_nonce()?,
            asked: clock::format_utc(clock::now()),
            client: client.to_owned(),
            grant: grant.to_owned(),
            what,
            decided: None,
            decided_at: None,
            checked: None,
            note: None,
        };
        self.save(&record)?;
        Ok(record)
    }

    pub fn list(&self, policy: &Policy, arguments: &Value, now: i64) -> Outcome<Value> {
        let NoArgs {} = args(arguments)?;
        let mut found = Vec::new();
        for id in self.ids()?.into_iter().rev().take(MAX_LISTED) {
            let record = self.load(id)?;
            if self.allowed(policy, &record, now).is_ok() {
                found.push(self.settle(policy, record, now).summary());
            }
        }
        Ok(json!({"requests": found}))
    }

    /// Whether the owner's policy still allows exactly this.
    fn allowed(&self, policy: &Policy, record: &Record, now: i64) -> Outcome<()> {
        let same = match &record.what {
            What::Dns(c) => {
                let grant = policy.domain(&c.domain, now)?;
                grant.id == record.grant && dns::careful(grant, c) == c.careful
            }
            What::Site(c) => policy.site(&c.site, now)?.id == record.grant,
        };
        if same {
            Ok(())
        } else {
            Err(Fault::denied(
                "The owner's policy changed since this was asked.",
            ))
        }
    }

    /// A request that the owner may still decide.
    pub fn waiting(&self, policy: &Policy, name: &str, now: i64) -> Outcome<Record> {
        if policy.approvers.is_empty() {
            return Err(nobody());
        }
        let record = self.load(parse_id(name)?)?;
        self.allowed(policy, &record, now)?;
        if record.state != State::Waiting {
            return Err(Fault::invalid(format!(
                "That request is {}, not waiting.",
                record.state.name()
            )));
        }
        Ok(record)
    }

    pub fn proposals(&self, policy: &Policy, arguments: &Value, now: i64) -> Outcome<Value> {
        let NoArgs {} = args(arguments)?;
        policy.ensure_enabled()?;
        if policy.approvers.is_empty() {
            return Err(nobody());
        }
        let waiting: Vec<Value> = self
            .ids()?
            .into_iter()
            .rev()
            .map(|id| format!("w{id}"))
            .filter(|name| self.waiting(policy, name, now).is_ok())
            .map(|name| json!({"change": name}))
            .collect();
        Ok(json!({"device": policy.device_label, "proposals": waiting}))
    }

    pub fn proposal(&self, policy: &Policy, arguments: &Value, now: i64) -> Outcome<Value> {
        let a: ReadArgs = args(arguments)?;
        let record = self.waiting(policy, &a.change, now)?;
        if a.part.is_none() {
            return Ok(
                json!({"change": record.name(), "statement": record.statement(),
                "longest_wait_seconds": MAX_LIFE, "deny_keys": true}),
            );
        }
        // Not signed. It can only keep the phone from offering an approval that would fail.
        let moved = !matches!(self.look(policy, &record, now)?, Found::AsBefore);
        let problem = match &record.what {
            What::Site(c) if !moved => Pages::new(policy, policy.site(&c.site, now)?)?.fit(c)?,
            _ => None,
        };
        Ok(
            json!({"change": record.name(), "part": "now", "ready": !moved && problem.is_none(), "moved": moved,
            "problems": problem.into_iter().collect::<Vec<_>>()}),
        )
    }

    /// Check a signed decision. Nothing happens here yet.
    pub fn decide(&self, policy: &Policy, a: &DecideArgs, now: i64) -> Outcome<(Record, String)> {
        let record = self.waiting(policy, &a.change, now)?;
        let approver = a.approver(&policy.approvers, &record.statement(), now)?;
        Ok((record, approver.name.clone()))
    }

    pub fn discard(&self, id: u64, by: &str) -> Outcome<Value> {
        self.step(id, State::Waiting, |record| {
            record.state = State::Discarded;
            record.decide(by);
        })
        .map(|record| json!({"change": record.name(), "state": record.state.name()}))
    }

    fn look(&self, policy: &Policy, record: &Record, now: i64) -> Outcome<Found> {
        Ok(match &record.what {
            What::Dns(c) => {
                let grant = policy.domain(&c.domain, now)?;
                let (zone, _) = Porkbun::new(policy, grant)?.zone(&c.domain)?;
                if dns::near(&zone, &c.name) == c.near {
                    Found::AsBefore
                } else if dns::there(&zone, c) {
                    Found::Arrived
                } else {
                    Found::Other
                }
            }
            What::Site(c) => {
                let (live, _) = Pages::new(policy, policy.site(&c.site, now)?)?.live()?;
                if live.id == c.live.id {
                    Found::AsBefore
                } else if live.id == c.back.id {
                    Found::Arrived
                } else {
                    Found::Other
                }
            }
        })
    }

    /// Make exactly the change that was approved. The approval is used up before any service hears of it.
    pub fn apply(&self, policy: &Policy, id: u64, by: &str, now: i64) -> Outcome<Value> {
        let record = self.step(id, State::Waiting, |record| {
            record.state = State::Working;
            record.decide(by);
        })?;
        let stop = |fault: Fault| -> Fault {
            let fault = Fault::new(
                fault.code,
                format!("Nothing was changed. {}", fault.message),
            );
            // If even this cannot be saved, the record stays at working and is settled later.
            let _ = self.step(id, State::Working, |record| {
                record.state = State::Failed;
                record.note = Some(fault.message.clone());
            });
            fault
        };
        let sent = match &record.what {
            What::Dns(c) => self.send_dns(policy, &record, c, now).map_err(stop)?,
            What::Site(c) => {
                let pages = policy
                    .site(&c.site, now)
                    .and_then(|grant| Pages::new(policy, grant))
                    .map_err(stop)?;
                if !matches!(
                    self.look(policy, &record, now).map_err(stop)?,
                    Found::AsBefore
                ) {
                    return Err(stop(moved()));
                }
                if let Some(why) = pages.fit(c).map_err(stop)? {
                    return Err(stop(Fault::new("not_ready", why)));
                }
                pages.go_back(c)
            }
        };
        // Whatever the answer was, only the service itself knows. So look, and never send it again.
        for wait in [0, 1, 2, 3] {
            std::thread::sleep(Duration::from_secs(wait));
            match self.look(policy, &record, now) {
                Ok(Found::Arrived) => return self.finish(id, Some(true)),
                // Something else is there now. If the service said yes, it did what was asked.
                Ok(Found::Other) if sent.is_ok() => return self.finish(id, Some(false)),
                Ok(Found::AsBefore) if sent.as_ref().is_err_and(|f| f.code == "refused") => {
                    return Err(stop(sent.err().unwrap_or_else(missing)));
                }
                _ => {}
            }
        }
        if sent.is_ok() {
            return self.finish(id, None);
        }
        Err(Fault::unavailable(
            "Nobody said whether it was changed. Look there before you ask again.",
        ))
    }

    /// Check once more, keep a copy, try it, and then really send it. An outer error means that nothing was sent.
    fn send_dns(
        &self,
        policy: &Policy,
        record: &Record,
        c: &DnsChange,
        now: i64,
    ) -> Outcome<Outcome<()>> {
        let grant = policy.domain(&c.domain, now)?;
        let porkbun = Porkbun::new(policy, grant)?;
        porkbun.preflight(&c.domain)?;
        let (zone, raw) = porkbun.zone(&c.domain)?;
        if dns::near(&zone, &c.name) != c.near {
            return Err(moved());
        }
        let folder = private_folder(self.folder.as_deref())?.join("copies");
        let made = clock::format_utc(clock::now());
        self.put(
            folder,
            &format!("{}-{}.json", c.domain, record.name()),
            &json!({"domain": c.domain, "made": made, "before": record.name(), "records": raw}),
        )?;
        porkbun.write(c, &zone, None)?;
        Ok(porkbun.write(c, &zone, Some(&record.nonce)))
    }

    fn finish(&self, id: u64, checked: Option<bool>) -> Outcome<Value> {
        let done = self
            .step(id, State::Working, |record| {
                record.state = State::Done;
                record.checked = checked;
            })
            .or_else(|fault| {
                // Someone who listed the requests meanwhile may have settled it already.
                self.load(id)
                    .ok()
                    .filter(|record| record.state == State::Done)
                    .ok_or(fault)
            })?;
        Ok(json!({"change": done.name(), "state": "done", "checked": done.checked}))
    }

    /// Find out what became of a change whose answer got lost.
    fn settle(&self, policy: &Policy, record: Record, now: i64) -> Record {
        let old = record
            .decided_at
            .as_deref()
            .and_then(clock::parse_utc)
            .is_none_or(|at| now - at > SETTLE_SECONDS);
        if record.state != State::Working || !old {
            return record;
        }
        let settled = |state: State, checked: Option<bool>, note: Option<&str>| {
            self.step(record.id, State::Working, |record| {
                record.state = state;
                record.checked = checked;
                record.note = note.map(str::to_owned);
            })
        };
        match self.look(policy, &record, now) {
            Ok(Found::Arrived) => settled(State::Done, Some(true), None),
            Ok(Found::AsBefore) => settled(State::Failed, None, Some("Nothing was changed.")),
            _ => return record,
        }
        .unwrap_or(record)
    }
}

fn moved() -> Fault {
    Fault::new("conflict", "It changed after you looked.")
}
