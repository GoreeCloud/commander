//! Changing text files, with a before and after, a check and a way back.
//!
//! A change names the exact version of the file it was made for. The new
//! version is swapped in as one step and the old one is then compared with
//! that name. If another program changed the file in between, the swap is
//! reversed and nothing is lost. A copy of the old version is kept, so every
//! change can be undone.

pub mod approval;
mod arrange;

use std::fs::{self, DirBuilder, File};
use std::io::{Read, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use rustix::fs::{
    fchmod, flistxattr, flock, fstat, fsync, openat, renameat_with, unlinkat, AtFlags, FileType,
    FlockOperation, Mode, OFlags, RenameFlags, Stat,
};
use rustix::io::Errno;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::access::Scope;
use crate::clock;
use crate::fault::{Fault, Outcome};
use crate::policy::{Capability, ChangeMode, Grant, Policy};
use crate::receipts::hex;
use crate::work::{Area, Made};

const MAX_BYTES: usize = 2 * 1024 * 1024;
const MAX_SAVED_BYTES: usize = crate::work::MAX_RESULT_BYTES as usize;
const MAX_EDITS: usize = 50;
const MAX_CHANGES: u64 = 10_000;
const DIFF_LINES: usize = 200;
const DIFF_BYTES: usize = 16 * 1024;
const NEEDS: &[Capability] = &[Capability::Write, Capability::Read];

pub const NAMES: [&str; 4] = ["edit_file", "list_changes", "undo_change", "write_file"];
pub use arrange::NAMES as FOLDER_NAMES;

/// Files that make other programs run something. They can be read, but a
/// change to them would reach beyond the shared folder.
const STARTUP_NAMES: &[&str] = &[
    ".git",
    ".gitconfig",
    ".gitmodules",
    ".husky",
    ".bashrc",
    ".bash_profile",
    ".bash_login",
    ".bash_logout",
    ".profile",
    ".zshrc",
    ".zshenv",
    ".zprofile",
    ".zlogin",
    ".config",
    ".local",
    ".cargo",
    ".vscode",
    ".idea",
    ".claude",
    ".cursor",
    ".mcp.json",
    "autostart",
];

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Edit {
    old: String,
    new: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EditArgs {
    grant: String,
    path: String,
    sha256: String,
    edits: Vec<Edit>,
    #[serde(default)]
    preview: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct WriteArgs {
    grant: String,
    path: String,
    text: String,
    sha256: Option<String>,
    #[serde(default)]
    preview: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SaveArgs {
    grant: String,
    path: String,
    to: Option<String>,
    sha256: Option<String>,
    #[serde(default)]
    preview: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct UndoArgs {
    change: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ListArgs {
    limit: Option<usize>,
}

fn args<T: serde::de::DeserializeOwned>(value: &Value) -> Outcome<T> {
    T::deserialize(value).map_err(|_| Fault::invalid("The arguments do not match this tool."))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Waiting for the owner.
    Proposed,
    /// Being made. Seen later, this means Commander was cut off here.
    Applying,
    Applied,
    Undone,
    Discarded,
    Failed,
}

impl State {
    pub fn name(self) -> &'static str {
        match self {
            Self::Proposed => "proposed",
            Self::Applying => "applying",
            Self::Applied => "applied",
            Self::Undone => "undone",
            Self::Discarded => "discarded",
            Self::Failed => "failed",
        }
    }
}

/// What a change does. Records from before 0.5.0 only wrote files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    Write,
    CreateFolder,
    Move,
    Remove,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    pub id: u64,
    pub time: String,
    pub client: String,
    pub grant: String,
    pub path: String,
    #[serde(default)]
    pub kind: Kind,
    /// Where a moved item goes.
    #[serde(default)]
    pub to: Option<String>,
    /// Whether the moved or removed item is a folder.
    #[serde(default)]
    pub folder: bool,
    /// The permissions of a removed file.
    #[serde(default)]
    pub mode: Option<u32>,
    /// Missing when the change creates something. For a removed folder it is
    /// the digest of the list of its contents.
    pub before_sha256: Option<String>,
    pub after_sha256: Option<String>,
    /// Only matters for a new file. A replaced one keeps its permissions.
    #[serde(default)]
    pub executable: bool,
    /// Makes the statement for an approval unlike any other.
    #[serde(default)]
    pub nonce: Option<String>,
    pub state: State,
}

impl Record {
    pub fn name(&self) -> String {
        format!("e{}", self.id)
    }

    pub fn kind_name(&self) -> &'static str {
        match self.kind {
            Kind::Write if self.before_sha256.is_some() => "edit",
            Kind::Write => "create",
            Kind::CreateFolder => "create folder",
            Kind::Move => "move",
            Kind::Remove => "remove",
        }
    }

    /// The path, or both paths of a move.
    pub fn target(&self) -> String {
        match &self.to {
            Some(to) => format!("{} -> {to}", self.path),
            None => self.path.clone(),
        }
    }

    fn answer(&self, sha256: Option<&String>) -> Value {
        json!({
            "change": self.name(), "state": self.state.name(), "path": self.path, "to": self.to, "sha256": sha256
        })
    }

    fn summary(&self) -> Value {
        json!({
            "change": self.name(),
            "time": self.time,
            "grant": self.grant,
            "path": self.path,
            "to": self.to,
            "kind": self.kind_name(),
            "state": self.state.name()
        })
    }
}

/// A change that passed every check and has no number yet.
struct Draft {
    kind: Kind,
    path: String,
    to: Option<String>,
    folder: bool,
    mode: Option<u32>,
    executable: bool,
    before: Option<Vec<u8>>,
    after: Option<Vec<u8>>,
    diff: Diff,
}

impl Draft {
    fn new(kind: Kind, path: String, diff: Diff) -> Self {
        Self {
            kind,
            path,
            to: None,
            folder: false,
            mode: None,
            executable: false,
            before: None,
            after: None,
            diff,
        }
    }
}

/// What a request leads to once every check has passed.
#[derive(Debug)]
pub enum Ready {
    /// Nothing more to do: a preview, or a proposal for the owner.
    Answer(Value),
    /// Make the change, once its receipt is written.
    Apply {
        id: u64,
        diff: Diff,
    },
    Undo {
        id: u64,
    },
}

#[derive(Debug, Clone)]
pub struct Diff {
    pub text: String,
    pub cut: bool,
}

#[derive(Debug)]
pub struct Changes {
    folder: Option<PathBuf>,
    /// Commander's own files. No grant that holds them can be changed.
    own: Vec<PathBuf>,
}

struct Lock {
    _file: File,
}

fn unavailable(why: &str) -> Fault {
    Fault::unavailable(format!("Changes are off: {why}"))
}

fn conflict() -> Fault {
    Fault::new(
        "changed_meanwhile",
        "The file is not the version you read. Read it again first.",
    )
}

pub fn digest(data: &[u8]) -> String {
    hex(&Sha256::digest(data))
}

impl Changes {
    pub fn new(folder: Option<PathBuf>, policy: &Path, receipts: &Path) -> Self {
        let mut own = vec![policy.to_owned(), receipts.to_owned()];
        own.extend(folder.clone());
        own.extend(std::env::current_exe().ok());
        Self { folder, own }
    }

    // Requests from a client.

    pub fn prepare_edit(
        &self,
        policy: &Policy,
        arguments: &Value,
        client: &str,
        now: i64,
    ) -> Outcome<Ready> {
        let a: EditArgs = args(arguments)?;
        if a.edits.is_empty() || a.edits.len() > MAX_EDITS {
            return Err(Fault::invalid(format!("Give 1 to {MAX_EDITS} edits.")));
        }
        let grant = policy.grant(&a.grant, NEEDS, now)?;
        let place = self.place(policy, grant, &a.path)?;
        let before = place
            .current()?
            .ok_or_else(|| Fault::new("not_found", "Nothing exists at that path."))?;
        if digest(&before) != a.sha256 {
            return Err(conflict());
        }
        let mut text = String::from_utf8(before.clone())
            .ok()
            .filter(|text| !text.contains('\0'))
            .ok_or_else(|| Fault::new("not_text", "Only UTF-8 text files can be edited."))?;
        for (index, edit) in a.edits.iter().enumerate() {
            let number = index + 1;
            let mut places = text.match_indices(&edit.old);
            let found = places.next().map(|(at, _)| at);
            let Some(at) = found.filter(|_| !edit.old.is_empty()) else {
                return Err(Fault::new(
                    "no_match",
                    format!("Edit {number}: the old text is not in the file."),
                ));
            };
            if places.next().is_some() {
                return Err(Fault::new("no_match", format!("Edit {number}: the old text is there more than once. Include more around it.")));
            }
            text.replace_range(at..at + edit.old.len(), &edit.new);
            if text.len() > MAX_BYTES {
                return Err(too_large());
            }
        }
        self.prepare(
            grant,
            &place,
            Some(before),
            Made::text(text),
            a.preview,
            client,
        )
    }

    pub fn prepare_write(
        &self,
        policy: &Policy,
        arguments: &Value,
        client: &str,
        now: i64,
    ) -> Outcome<Ready> {
        let a: WriteArgs = args(arguments)?;
        if a.text.len() > MAX_BYTES {
            return Err(too_large());
        }
        if a.text.contains('\0') {
            return Err(Fault::invalid("Only text can be written."));
        }
        let grant = policy.grant(&a.grant, NEEDS, now)?;
        let place = self.place(policy, grant, &a.path)?;
        let before = place.current_if(a.sha256.as_deref())?;
        self.prepare(grant, &place, before, Made::text(a.text), a.preview, client)
    }

    /// Take a file that a command made in the work area.
    pub fn prepare_result(
        &self,
        policy: &Policy,
        arguments: &Value,
        client: &str,
        now: i64,
    ) -> Outcome<Ready> {
        let a: SaveArgs = args(arguments)?;
        let grant = policy.grant(
            &a.grant,
            &[Capability::Write, Capability::Read, Capability::Run],
            now,
        )?;
        let mut place = self.place(policy, grant, a.to.as_ref().unwrap_or(&a.path))?;
        place.limit = MAX_SAVED_BYTES;
        let made = Area::open(self.folder.as_deref(), grant)?.read(&a.path, &policy.deny_names)?;
        let before = place.current_if(a.sha256.as_deref())?;
        self.prepare(grant, &place, before, made, a.preview, client)
    }

    fn prepare(
        &self,
        grant: &Grant,
        place: &Place,
        before: Option<Vec<u8>>,
        made: Made,
        preview: bool,
        client: &str,
    ) -> Outcome<Ready> {
        let Made {
            data: after,
            executable,
        } = made;
        if before.as_deref() == Some(after.as_slice()) {
            return Err(Fault::invalid("That would not change anything."));
        }
        let diff = describe(
            before.as_deref().unwrap_or_default(),
            &after,
            executable && before.is_none(),
            DIFF_LINES,
            DIFF_BYTES,
        );
        let draft = Draft {
            executable,
            before,
            after: Some(after),
            ..Draft::new(Kind::Write, place.path.clone(), diff)
        };
        self.enter(grant, draft, preview, client)
    }

    /// Show a preview, keep a proposal for the owner, or get ready to act.
    fn enter(&self, grant: &Grant, draft: Draft, preview: bool, client: &str) -> Outcome<Ready> {
        let Draft {
            before,
            after,
            diff,
            ..
        } = draft;
        let before_sha256 = before.as_deref().map(digest);
        if preview {
            let mut answer = json!({
                "state": "preview", "path": draft.path, "difference": diff.text, "difference_cut": diff.cut
            });
            if draft.kind == Kind::Remove {
                answer["sha256"] = json!(before_sha256);
            }
            return Ok(Ready::Answer(answer));
        }
        let review = grant.change_mode() == ChangeMode::Review;
        let _lock = self.lock()?;
        let record = Record {
            id: self.next_id()?,
            time: clock::format_utc(clock::now()),
            client: client.chars().take(64).collect(),
            grant: grant.id.clone(),
            path: draft.path,
            kind: draft.kind,
            to: draft.to,
            folder: draft.folder,
            mode: draft.mode,
            before_sha256,
            after_sha256: after.as_deref().map(digest),
            executable: draft.executable,
            nonce: Some(fresh_nonce()?),
            state: if review {
                State::Proposed
            } else {
                State::Applying
            },
        };
        self.save(&record, before.as_deref(), after.as_deref())?;
        Ok(if review {
            Ready::Answer(json!({
                "change": record.name(), "state": "proposed", "path": record.path, "to": record.to,
                "difference": diff.text, "difference_cut": diff.cut,
                "note": "The device owner reviews this change. Nothing has changed yet."
            }))
        } else {
            Ready::Apply {
                id: record.id,
                diff,
            }
        })
    }

    pub fn prepare_undo(&self, policy: &Policy, arguments: &Value, now: i64) -> Outcome<Ready> {
        let a: UndoArgs = args(arguments)?;
        let record = self.load(parse_id(&a.change)?)?;
        let grant = policy.grant(&record.grant, NEEDS, now)?;
        if grant.change_mode() == ChangeMode::Review {
            return Err(Fault::denied(
                "The device owner undoes changes in this folder.",
            ));
        }
        if !matches!(record.state, State::Applied | State::Applying) {
            return Err(Fault::invalid(format!(
                "That change is {}, so there is nothing to undo.",
                record.state.name()
            )));
        }
        Ok(Ready::Undo { id: record.id })
    }

    /// Recent changes in folders the client can still read.
    pub fn list(&self, policy: &Policy, arguments: &Value, now: i64) -> Outcome<Value> {
        let a: ListArgs = args(arguments)?;
        let limit = a.limit.unwrap_or(20);
        if !(1..=200).contains(&limit) {
            return Err(Fault::invalid("limit must be 1 to 200."));
        }
        let mut found = Vec::new();
        for id in self.ids()?.into_iter().rev() {
            if found.len() == limit {
                break;
            }
            let record = self.load(id)?;
            if policy.grant(&record.grant, NEEDS, now).is_ok() {
                found.push(record.summary());
            }
        }
        Ok(json!({"changes": found}))
    }

    // Making and undoing changes. Used for clients and for the owner.

    pub fn apply(&self, policy: &Policy, id: u64, now: i64) -> Outcome<Value> {
        let _lock = self.lock()?;
        let mut record = self.load(id)?;
        if !matches!(record.state, State::Proposed | State::Applying) {
            return Err(Fault::invalid(format!(
                "That change is already {}.",
                record.state.name()
            )));
        }
        let waiting = record.state;
        let after = match &record.after_sha256 {
            Some(sha256) => self.blob(id, "after", sha256)?,
            None => Vec::new(),
        };
        record.state = State::Applying;
        self.write_record(&record)?;
        let made = if record.kind == Kind::Write {
            self.target(policy, &record, &record.path, now)
                .and_then(|place| {
                    place
                        .executable(record.executable)
                        .put(record.before_sha256.as_deref(), Some(&after))
                })
        } else {
            self.arrange(policy, &record, now)
        };
        record.state = match (&made, waiting) {
            (Ok(()), _) => State::Applied,
            // Something was taken away and could not be given back. It is
            // kept, and undoing this change returns it.
            (Err(_), _) if record.kind == Kind::Remove && self.holds(&record) => State::Applying,
            // The owner may fix the cause and try a proposal again.
            (Err(_), State::Proposed) => State::Proposed,
            (Err(_), _) => State::Failed,
        };
        self.write_record(&record)?;
        made?;
        Ok(record.answer(record.after_sha256.as_ref()))
    }

    pub fn undo(&self, policy: &Policy, id: u64, now: i64) -> Outcome<Value> {
        let _lock = self.lock()?;
        let mut record = self.load(id)?;
        if !matches!(record.state, State::Applied | State::Applying) {
            return Err(Fault::invalid(format!(
                "That change is {}, so there is nothing to undo.",
                record.state.name()
            )));
        }
        if record.kind == Kind::Write {
            let before = match &record.before_sha256 {
                Some(sha256) => Some(self.blob(id, "before", sha256)?),
                None => None,
            };
            self.target(policy, &record, &record.path, now)?
                .put(record.after_sha256.as_deref(), before.as_deref())?;
        } else {
            self.arrange_back(policy, &record, now)?;
        }
        record.state = State::Undone;
        self.write_record(&record)?;
        Ok(record.answer(record.before_sha256.as_ref()))
    }

    /// Mark a change that was refused at the last step.
    pub fn abandon(&self, id: u64) {
        if let (Ok(_lock), Ok(mut record)) = (self.lock(), self.load(id)) {
            record.state = State::Failed;
            let _ = self.write_record(&record);
        }
    }

    pub fn discard(&self, id: u64) -> Outcome<Value> {
        let _lock = self.lock()?;
        let mut record = self.load(id)?;
        if record.state != State::Proposed {
            return Err(Fault::invalid(format!(
                "That change is {}, not waiting.",
                record.state.name()
            )));
        }
        record.state = State::Discarded;
        self.write_record(&record)?;
        Ok(record.summary())
    }

    pub fn show(&self, id: u64) -> Outcome<(Record, Diff)> {
        let record = self.load(id)?;
        let before = match &record.before_sha256 {
            Some(sha256) => self.blob(id, "before", sha256)?,
            None => Vec::new(),
        };
        let after = match &record.after_sha256 {
            Some(sha256) => self.blob(id, "after", sha256)?,
            None => Vec::new(),
        };
        // The owner decides on this, so nothing may be left out.
        let facts = Facts {
            kind: record.kind,
            folder: record.folder,
            to: record.to.as_deref(),
            executable: record.executable && record.before_sha256.is_none(),
        };
        let diff = explain(facts, &before, &after, usize::MAX, usize::MAX);
        Ok((record, diff))
    }

    pub fn records(&self) -> Outcome<Vec<Record>> {
        self.ids()?.into_iter().map(|id| self.load(id)).collect()
    }

    // Finding the file.

    fn target(&self, policy: &Policy, record: &Record, path: &str, now: i64) -> Outcome<Place> {
        let mut place = self.place(policy, policy.grant(&record.grant, NEEDS, now)?, path)?;
        place.limit = MAX_SAVED_BYTES;
        Ok(place)
    }

    fn place(&self, policy: &Policy, grant: &Grant, path: &str) -> Outcome<Place> {
        for own in &self.own {
            let folder = own
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            let real = folder
                .canonicalize()
                .ok()
                .and_then(|folder| Some(folder.join(own.file_name()?)))
                .ok_or_else(|| unavailable("Commander's own files cannot be located."))?;
            if real.starts_with(&grant.root)
                || self.folder.as_ref() == Some(own) && grant.root.starts_with(&real)
            {
                return Err(Fault::denied(
                    "That folder holds Commander's own files, so nothing in it can be changed.",
                ));
            }
        }
        let scope = Scope::open(grant, &policy.deny_names)?;
        let path = scope.clean(path)?;
        if path
            .split('/')
            .any(|name| STARTUP_NAMES.contains(&name.to_lowercase().as_str()))
        {
            return Err(Fault::denied(
                "That name can make other programs run something, so it cannot be changed.",
            ));
        }
        let (folder, name) = path.rsplit_once('/').unwrap_or((".", &path));
        if name == "." || name.chars().any(char::is_control) {
            return Err(Fault::invalid(
                "Give the path of something inside the granted folder.",
            ));
        }
        let folder = scope.open_dir(folder).map_err(|fault| match fault.code {
            "not_found" => Fault::new("not_found", "The folder that path is in does not exist."),
            _ => fault,
        })?;
        Ok(Place {
            name: name.to_owned(),
            folder,
            path,
            limit: MAX_BYTES,
            executable: false,
            mode: None,
        })
    }

    // Keeping records.

    fn folder(&self) -> Outcome<&Path> {
        private_folder(self.folder.as_deref())
    }

    fn lock(&self) -> Outcome<Lock> {
        let failed = |_| unavailable("the undo copies cannot be locked.");
        let file = private_file(&self.folder()?.join("lock"), false).map_err(failed)?;
        flock(&file, FlockOperation::LockExclusive)
            .map_err(|_| unavailable("the undo copies cannot be locked."))?;
        Ok(Lock { _file: file })
    }

    fn ids(&self) -> Outcome<Vec<u64>> {
        let entries = fs::read_dir(self.folder()?)
            .map_err(|_| unavailable("the undo copies cannot be read."))?;
        let mut ids: Vec<u64> = entries
            .filter_map(|entry| {
                entry
                    .ok()?
                    .file_name()
                    .to_str()?
                    .strip_prefix('e')?
                    .parse()
                    .ok()
            })
            .collect();
        ids.sort_unstable();
        Ok(ids)
    }

    fn next_id(&self) -> Outcome<u64> {
        let ids = self.ids()?;
        if ids.len() as u64 >= MAX_CHANGES {
            return Err(unavailable(
                "there are too many undo copies. Move old ones away.",
            ));
        }
        Ok(ids.last().map_or(1, |last| last.saturating_add(1)))
    }

    fn save(&self, record: &Record, before: Option<&[u8]>, after: Option<&[u8]>) -> Outcome<()> {
        let failed = |_| unavailable("the undo copy cannot be saved.");
        let folder = self.folder()?.join(record.name());
        DirBuilder::new()
            .mode(0o700)
            .create(&folder)
            .map_err(failed)?;
        for (name, data) in [("before", before), ("after", after)] {
            if let Some(data) = data {
                let mut file = private_file(&folder.join(name), true).map_err(failed)?;
                file.write_all(data)
                    .and_then(|()| file.sync_all())
                    .map_err(failed)?;
            }
        }
        self.write_record(record)
    }

    fn write_record(&self, record: &Record) -> Outcome<()> {
        let failed = |_| unavailable("the change record cannot be saved.");
        let folder = self.folder()?.join(record.name());
        let text = serde_json::to_vec(record)
            .map_err(|_| unavailable("the change record cannot be saved."))?;
        let fresh = folder.join("change.new");
        let _ = fs::remove_file(&fresh);
        let mut file = private_file(&fresh, true).map_err(failed)?;
        file.write_all(&text)
            .and_then(|()| file.sync_all())
            .map_err(failed)?;
        fs::rename(&fresh, folder.join("change.json")).map_err(failed)?;
        File::open(&folder)
            .and_then(|folder| folder.sync_all())
            .map_err(failed)
    }

    fn load(&self, id: u64) -> Outcome<Record> {
        let missing = || Fault::new("not_found", "There is no such change.");
        let path = self.folder()?.join(format!("e{id}")).join("change.json");
        let record: Record = serde_json::from_slice(&fs::read(path).map_err(|_| missing())?)
            .map_err(|_| missing())?;
        if record.id != id {
            return Err(missing());
        }
        Ok(record)
    }

    fn blob(&self, id: u64, name: &str, sha256: &str) -> Outcome<Vec<u8>> {
        let data = fs::read(self.folder()?.join(format!("e{id}")).join(name)).unwrap_or_default();
        if digest(&data) != sha256 {
            return Err(unavailable("the saved copy for this change is damaged."));
        }
        Ok(data)
    }
}

/// The folder for undo copies and work areas, made private if it is new.
pub fn private_folder(folder: Option<&Path>) -> Outcome<&Path> {
    let folder =
        folder.ok_or_else(|| unavailable("no folder was set for undo copies and work areas."))?;
    let made = DirBuilder::new().mode(0o700).create(folder);
    if made.is_err_and(|error| error.kind() != std::io::ErrorKind::AlreadyExists) {
        return Err(unavailable("the folder for undo copies cannot be created."));
    }
    let info = fs::symlink_metadata(folder)
        .map_err(|_| unavailable("the folder for undo copies is missing."))?;
    if !info.is_dir()
        || info.uid() != rustix::process::geteuid().as_raw()
        || info.mode() & 0o077 != 0
    {
        return Err(unavailable(
            "the folder for undo copies must be private to this account.",
        ));
    }
    Ok(folder)
}

pub fn parse_id(name: &str) -> Outcome<u64> {
    name.strip_prefix('e')
        .and_then(|number| number.parse().ok())
        .ok_or_else(|| Fault::new("not_found", "There is no such change."))
}

/// A number nobody can guess, so two requests are never the same.
pub fn fresh_nonce() -> Outcome<String> {
    let mut nonce = [0_u8; 16];
    let filled = rustix::rand::getrandom(&mut nonce, rustix::rand::GetRandomFlags::empty());
    if filled != Ok(nonce.len()) {
        return Err(unavailable("the system gave no random number."));
    }
    Ok(hex(&nonce))
}

fn too_large() -> Fault {
    Fault::new("too_large", "That file is too large to change.")
}

pub fn private_file(path: &Path, new: bool) -> std::io::Result<File> {
    let mut options = File::options();
    options
        .write(true)
        .mode(0o600)
        .custom_flags(OFlags::NOFOLLOW.bits() as i32);
    if new {
        options.create_new(true)
    } else {
        options.create(true).truncate(false)
    };
    options.open(path)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Moment {
    BeforeSwap,
    BeforeSwapBack,
}

/// One file name inside an open folder of the grant.
#[derive(Debug)]
struct Place {
    folder: OwnedFd,
    name: String,
    path: String,
    limit: usize,
    executable: bool,
    /// Permissions for a file that is put back.
    mode: Option<u32>,
}

impl Place {
    fn executable(mut self, executable: bool) -> Self {
        self.executable = executable;
        self
    }

    /// The file as it is now, if that is the version the client named.
    fn current_if(&self, sha256: Option<&str>) -> Outcome<Option<Vec<u8>>> {
        let before = self.current()?;
        match (&before, sha256) {
            (None, None) => {}
            (Some(_), None) => {
                return Err(Fault::new(
                    "already_exists",
                    "That file exists. Read it and send its sha256 to replace it.",
                ));
            }
            (Some(data), Some(sha256)) if digest(data) == sha256 => {}
            _ => return Err(conflict()),
        }
        Ok(before)
    }

    /// The file as it is now, or nothing if the name is free.
    fn current(&self) -> Outcome<Option<Vec<u8>>> {
        Ok(self.read(&self.name)?.map(|(data, _)| data))
    }

    fn read(&self, name: &str) -> Outcome<Option<(Vec<u8>, Stat)>> {
        let flags =
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC;
        let fd = match openat(&self.folder, name, flags, Mode::empty()) {
            Ok(fd) => fd,
            Err(Errno::NOENT) => return Ok(None),
            // Opening a socket gives this error.
            Err(Errno::NXIO) => return Err(Fault::denied("Only ordinary files can be changed.")),
            Err(error) => return Err(Fault::from_errno(error)),
        };
        let stat = fstat(&fd).map_err(Fault::from_errno)?;
        if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile {
            return Err(Fault::denied("Only ordinary files can be changed."));
        }
        if stat.st_uid != rustix::process::geteuid().as_raw() {
            return Err(Fault::denied("That file belongs to another account."));
        }
        if stat.st_nlink != 1 {
            return Err(Fault::denied(
                "That file has more than one name, so changing it could reach elsewhere.",
            ));
        }
        if has_attributes(&fd)? {
            return Err(Fault::denied(
                "That file has special permissions or attributes that a change would lose.",
            ));
        }
        let mut data = Vec::new();
        File::from(fd)
            .take(self.limit as u64 + 1)
            .read_to_end(&mut data)
            .map_err(|_| Fault::new("io_error", "The file could not be read."))?;
        if data.len() > self.limit {
            return Err(too_large());
        }
        Ok(Some((data, stat)))
    }

    /// Replace the version named by `expected` with `data`. No `expected`
    /// means the file must not exist yet. No `data` removes it.
    fn put(&self, expected: Option<&str>, data: Option<&[u8]>) -> Outcome<()> {
        self.put_watched(expected, data, &mut |_| {})
    }

    /// `at` is called where another program could step in, so that the tests
    /// can do exactly that.
    fn put_watched(
        &self,
        expected: Option<&str>,
        data: Option<&[u8]>,
        at: &mut dyn FnMut(Moment),
    ) -> Outcome<()> {
        let found = self.read(&self.name)?;
        if found.as_ref().map(|(data, _)| digest(data)).as_deref() != expected {
            return Err(conflict());
        }
        let spare = format!(".gc-commander-{}-{}.tmp", std::process::id(), clock::now());
        let done = match data {
            Some(data) => self
                .write_spare(&spare, data, found.map(|(_, stat)| stat))
                .and_then(|()| self.swap_in(&spare, expected, data, at)),
            None => self.take_out(&spare, expected, at),
        };
        // Whatever is under the spare name now is not wanted by anyone.
        let _ = unlinkat(&self.folder, &spare, AtFlags::empty());
        let _ = fsync(&self.folder);
        done
    }

    fn write_spare(&self, spare: &str, data: &[u8], like: Option<Stat>) -> Outcome<()> {
        let flags =
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        // The system's usual mask applies to a new file.
        let keep = like.map(|like| like.st_mode).or(self.mode);
        let mode = Mode::from_raw_mode(match (keep, self.executable) {
            (Some(_), _) => 0o600,
            (None, true) => 0o777,
            (None, false) => 0o666,
        });
        let mut file =
            File::from(openat(&self.folder, spare, flags, mode).map_err(Fault::from_errno)?);
        let failed = |_| Fault::new("io_error", "The new version could not be written.");
        file.write_all(data).map_err(failed)?;
        if let Some(keep) = keep {
            // Never carry over set-user or set-group bits.
            fchmod(&file, Mode::from_raw_mode(keep & 0o777)).map_err(Fault::from_errno)?;
        }
        file.sync_all().map_err(failed)
    }

    fn swap_in(
        &self,
        spare: &str,
        expected: Option<&str>,
        data: &[u8],
        at: &mut dyn FnMut(Moment),
    ) -> Outcome<()> {
        at(Moment::BeforeSwap);
        let Some(expected) = expected else {
            return match self.rename(spare, &self.name, RenameFlags::NOREPLACE) {
                Err(Errno::EXIST) => Err(conflict()),
                other => other.map_err(rename_fault),
            };
        };
        let swap = || self.rename(spare, &self.name, RenameFlags::EXCHANGE);
        swap().map_err(|error| {
            if error == Errno::NOENT {
                conflict()
            } else {
                rename_fault(error)
            }
        })?;
        if self.is_version(spare, expected) {
            return Ok(());
        }
        // Another program got in between. Give it its version back. If it
        // wrote yet again meanwhile, that newest version must stay in place.
        at(Moment::BeforeSwapBack);
        swap().map_err(rename_fault)?;
        if !self.is_version(spare, &digest(data)) {
            swap().map_err(rename_fault)?;
        }
        Err(conflict())
    }

    fn take_out(
        &self,
        spare: &str,
        expected: Option<&str>,
        at: &mut dyn FnMut(Moment),
    ) -> Outcome<()> {
        at(Moment::BeforeSwap);
        self.rename(&self.name, spare, RenameFlags::NOREPLACE)
            .map_err(rename_fault)?;
        if expected.is_some_and(|expected| self.is_version(spare, expected)) {
            return Ok(());
        }
        self.rename(spare, &self.name, RenameFlags::NOREPLACE)
            .map_err(rename_fault)?;
        Err(conflict())
    }

    fn rename(&self, from: &str, to: &str, flags: RenameFlags) -> Result<(), Errno> {
        renameat_with(&self.folder, from, &self.folder, to, flags)
    }

    fn is_version(&self, name: &str, sha256: &str) -> bool {
        matches!(self.read(name), Ok(Some((data, _))) if digest(&data) == sha256)
    }
}

fn rename_fault(error: Errno) -> Fault {
    match error {
        Errno::INVAL | Errno::NOSYS | Errno::OPNOTSUPP => Fault::unavailable(
            "This kind of storage cannot swap files safely, so nothing was changed.",
        ),
        other => Fault::from_errno(other),
    }
}

/// Access lists and other extras that a new file would not have.
fn has_attributes(fd: impl AsFd) -> Outcome<bool> {
    let mut names = [0_u8; 4_096];
    match flistxattr(fd, &mut names) {
        Ok(length) => Ok(names
            .get(..length)
            .unwrap_or_default()
            .split(|byte| *byte == 0)
            // SELinux labels every file, and labels the new one by itself.
            .any(|name| !name.is_empty() && name != b"security.selinux")),
        Err(Errno::OPNOTSUPP) => Ok(false),
        Err(Errno::RANGE) => Ok(true),
        Err(error) => Err(Fault::from_errno(error)),
    }
}

#[derive(Debug, Clone, Copy)]
struct Facts<'a> {
    kind: Kind,
    folder: bool,
    to: Option<&'a str>,
    executable: bool,
}

/// What a change does, in words and with the contents it concerns.
fn explain(
    record: Facts<'_>,
    before: &[u8],
    after: &[u8],
    max_lines: usize,
    max_bytes: usize,
) -> Diff {
    let say = |text: String| Diff { text, cut: false };
    let what = if record.folder { "folder" } else { "file" };
    match record.kind {
        Kind::Write => describe(before, after, record.executable, max_lines, max_bytes),
        Kind::CreateFolder => say("Creates this folder.\n".into()),
        Kind::Move => say(format!(
            "Moves this {what} to {}.\n",
            record.to.unwrap_or("-")
        )),
        Kind::Remove if record.folder => {
            let text = String::from_utf8_lossy(before);
            let (list, cut) = arrange::listing(&text, max_lines, max_bytes);
            let count = text.lines().count();
            Diff {
                text: format!("Removes this folder and the {count} things in it.\n{list}"),
                cut,
            }
        }
        Kind::Remove => {
            let mut diff = describe(before, after, false, max_lines, max_bytes);
            diff.text.insert_str(0, "Removes this file.\n");
            diff
        }
    }
}

/// The difference between two texts, or the plain facts about other files.
fn describe(
    before: &[u8],
    after: &[u8],
    executable: bool,
    max_lines: usize,
    max_bytes: usize,
) -> Diff {
    let text = |data| {
        std::str::from_utf8(data)
            .ok()
            .filter(|text| !text.contains('\0'))
    };
    let mut diff = match (text(before), text(after)) {
        (Some(before), Some(after)) => compare(before, after, max_lines, max_bytes),
        _ => {
            let facts = |data: &[u8]| format!("{} bytes, SHA-256 {}", data.len(), digest(data));
            Diff {
                text: format!("Not a text file.\n-{}\n+{}\n", facts(before), facts(after)),
                cut: false,
            }
        }
    };
    if executable {
        diff.text
            .insert_str(0, "The new file can be run as a program.\n");
    }
    diff
}

/// The lines that differ, with three lines around them.
fn compare(before: &str, after: &str, max_lines: usize, max_bytes: usize) -> Diff {
    let old: Vec<&str> = before.split_inclusive('\n').collect();
    let new: Vec<&str> = after.split_inclusive('\n').collect();
    let start = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let shared = old.len().min(new.len()) - start;
    let end = old
        .iter()
        .rev()
        .zip(new.iter().rev())
        .take(shared)
        .take_while(|(a, b)| a == b)
        .count();
    let from = start.saturating_sub(3);
    let removed = old.get(start..old.len() - end).unwrap_or_default();
    let added = new.get(start..new.len() - end).unwrap_or_default();
    let lead = old.get(from..start).unwrap_or_default();
    let tail = old.get(old.len() - end..).unwrap_or_default();
    let lines = lead
        .iter()
        .map(|line| (' ', line))
        .chain(removed.iter().map(|line| ('-', line)))
        .chain(added.iter().map(|line| ('+', line)))
        .chain(tail.iter().take(3).map(|line| (' ', line)));
    let mut diff = Diff {
        text: format!("@@ line {} @@\n", from + 1),
        cut: false,
    };
    for (count, (mark, line)) in lines.enumerate() {
        if count >= max_lines || diff.text.len().saturating_add(line.len()) > max_bytes {
            diff.cut = true;
            break;
        }
        diff.text.push(mark);
        diff.text.push_str(line);
        if !line.ends_with('\n') {
            diff.text.push_str("\n(no line end)\n");
        }
    }
    diff
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    //! Another program steps in at the worst possible moment.

    use super::*;

    fn with_file(name: &str, test: impl Fn(&Place, &Path)) {
        let folder = std::env::temp_dir().join(format!("gcm-{}-{name}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("file"), "old").unwrap();
        let place = Place {
            folder: File::open(&folder).unwrap().into(),
            name: "file".into(),
            path: "file".into(),
            limit: MAX_BYTES,
            executable: false,
            mode: None,
        };
        test(&place, &folder);
        let left: Vec<_> = fs::read_dir(&folder)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert!(
            left.iter().all(|name| name == "file"),
            "left behind: {left:?}"
        );
        fs::remove_dir_all(folder).unwrap();
    }

    fn replace(folder: &Path, text: &str) {
        fs::write(folder.join("theirs"), text).unwrap();
        fs::rename(folder.join("theirs"), folder.join("file")).unwrap();
    }

    fn read(folder: &Path) -> String {
        fs::read_to_string(folder.join("file")).unwrap()
    }

    #[test]
    fn a_change_just_before_the_swap_is_kept() {
        with_file("swap", |place, folder| {
            for step_in in [
                |f: &Path| replace(f, "theirs"),
                |f: &Path| fs::write(f.join("file"), "theirs").unwrap(),
            ] {
                fs::write(folder.join("file"), "old").unwrap();
                let done = place.put_watched(Some(&digest(b"old")), Some(b"ours"), &mut |moment| {
                    if moment == Moment::BeforeSwap {
                        step_in(folder);
                    }
                });
                assert_eq!(done.unwrap_err().code, "changed_meanwhile");
                assert_eq!(read(folder), "theirs");
            }
        });
    }

    #[test]
    fn a_second_change_during_the_way_back_is_kept() {
        with_file("back", |place, folder| {
            let done =
                place.put_watched(
                    Some(&digest(b"old")),
                    Some(b"ours"),
                    &mut |moment| match moment {
                        Moment::BeforeSwap => replace(folder, "theirs"),
                        Moment::BeforeSwapBack => replace(folder, "theirs again"),
                    },
                );
            assert_eq!(done.unwrap_err().code, "changed_meanwhile");
            assert_eq!(read(folder), "theirs again");
        });
    }

    #[test]
    fn a_new_file_never_replaces_one_that_just_appeared() {
        with_file("create", |place, folder| {
            fs::remove_file(folder.join("file")).unwrap();
            let done = place.put_watched(None, Some(b"ours"), &mut |_| replace(folder, "theirs"));
            assert_eq!(done.unwrap_err().code, "changed_meanwhile");
            assert_eq!(read(folder), "theirs");
        });
    }

    #[test]
    fn removing_a_file_spares_one_that_just_changed() {
        with_file("remove", |place, folder| {
            let done = place.put_watched(Some(&digest(b"old")), None, &mut |_| {
                replace(folder, "theirs")
            });
            assert_eq!(done.unwrap_err().code, "changed_meanwhile");
            assert_eq!(read(folder), "theirs");
        });
    }

    #[test]
    fn a_file_that_just_vanished_is_not_brought_back() {
        with_file("vanish", |place, folder| {
            let gone = |_| fs::remove_file(folder.join("file")).unwrap();
            let done = place.put_watched(Some(&digest(b"old")), Some(b"ours"), &mut { gone });
            assert_eq!(done.unwrap_err().code, "changed_meanwhile");
            assert!(!folder.join("file").exists());
        });
    }
}
