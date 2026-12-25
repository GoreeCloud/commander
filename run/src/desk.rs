//! Commands that wait for the owner, and what became of them.

use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use gc_commander::changes::approval::{DecideArgs, Decision, MAX_LIFE};
use gc_commander::changes::{fresh_nonce, private_file, private_folder};
use gc_commander::clock;
use gc_commander::fault::{Fault, Outcome};
use rustix::fs::{flock, FlockOperation};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::policy::{check_program, plain_line, readable_word, Meaning, Policy, MAX_SECONDS};

const MAX_WAITING: usize = 10;
const MAX_RUNNING: usize = 4;
const MAX_LISTED: usize = 50;
const MAX_WORDS: usize = 200;
const MAX_COMMAND_BYTES: usize = 8 * 1024;
/// A command that is longer than this is not read in passing.
const EASY_CHARACTERS: usize = 300;
const MAX_REASON: usize = 300;
/// A forgotten request must not run much later, when everything has changed.
const MAX_WAIT_SECONDS: i64 = 3_600;
/// How long the start of an approved command may take.
const START_SECONDS: i64 = 30;
/// How much of the end the phone shows.
const ENDING_BYTES: u64 = 4 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Waiting,
    Discarded,
    /// Taken back by the client before the owner decided.
    Withdrawn,
    /// Approved and about to run. An approval is used up from here on.
    Starting,
    Running,
    /// It ended by itself. The exit code says how.
    Finished,
    Stopped,
    TimeLimit,
    AccessEnded,
    /// It could not be started, or nobody knows how it ended.
    Failed,
}

impl State {
    pub fn name(self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Discarded => "discarded",
            Self::Withdrawn => "withdrawn",
            Self::Starting => "starting",
            Self::Running => "running",
            Self::Finished => "finished",
            Self::Stopped => "stopped",
            Self::TimeLimit => "time_limit",
            Self::AccessEnded => "access_ended",
            Self::Failed => "failed",
        }
    }

    pub fn under_way(self) -> bool {
        matches!(self, Self::Starting | Self::Running)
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
    pub device: String,
    pub title: String,
    /// The program and every word after it.
    pub command: Vec<String>,
    pub folder: String,
    pub place: String,
    pub can: String,
    pub undo: String,
    pub affects: Option<String>,
    pub seconds: u64,
    pub reason: String,
    pub care: bool,
    /// What the client asked for, to check it against the policy once more.
    pub below: Option<String>,
    pub decided: Option<String>,
    pub decided_at: Option<String>,
    pub started: Option<String>,
    pub ended: Option<String>,
    pub exit_code: Option<i32>,
    pub note: Option<String>,
}

impl Record {
    pub fn name(&self) -> String {
        format!("r{}", self.id)
    }

    fn decide(&mut self, by: &str) {
        self.decided = Some(by.to_owned());
        self.decided_at = Some(clock::format_utc(clock::now()));
    }

    pub fn target(&self) -> String {
        format!(
            "{}: {} ({})",
            self.folder,
            Value::from(self.command.clone()),
            self.name()
        )
    }

    /// How many seconds it ran.
    fn took(&self) -> Option<i64> {
        let at = |time: &Option<String>| time.as_deref().and_then(clock::parse_utc);
        Some((at(&self.ended)? - at(&self.started)?).max(0))
    }

    fn lapsed(&self, now: i64) -> bool {
        clock::parse_utc(&self.asked).is_none_or(|asked| now - asked > MAX_WAIT_SECONDS)
    }

    fn summary(&self, now: i64) -> Value {
        let state = if self.state == State::Waiting && self.lapsed(now) {
            "lapsed"
        } else {
            self.state.name()
        };
        json!({"request": self.name(), "state": state, "grant": self.grant, "command": self.command,
            "asked": self.asked, "exit_code": self.exit_code, "seconds": self.took(), "note": self.note})
    }

    /// Every fact about the command, one on each line, as the phone signs it.
    /// The first line differs from Commander's others, so none can stand in for another.
    fn statement(&self) -> String {
        let quote = |text: &str| Value::from(text).to_string();
        format!(
            "GoreeCloud command approval 1\nchange: {}\nnonce: {}\nasked: {}\nclient: {}\ngrant: {}\ndevice: {}\ntitle: {}\ncommand: {}\nfolder: {}\nplace: {}\ncan: {}\nundo: {}\naffects: {}\nseconds: {}\nreason: {}\ncare: {}\n",
            self.name(), self.nonce, self.asked, quote(&self.client), quote(&self.grant), quote(&self.device),
            quote(&self.title), Value::from(self.command.clone()), quote(&self.folder), quote(&self.place),
            quote(&self.can), quote(&self.undo), self.affects.as_deref().map_or_else(|| "-".to_owned(), quote),
            self.seconds, quote(&self.reason), if self.care { "yes" } else { "no" },
        )
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct NoArgs {}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RequestArgs {
    grant: String,
    program: String,
    #[serde(default)]
    words: Vec<String>,
    folder: Option<String>,
    seconds: Option<u64>,
    reason: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct OutputArgs {
    request: String,
    #[serde(default)]
    offset: u64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StopArgs {
    grant: String,
    request: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadArgs {
    change: String,
}

/// A decision whose signature was checked.
#[derive(Debug)]
pub struct Decided {
    pub record: Record,
    pub apply: bool,
    pub by: String,
}

fn args<T: serde::de::DeserializeOwned>(value: &Value) -> Outcome<T> {
    T::deserialize(value).map_err(|_| Fault::invalid("The arguments do not match this tool."))
}

fn missing() -> Fault {
    Fault::new("not_found", "There is no such request.")
}

pub fn parse_id(name: &str) -> Outcome<u64> {
    name.strip_prefix('r')
        .filter(|number| !number.starts_with(['0', '+']))
        .and_then(|number| number.parse().ok())
        .ok_or_else(missing)
}

/// Held by whoever carries out a command, for as long as it runs.
#[derive(Debug)]
pub struct Held {
    _file: fs::File,
}

#[derive(Debug, Clone)]
pub struct Desk {
    folder: PathBuf,
}

impl Desk {
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self {
            folder: folder.into(),
        }
    }

    fn failed() -> Fault {
        Fault::unavailable("the requests cannot be saved.")
    }

    fn folder(&self) -> Outcome<&Path> {
        private_folder(Some(&self.folder))
    }

    fn lock(&self) -> Outcome<Held> {
        let file = private_file(&self.folder()?.join("lock"), false).map_err(|_| Self::failed())?;
        flock(&file, FlockOperation::LockExclusive).map_err(|_| Self::failed())?;
        Ok(Held { _file: file })
    }

    /// Only one program carries out a command. Nothing if another one does.
    pub fn hold(&self, id: u64) -> Outcome<Option<Held>> {
        let file = private_file(&self.folder()?.join(format!("r{id}.held")), false)
            .map_err(|_| Self::failed())?;
        Ok(flock(&file, FlockOperation::NonBlockingLockExclusive)
            .ok()
            .map(|()| Held { _file: file }))
    }

    pub fn output_file(&self, id: u64, new: bool) -> Outcome<fs::File> {
        let path = self.folder()?.join(format!("r{id}.out"));
        if new {
            private_file(&path, true)
        } else {
            fs::File::open(path)
        }
        .map_err(|_| Self::failed())
    }

    fn ids(&self) -> Outcome<Vec<u64>> {
        let entries = fs::read_dir(self.folder()?).map_err(|_| Self::failed())?;
        let mut ids: Vec<u64> = entries
            .filter_map(|entry| {
                let name = entry.ok()?.file_name();
                parse_id(name.to_str()?.strip_suffix(".json")?).ok()
            })
            .collect();
        ids.sort_unstable();
        Ok(ids)
    }

    pub fn load(&self, id: u64) -> Outcome<Record> {
        let path = self.folder()?.join(format!("r{id}.json"));
        let record: Record = serde_json::from_slice(&fs::read(path).map_err(|_| missing())?)
            .map_err(|_| missing())?;
        if record.id == id {
            Ok(record)
        } else {
            Err(missing())
        }
    }

    fn save(&self, record: &Record) -> Outcome<()> {
        let folder = self.folder()?;
        let text = serde_json::to_vec(record).map_err(|_| Self::failed())?;
        let fresh = folder.join("new");
        let _ = fs::remove_file(&fresh);
        private_file(&fresh, true)
            .and_then(|mut file| file.write_all(&text).and_then(|()| file.sync_all()))
            .and_then(|()| fs::rename(&fresh, folder.join(format!("{}.json", record.name()))))
            .and_then(|()| fs::File::open(folder)?.sync_all())
            .map_err(|_| Self::failed())
    }

    /// Move a record on, but only from a state it is expected to be in.
    pub fn step(
        &self,
        id: u64,
        from: &[State],
        change: impl FnOnce(&mut Record),
    ) -> Outcome<Record> {
        let _lock = self.lock()?;
        let mut record = self.load(id)?;
        if !from.contains(&record.state) {
            return Err(Fault::invalid(format!(
                "That request is {} already.",
                record.state.name()
            )));
        }
        change(&mut record);
        self.save(&record)?;
        Ok(record)
    }

    /// Notice a command that nobody carries out any more, such as after a restart.
    fn settle(&self, record: Record, now: i64) -> Record {
        if !record.state.under_way() {
            return record;
        }
        let decided = record.decided_at.as_deref().and_then(clock::parse_utc);
        let fresh =
            record.state == State::Starting && decided.is_some_and(|at| now - at <= START_SECONDS);
        if fresh || !matches!(self.hold(record.id), Ok(Some(_))) {
            return record;
        }
        let id = record.id;
        // It may have ended between reading it and trying the lock.
        self.step(id, &[State::Starting, State::Running], |record| {
            record.note = Some(if record.state == State::Starting {
                "It did not start.".into()
            } else {
                "It ended without a result, such as when the computer restarted. Check what it did."
                    .into()
            });
            record.state = State::Failed;
            record.ended = Some(clock::format_utc(now));
        })
        .or_else(|_| self.load(id))
        .unwrap_or(record)
    }

    pub fn access(&self, policy: &Policy, arguments: &Value, now: i64) -> Outcome<Value> {
        let NoArgs {} = args(arguments)?;
        let grants: Vec<Value> = policy
            .grants
            .iter()
            .map(|grant| {
                let commands: Vec<Value> = grant
                    .commands
                    .iter()
                    .map(|known| json!({"program": known.program, "words": known.words, "more_words": known.more, "title": known.title}))
                    .collect();
                json!({"grant": grant.id, "place": grant.place, "active": !grant.expired(now), "ends": grant.expires_at,
                    "commands": commands, "any_other_program": grant.anything})
            })
            .collect();
        Ok(
            json!({"device": policy.device_label, "approval": "The owner approves each command on a phone.",
            "phones": policy.approvers.len(), "grants": grants}),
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
        let grant = policy.grant(&a.grant, now)?;
        let seconds = a.seconds.unwrap_or(600);
        if !(1..=MAX_SECONDS).contains(&seconds) {
            return Err(Fault::invalid(format!(
                "seconds must be 1 to {MAX_SECONDS}."
            )));
        }
        if !plain_line(&a.reason, MAX_REASON) {
            return Err(Fault::invalid(format!(
                "Give the reason in one line of at most {MAX_REASON} characters."
            )));
        }
        let bytes: usize = a.words.iter().map(|word| word.len() + 1).sum();
        if a.words.len() > MAX_WORDS || bytes + a.program.len() > MAX_COMMAND_BYTES {
            return Err(Fault::invalid(
                "That command is too long to approve on a phone.",
            ));
        }
        if !readable_word(&a.program) || !a.words.iter().all(|word| readable_word(word)) {
            return Err(Fault::invalid(
                "That command holds characters that the owner could not see.",
            ));
        }
        let meaning = grant.meaning(&a.program, &a.words)?;
        check_program(&meaning.program)?;
        let start = grant.start(a.folder.as_deref())?;
        let folder = start
            .to_str()
            .filter(|path| readable_word(path) && !path.contains(['\n', '\t']))
            .ok_or_else(|| Fault::invalid("The name of that folder cannot be shown."))?;
        let root = grant.folder.canonicalize().map_err(|_| missing())?;
        let below = start
            .strip_prefix(&root)
            .ok()
            .and_then(Path::to_str)
            .unwrap_or_default();
        let place = if below.is_empty() {
            grant.place.clone()
        } else {
            format!("{} / {}", grant.place, below.replace('/', " / "))
        };
        let command: Vec<String> = std::iter::once(meaning.program.clone())
            .chain(a.words.iter().cloned())
            .collect();
        let hard = command.iter().any(|word| word.contains(['\n', '\t']))
            || command
                .iter()
                .map(|word| word.chars().count() + 1)
                .sum::<usize>()
                > EASY_CHARACTERS;

        let _lock = self.lock()?;
        let ids = self.ids()?;
        let mut waiting = 0;
        for id in &ids {
            let old = self.load(*id)?;
            waiting += usize::from(old.state == State::Waiting && !old.lapsed(now));
        }
        if waiting >= MAX_WAITING {
            return Err(Fault::unavailable(
                "Too many commands wait for the owner already.",
            ));
        }
        let record = Record {
            id: ids.last().map_or(1, |last| last.saturating_add(1)),
            state: State::Waiting,
            nonce: fresh_nonce()?,
            asked: clock::format_utc(now),
            client: client.to_owned(),
            grant: grant.id.clone(),
            device: policy.device_label.clone(),
            title: meaning.title,
            command,
            folder: folder.to_owned(),
            place,
            can: meaning.can,
            undo: meaning.undo,
            affects: meaning.affects,
            seconds,
            reason: a.reason,
            care: meaning.care || hard,
            below: a.folder,
            decided: None,
            decided_at: None,
            started: None,
            ended: None,
            exit_code: None,
            note: None,
        };
        self.save(&record)?;
        Ok(record)
    }

    /// The policy must still say the same as when it was asked.
    pub fn unchanged(record: &Record, policy: &Policy, now: i64) -> Outcome<()> {
        let grant = policy.grant(&record.grant, now)?;
        let changed = || Fault::denied("The owner's policy changed since this was asked.");
        let (program, words) = record.command.split_first().ok_or_else(changed)?;
        let Meaning {
            program: now_program,
            title,
            can,
            undo,
            affects,
            care,
        } = grant.meaning(program, words)?;
        let same = &now_program == program
            && title == record.title
            && can == record.can
            && undo == record.undo
            && affects == record.affects
            && (record.care || !care)
            && policy.device_label == record.device
            && record.place.starts_with(&grant.place);
        if !same {
            return Err(changed());
        }
        if grant.start(record.below.as_deref())?.to_str() != Some(record.folder.as_str()) {
            return Err(changed());
        }
        check_program(program)
    }

    /// A request in a grant that is still open.
    fn open(&self, policy: &Policy, name: &str, now: i64) -> Outcome<Record> {
        policy.ensure_open()?;
        let record = self.settle(self.load(parse_id(name)?)?, now);
        policy.grant(&record.grant, now)?;
        Ok(record)
    }

    fn waiting(&self, policy: &Policy, name: &str, now: i64) -> Outcome<Record> {
        let record = self.open(policy, name, now)?;
        if record.state != State::Waiting {
            return Err(Fault::invalid(format!(
                "That request is {}, not waiting.",
                record.state.name()
            )));
        }
        if record.lapsed(now) {
            return Err(Fault::denied(
                "That request is too old. It has to be asked again.",
            ));
        }
        Self::unchanged(&record, policy, now)?;
        Ok(record)
    }

    pub fn list(&self, policy: &Policy, arguments: &Value, now: i64) -> Outcome<Value> {
        let NoArgs {} = args(arguments)?;
        let mut found = Vec::new();
        for id in self.ids()?.into_iter().rev().take(MAX_LISTED) {
            if let Ok(record) = self.open(policy, &format!("r{id}"), now) {
                found.push(record.summary(now));
            }
        }
        Ok(json!({"requests": found}))
    }

    /// A page of what an approved command wrote, for the client that asked.
    pub fn output(&self, policy: &Policy, arguments: &Value, now: i64) -> Outcome<Value> {
        let a: OutputArgs = args(arguments)?;
        let record = self.open(policy, &a.request, now)?;
        let mut answer = record.summary(now);
        if let Ok(mut file) = self.output_file(record.id, false) {
            let size = file.metadata().map_err(|_| Self::failed())?.len();
            let start = a.offset.min(size);
            let mut page = Vec::new();
            file.seek(SeekFrom::Start(start))
                .and_then(|_| file.take(64 * 1024).read_to_end(&mut page))
                .map_err(|_| Self::failed())?;
            let end = start + page.len() as u64;
            answer["text"] = json!(String::from_utf8_lossy(&page));
            answer["next_offset"] = json!(end);
            answer["more_ready"] = json!(end < size);
        }
        Ok(answer)
    }

    /// The client takes back what it asked for, or stops it.
    pub fn withdraw(&self, policy: &Policy, arguments: &Value, now: i64) -> Outcome<Value> {
        let a: StopArgs = args(arguments)?;
        let record = self.open(policy, &a.request, now)?;
        if record.grant != a.grant {
            return Err(missing());
        }
        if record.state == State::Waiting {
            let done = self.step(record.id, &[State::Waiting], |record| {
                record.state = State::Withdrawn
            })?;
            return Ok(done.summary(now));
        }
        self.stop(record.id)
    }

    /// Ask whoever carries it out to stop.
    pub fn stop(&self, id: u64) -> Outcome<Value> {
        let record = self.load(id)?;
        if !record.state.under_way() {
            return Err(Fault::invalid(format!(
                "That request is {} already.",
                record.state.name()
            )));
        }
        private_file(&self.folder()?.join(format!("r{id}.stop")), false)
            .map_err(|_| Self::failed())?;
        Ok(json!({"change": record.name(), "state": "stopping"}))
    }

    pub fn told_to_stop(&self, id: u64) -> bool {
        self.folder.join(format!("r{id}.stop")).exists()
    }

    pub fn proposals(&self, policy: &Policy, arguments: &Value, now: i64) -> Outcome<Value> {
        let NoArgs {} = args(arguments)?;
        policy.ensure_open()?;
        let (mut waiting, mut running) = (Vec::new(), Vec::new());
        for id in self.ids()?.into_iter().rev() {
            let name = format!("r{id}");
            if self.waiting(policy, &name, now).is_ok() {
                waiting.push(json!({"change": name}));
            } else if self
                .open(policy, &name, now)
                .is_ok_and(|record| record.state.under_way())
            {
                running.push(json!({"change": name}));
            }
        }
        Ok(json!({"device": policy.device_label, "proposals": waiting, "running": running}))
    }

    /// The statement to sign: to run it, to turn it down, or to stop it.
    pub fn proposal(&self, policy: &Policy, arguments: &Value, now: i64) -> Outcome<Value> {
        let a: ReadArgs = args(arguments)?;
        let record = self.open(policy, &a.change, now)?;
        if !record.state.under_way() {
            self.waiting(policy, &a.change, now)?;
        }
        Ok(
            json!({"change": record.name(), "statement": record.statement(), "state": record.state.name(),
            "longest_wait_seconds": MAX_LIFE, "deny_keys": true}),
        )
    }

    /// How it went, with the end of what it wrote.
    pub fn outcome(&self, policy: &Policy, arguments: &Value, now: i64) -> Outcome<Value> {
        let a: ReadArgs = args(arguments)?;
        let record = self.open(policy, &a.change, now)?;
        let mut ending = Vec::new();
        let mut cut = false;
        if !record.state.under_way() {
            if let Ok(mut file) = self.output_file(record.id, false) {
                let size = file.metadata().map_err(|_| Self::failed())?.len();
                cut = size > ENDING_BYTES;
                file.seek(SeekFrom::Start(size.saturating_sub(ENDING_BYTES)))
                    .and_then(|_| file.take(ENDING_BYTES).read_to_end(&mut ending))
                    .map_err(|_| Self::failed())?;
            }
        }
        Ok(
            json!({"change": record.name(), "state": record.state.name(), "exit_code": record.exit_code,
            "seconds": record.took(), "note": record.note, "ending": String::from_utf8_lossy(&ending), "cut": cut}),
        )
    }

    /// Check a signed decision. Nothing happens here yet. To turn down a
    /// command that already runs means to stop it.
    pub fn decide(&self, policy: &Policy, a: &DecideArgs, now: i64) -> Outcome<Decided> {
        let mut record = self.open(policy, &a.change, now)?;
        let apply = a.decision == Decision::Apply;
        if apply || !record.state.under_way() {
            record = self.waiting(policy, &a.change, now)?;
        }
        let by = a
            .approver(&policy.approvers, &record.statement(), now)?
            .name
            .clone();
        Ok(Decided { record, apply, by })
    }

    pub fn discard(&self, id: u64, by: &str) -> Outcome<Value> {
        self.step(id, &[State::Waiting], |record| {
            record.state = State::Discarded;
            record.decide(by);
        })
        .map(|record| json!({"change": record.name(), "state": record.state.name()}))
    }

    /// Use up the approval. Only after this may anything start.
    pub fn begin(&self, id: u64, by: &str) -> Outcome<Record> {
        let running = self
            .ids()?
            .into_iter()
            .filter_map(|id| self.load(id).ok())
            .filter(|record| record.state.under_way());
        if running.count() >= MAX_RUNNING {
            return Err(Fault::new(
                "busy",
                format!(
                    "{MAX_RUNNING} approved commands are running already. Nothing was started."
                ),
            ));
        }
        self.step(id, &[State::Waiting], |record| {
            record.state = State::Starting;
            record.decide(by);
        })
    }

    pub fn did_not_start(&self, id: u64) {
        let _ = self.step(id, &[State::Starting], |record| {
            record.state = State::Failed;
            record.note = Some("It could not be started.".into());
            record.ended = Some(clock::format_utc(clock::now()));
        });
    }
}
