//! Merges that wait for the owner, and what became of them.

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

use gc_commander::changes::approval::{DecideArgs, MAX_LIFE};
use gc_commander::changes::{digest, fresh_nonce, private_file, private_folder};
use gc_commander::clock;
use gc_commander::fault::{Fault, Outcome};
use gc_commander::receipts::hex;
use rustix::fs::{flock, FlockOperation};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::github::GitHub;
use crate::look::{self, commit, good_commit, Look};
use crate::policy::{Grant, Method, Policy};

const MAX_WAITING: usize = 20;
const MAX_LISTED: usize = 50;
const PART_BYTES: usize = 256 * 1024;
/// How long to give GitHub before asking what became of a merge.
const SETTLE_SECONDS: i64 = 180;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Waiting,
    /// A newer request for the same pull request took its place.
    Replaced,
    Discarded,
    /// Approved and on its way. An approval is used up from here on.
    Merging,
    Merged,
    Failed,
}

impl State {
    pub fn name(self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Replaced => "replaced",
            Self::Discarded => "discarded",
            Self::Merging => "merging",
            Self::Merged => "merged",
            Self::Failed => "failed",
        }
    }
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
    pub repository: String,
    pub pull: u64,
    pub title: String,
    pub head: String,
    pub branch: String,
    pub main: String,
    pub method: Method,
    pub public: bool,
    pub guard: bool,
    pub unseen: bool,
    /// The public website that this merge also changes, and where to see it first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site: Option<(String, String)>,
    tests: String,
    files: String,
    decided: Option<String>,
    decided_at: Option<String>,
    commit: Option<String>,
    /// Whether the main version is now exactly what was tested. Unknown if GitHub did not say.
    as_tested: Option<bool>,
    note: Option<String>,
}

impl Record {
    pub fn name(&self) -> String {
        format!("m{}", self.id)
    }

    fn decide(&mut self, by: &str) {
        self.decided = Some(by.to_owned());
        self.decided_at = Some(clock::format_utc(clock::now()));
    }

    pub fn target(&self) -> String {
        let head: String = self.head.chars().take(12).collect();
        format!(
            "{} #{} at {head} ({})",
            self.repository,
            self.pull,
            self.name()
        )
    }

    fn summary(&self) -> Value {
        json!({"merge": self.name(), "state": self.state.name(), "repository": self.repository, "pull": self.pull,
            "title": self.title, "head": self.head, "asked": self.asked, "commit": self.commit,
            "as_tested": self.as_tested, "note": self.note})
    }

    /// Every fact about the merge, one on each line, as the phone signs it.
    /// The first line differs from Commander's, so neither can stand in for the other.
    fn statement(&self) -> String {
        let quote = |text: &str| Value::from(text).to_string();
        let yes = |is: bool| if is { "yes" } else { "no" };
        // A second version of the text, so a phone that does not know about websites refuses it.
        let (version, site) = match &self.site {
            None => (1, String::new()),
            Some((address, look)) => (
                2,
                format!("publishes: {}\nlook: {}\n", quote(address), quote(look)),
            ),
        };
        format!(
            "GoreeCloud merge approval {version}\nchange: {}\nnonce: {}\nasked: {}\nclient: {}\ngrant: {}\nrepository: {}\npull: {}\ntitle: {}\nhead: {}\nbranch: {}\nmain: {}\nmethod: {}\npublic: {}\ntests: {}\nfiles: {}\nguard: {}\nunseen: {}\n{site}",
            self.name(), self.nonce, self.asked, quote(&self.client), quote(&self.grant), quote(&self.repository),
            self.pull, quote(&self.title), self.head, quote(&self.branch), self.main, self.method.name(),
            yes(self.public), digest(self.tests.as_bytes()), digest(self.files.as_bytes()), yes(self.guard), yes(self.unseen),
        )
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct NoArgs {}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StatusArgs {
    repository: String,
    pull: u64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RequestArgs {
    repository: String,
    pull: u64,
    head: String,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Part {
    Tests,
    Files,
    Now,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadArgs {
    change: String,
    part: Option<Part>,
    #[serde(default)]
    offset: usize,
}

fn args<T: serde::de::DeserializeOwned>(value: &Value) -> Outcome<T> {
    T::deserialize(value).map_err(|_| Fault::invalid("The arguments do not match this tool."))
}

fn missing() -> Fault {
    Fault::new("not_found", "There is no such merge request.")
}

pub fn parse_id(name: &str) -> Outcome<u64> {
    name.strip_prefix('m')
        .filter(|number| !number.starts_with(['0', '+']))
        .and_then(|number| number.parse().ok())
        .ok_or_else(missing)
}

pub fn github(policy: &Policy) -> Outcome<GitHub> {
    GitHub::new(policy.api(), &policy.token_file)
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
        Fault::unavailable("the merge requests cannot be saved.")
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
        let path = private_folder(self.folder.as_deref())?.join(format!("m{id}.json"));
        let record: Record = serde_json::from_slice(&fs::read(path).map_err(|_| missing())?)
            .map_err(|_| missing())?;
        if record.id == id {
            Ok(record)
        } else {
            Err(missing())
        }
    }

    fn save(&self, record: &Record) -> Outcome<()> {
        let folder = private_folder(self.folder.as_deref())?;
        let text = serde_json::to_vec(record).map_err(|_| Self::failed())?;
        let fresh = folder.join("new");
        let _ = fs::remove_file(&fresh);
        let saved = private_file(&fresh, true)
            .and_then(|mut file| file.write_all(&text).and_then(|()| file.sync_all()))
            .and_then(|()| fs::rename(&fresh, folder.join(format!("{}.json", record.name()))))
            .and_then(|()| fs::File::open(folder)?.sync_all());
        saved.map_err(|_| Self::failed())
    }

    /// Move a record on, but only from the state it is expected to be in.
    fn step(&self, id: u64, from: State, change: impl FnOnce(&mut Record)) -> Outcome<Record> {
        let _lock = self.lock()?;
        let mut record = self.load(id)?;
        if record.state != from {
            return Err(Fault::invalid(format!(
                "That merge request is {}, not {}.",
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
        let projects: Vec<Value> = policy
            .grants
            .iter()
            .map(|grant| json!({"repository": grant.repository, "branch": grant.branch, "active": !grant.expired(now), "ends": grant.expires_at}))
            .collect();
        Ok(
            json!({"device": policy.device_label, "approval": "The owner approves each merge on a phone.",
            "phones": policy.approvers.len(), "projects": projects}),
        )
    }

    pub fn status(&self, policy: &Policy, arguments: &Value, now: i64) -> Outcome<Value> {
        let a: StatusArgs = args(arguments)?;
        let grant = policy.grant_for(&a.repository, now)?;
        let seen = look::look(&github(policy)?, &grant, a.pull)?;
        Ok(
            json!({"repository": a.repository, "pull": a.pull, "title": seen.title, "head": seen.head,
            "ready": seen.problems.is_empty(), "problems": seen.problems, "tests": seen.tests, "files": seen.files.len(),
            "changes_the_tests": seen.guard()}),
        )
    }

    pub fn request(
        &self,
        policy: &Policy,
        arguments: &Value,
        client: &str,
        now: i64,
    ) -> Outcome<Record> {
        let a: RequestArgs = args(arguments)?;
        if !good_commit(&a.head) {
            return Err(Fault::invalid("head must be the full commit id."));
        }
        let grant = policy.grant_for(&a.repository, now)?;
        if policy.approvers.is_empty() {
            return Err(Fault::denied(
                "The owner has not set up a phone for approvals.",
            ));
        }
        let seen = look::look(&github(policy)?, &grant, a.pull)?;
        if seen.head != a.head {
            return Err(Fault::new(
                "conflict",
                format!("The newest commit of that pull request is {}.", seen.head),
            ));
        }
        if !seen.problems.is_empty() {
            return Err(Fault::new("not_ready", seen.problems.join(" ")));
        }
        self.enter(&grant, a.pull, &seen, client)
    }

    fn enter(&self, grant: &Grant, pull: u64, seen: &Look, client: &str) -> Outcome<Record> {
        let _lock = self.lock()?;
        let ids = self.ids()?;
        let mut waiting = 0;
        for id in &ids {
            let mut old = self.load(*id)?;
            if old.state != State::Waiting {
                continue;
            }
            if old.repository == grant.repository && old.pull == pull {
                old.state = State::Replaced;
                self.save(&old)?;
            } else {
                waiting += 1;
            }
        }
        if waiting >= MAX_WAITING {
            return Err(Fault::unavailable(
                "Too many merges wait for the owner already.",
            ));
        }
        let record = Record {
            id: ids.last().map_or(1, |last| last.saturating_add(1)),
            state: State::Waiting,
            nonce: fresh_nonce()?,
            asked: clock::format_utc(clock::now()),
            client: client.to_owned(),
            grant: grant.id.clone(),
            repository: grant.repository.clone(),
            pull,
            title: seen.title.clone(),
            head: seen.head.clone(),
            branch: grant.branch.clone(),
            main: seen.main.clone(),
            method: grant.method,
            public: seen.public,
            guard: seen.guard(),
            unseen: seen.unseen(),
            site: grant
                .publishes
                .as_ref()
                .map(|site| site.address.clone())
                .zip(seen.preview.clone()),
            tests: seen.tests_text(),
            files: seen.files_text(),
            decided: None,
            decided_at: None,
            commit: None,
            as_tested: None,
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
            if let Ok(grant) = policy.grant(&record.grant, now) {
                found.push(self.settle(policy, &grant, record, now).summary());
            }
        }
        Ok(json!({"merges": found}))
    }

    /// A request whose project is still open for merges.
    pub fn waiting(&self, policy: &Policy, name: &str, now: i64) -> Outcome<(Record, Grant)> {
        if policy.approvers.is_empty() {
            return Err(Fault::denied(
                "The owner has not set up a phone for approvals.",
            ));
        }
        let record = self.load(parse_id(name)?)?;
        let grant = policy.grant(&record.grant, now)?;
        if grant.repository != record.repository
            || grant.branch != record.branch
            || grant.method != record.method
            || grant.publishes.as_ref().map(|site| &site.address)
                != record.site.as_ref().map(|(address, _)| address)
        {
            return Err(Fault::denied(
                "The owner's policy changed since this was asked.",
            ));
        }
        if record.state != State::Waiting {
            return Err(Fault::invalid(format!(
                "That merge request is {}, not waiting.",
                record.state.name()
            )));
        }
        Ok((record, grant))
    }

    pub fn proposals(&self, policy: &Policy, arguments: &Value, now: i64) -> Outcome<Value> {
        let NoArgs {} = args(arguments)?;
        policy.ensure_enabled()?;
        if policy.approvers.is_empty() {
            return Err(Fault::denied(
                "The owner has not set up a phone for approvals.",
            ));
        }
        let waiting: Vec<Value> = self
            .ids()?
            .into_iter()
            .rev()
            .map(|id| format!("m{id}"))
            .filter(|name| self.waiting(policy, name, now).is_ok())
            .map(|name| json!({"change": name}))
            .collect();
        Ok(json!({"device": policy.device_label, "proposals": waiting}))
    }

    pub fn proposal(&self, policy: &Policy, arguments: &Value, now: i64) -> Outcome<Value> {
        let a: ReadArgs = args(arguments)?;
        let (record, grant) = self.waiting(policy, &a.change, now)?;
        let (name, data) = match a.part {
            None => {
                return Ok(
                    json!({"change": record.name(), "statement": record.statement(),
                    "longest_wait_seconds": MAX_LIFE, "deny_keys": true}),
                )
            }
            Some(Part::Now) => {
                // Not signed. It can only keep the phone from offering an approval that would fail.
                let seen = look::look(&github(policy)?, &grant, record.pull)?;
                let moved = seen.head != record.head || seen.main != record.main;
                return Ok(
                    json!({"change": record.name(), "part": "now", "ready": !moved && seen.problems.is_empty(),
                    "moved": moved, "problems": seen.problems, "tests": seen.tests}),
                );
            }
            Some(Part::Tests) => ("tests", record.tests.as_bytes()),
            Some(Part::Files) => ("files", record.files.as_bytes()),
        };
        let start = a.offset.min(data.len());
        let end = start.saturating_add(PART_BYTES).min(data.len());
        Ok(
            json!({"change": record.name(), "part": name, "size": data.len(), "offset": start,
            "hex": hex(data.get(start..end).unwrap_or_default()), "next_offset": (end < data.len()).then_some(end)}),
        )
    }

    /// Check a signed decision. Nothing happens here yet.
    pub fn decide(
        &self,
        policy: &Policy,
        a: &DecideArgs,
        now: i64,
    ) -> Outcome<(Record, Grant, String)> {
        let (record, grant) = self.waiting(policy, &a.change, now)?;
        let approver = a.approver(&policy.approvers, &record.statement(), now)?;
        Ok((record, grant, approver.name.clone()))
    }

    pub fn discard(&self, id: u64, by: &str) -> Outcome<Value> {
        self.step(id, State::Waiting, |record| {
            record.state = State::Discarded;
            record.decide(by);
        })
        .map(|record| json!({"change": record.name(), "state": record.state.name()}))
    }

    /// Merge exactly what was approved. The approval is used up before GitHub hears of it.
    pub fn merge(&self, policy: &Policy, grant: &Grant, id: u64, by: &str) -> Outcome<Value> {
        let record = self.step(id, State::Waiting, |record| {
            record.state = State::Merging;
            record.decide(by);
        })?;
        let stop = |fault: Fault| -> Fault {
            // If even this cannot be saved, the record stays at merging and is settled later.
            let _ = self.step(id, State::Merging, |record| {
                record.state = State::Failed;
                record.note = Some(fault.message.clone());
            });
            fault
        };
        let github = github(policy).map_err(stop)?;
        let seen = look::look(&github, grant, record.pull).map_err(stop)?;
        if seen.head != record.head || seen.main != record.main {
            return Err(stop(Fault::new(
                "conflict",
                "It changed after you looked, so nothing was merged.",
            )));
        }
        if !seen.problems.is_empty() {
            return Err(stop(Fault::new(
                "not_ready",
                format!("Nothing was merged. {}", seen.problems.join(" ")),
            )));
        }
        let title = match record.method {
            Method::Merge => format!("Merge pull request #{}", record.pull),
            Method::Squash => format!("{} (#{})", record.title, record.pull),
        };
        let body = json!({"sha": record.head, "merge_method": record.method.name(), "commit_title": title,
            "commit_message": if record.method == Method::Merge { record.title.as_str() } else { "" }});
        let made = match github.merge(&record.repository, record.pull, &body) {
            Ok((200, answer)) if answer.get("merged").and_then(Value::as_bool) == Some(true) => {
                commit(&answer, "/sha").ok()
            }
            Ok((405 | 409 | 422, _)) => {
                return Err(stop(Fault::new(
                    "conflict",
                    "GitHub refused, because it changed or a rule is not met. Nothing was merged.",
                )))
            }
            Ok((401 | 403 | 404, _)) => {
                return Err(stop(Fault::denied(
                    "The key for GitHub may not merge this. Nothing was merged.",
                )))
            }
            // Lost on the way. Only GitHub knows, so ask it.
            _ => None,
        };
        let made = match made {
            Some(made) => made,
            None => (0..3)
                .find_map(|_| {
                    std::thread::sleep(Duration::from_secs(1));
                    self.became(&github, &record).ok().flatten()
                })
                .ok_or_else(|| Fault::unavailable("GitHub did not say whether it was merged. Look there before you ask again."))?,
        };
        // Someone who listed the merges meanwhile may have settled it already.
        let done = self.finish(&github, &record, made).or_else(|fault| {
            self.load(id)
                .ok()
                .filter(|record| record.state == State::Merged)
                .ok_or(fault)
        })?;
        Ok(
            json!({"change": done.name(), "state": "merged", "commit": done.commit, "as_tested": done.as_tested}),
        )
    }

    /// The commit that GitHub made of this merge, if it made one.
    fn became(&self, github: &GitHub, record: &Record) -> Outcome<Option<String>> {
        let now = github.get(&format!(
            "/repos/{}/pulls/{}",
            record.repository, record.pull
        ))?;
        if now.get("merged").and_then(Value::as_bool) != Some(true)
            || commit(&now, "/head/sha")? != record.head
        {
            return Ok(None);
        }
        commit(&now, "/merge_commit_sha").map(Some)
    }

    /// Compare the new main version with what was tested, and say so either way.
    fn finish(&self, github: &GitHub, record: &Record, made: String) -> Outcome<Record> {
        let read = |id: &str| github.get(&format!("/repos/{}/git/commits/{id}", record.repository));
        let as_tested = read(&made).and_then(|new| {
            let same = commit(&new, "/tree/sha")? == commit(&read(&record.head)?, "/tree/sha")?;
            Ok(same && commit(&new, "/parents/0/sha")? == record.main)
        });
        self.step(record.id, State::Merging, |record| {
            record.state = State::Merged;
            record.commit = Some(made);
            record.as_tested = as_tested.ok();
        })
    }

    /// Find out what became of a merge whose answer got lost.
    fn settle(&self, policy: &Policy, grant: &Grant, record: Record, now: i64) -> Record {
        if record.state != State::Merging || grant.repository != record.repository {
            return record;
        }
        let Ok(github) = github(policy) else {
            return record;
        };
        match self.became(&github, &record) {
            Ok(Some(made)) => self.finish(&github, &record, made).unwrap_or(record),
            Ok(None)
                if record
                    .decided_at
                    .as_deref()
                    .and_then(clock::parse_utc)
                    .is_none_or(|at| now - at > SETTLE_SECONDS) =>
            {
                self.step(record.id, State::Merging, |record| {
                    record.state = State::Failed;
                    record.note = Some("GitHub did not merge it.".into());
                })
                .unwrap_or(record)
            }
            _ => record,
        }
    }
}
