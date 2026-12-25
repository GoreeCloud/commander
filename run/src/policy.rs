//! The owner's policy: which commands may be asked for, in which folders, and
//! until when. It is read again for every call, and while a command runs.

use std::collections::BTreeMap;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};

use gc_commander::clock;
use gc_commander::fault::{Fault, Outcome};
use gc_commander::policy::{check_approvers, good_id, policy_text, Approver, MAX_GRANT_SECONDS};
use serde::Deserialize;

const MAX_GRANTS: usize = 64;
const MAX_COMMANDS: usize = 64;
pub const MAX_SECONDS: u64 = 3_600;

/// A command the owner described in advance. The phone shows these words, so
/// they never come from the client.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Known {
    /// The full path, such as `/usr/bin/git`.
    pub program: String,
    /// The words it has to start with, such as `push` and `origin`.
    #[serde(default)]
    pub words: Vec<String>,
    /// Whether more words may follow. Anything unusual in them needs care.
    #[serde(default)]
    pub more: bool,
    /// Such as "Send commits to GitHub".
    pub title: String,
    /// Completes "It can", such as "use the internet and your GitHub sign-in".
    pub can: String,
    /// What the owner could do about it later.
    pub undo: Option<String>,
    /// What stops working for a moment, or changes for other people.
    pub affects: Option<String>,
    /// Ask a second question, and never approve it from the popup.
    #[serde(default)]
    pub care: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grant {
    pub id: String,
    /// Commands start here or in a folder below it. It does not contain them.
    pub folder: PathBuf,
    /// The name the phone shows, such as "GoreeCloud / commander".
    pub place: String,
    #[serde(default)]
    pub commands: Vec<Known>,
    /// Whether any other program may be asked for. That always needs care.
    #[serde(default)]
    pub anything: bool,
    #[serde(default)]
    pub environment: BTreeMap<String, String>,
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
    pub grants: Vec<Grant>,
}

/// What the phone shows about a command, from the owner's own list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Meaning {
    pub program: String,
    pub title: String,
    pub can: String,
    pub undo: String,
    pub affects: Option<String>,
    pub care: bool,
}

/// Characters that nobody can see, or that change the order of others.
fn invisible(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}'
            | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}'
            | '\u{3164}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fffb}'
            | '\u{e0000}'..='\u{e0fff}')
}

/// One line that shows on the phone exactly as it is.
pub fn plain_line(text: &str, most: usize) -> bool {
    let count = text.chars().count();
    (1..=most).contains(&count) && text.trim() == text && !text.chars().any(invisible)
}

/// A word of a command. Only line breaks and tabs may be hard to see, because
/// the phone marks them.
pub fn readable_word(word: &str) -> bool {
    !word
        .chars()
        .any(|c| invisible(c) && !matches!(c, '\n' | '\t'))
}

/// A further word that can only be a name, a number or a branch.
fn usual(word: &str) -> bool {
    !word.is_empty()
        && !word.starts_with('-')
        && !word.contains("..")
        && word
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'/' | b'@'))
}

fn absolute(path: &str) -> bool {
    let mut parts = Path::new(path).components();
    parts.next() == Some(Component::RootDir)
        && parts.clone().next().is_some()
        && parts.all(|part| matches!(part, Component::Normal(_)))
        && !path.contains("//")
        && !path.ends_with('/')
}

impl Known {
    fn fits(&self, words: &[String]) -> bool {
        words.starts_with(&self.words) && (self.more || words.len() == self.words.len())
    }

    fn validate(&self, id: &str) -> Result<(), String> {
        let bad = |what: &str| Err(format!("grant {id} has a command with an unusable {what}."));
        if !absolute(&self.program) {
            return bad("program; give its full path");
        }
        if !self.words.iter().all(|word| readable_word(word)) {
            return bad("word");
        }
        if !plain_line(&self.title, 48) {
            return bad("title");
        }
        let lines = [Some(&self.can), self.undo.as_ref(), self.affects.as_ref()];
        if !lines
            .into_iter()
            .flatten()
            .all(|line| plain_line(line, 120))
        {
            return bad("description");
        }
        Ok(())
    }
}

impl Grant {
    pub fn expired(&self, now: i64) -> bool {
        clock::parse_utc(&self.expires_at).is_none_or(|end| end <= now)
    }

    /// What the owner's list says about this command. The most exact entry counts.
    pub fn meaning(&self, program: &str, words: &[String]) -> Outcome<Meaning> {
        let found = self
            .commands
            .iter()
            .filter(|known| {
                known.program == program || known.program.rsplit('/').next() == Some(program)
            })
            .filter(|known| known.fits(words))
            .max_by_key(|known| known.words.len());
        if let Some(known) = found {
            let rest = words.get(known.words.len()..).unwrap_or_default();
            return Ok(Meaning {
                program: known.program.clone(),
                title: known.title.clone(),
                can: known.can.clone(),
                undo: known
                    .undo
                    .clone()
                    .unwrap_or_else(|| "Commander can’t undo this".into()),
                affects: known.affects.clone(),
                care: known.care || !rest.iter().all(|word| usual(word)),
            });
        }
        if !self.anything {
            return Err(Fault::denied(
                "The owner did not allow that command there. command_access shows what is allowed.",
            ));
        }
        if !absolute(program) {
            return Err(Fault::invalid(
                "Give the full path of a program that is not on the list.",
            ));
        }
        Ok(Meaning {
            program: program.to_owned(),
            title: "Run a program".into(),
            can: "do anything your account can do on this device".into(),
            undo: "Commander can’t undo this".into(),
            affects: None,
            care: true,
        })
    }

    /// The real folder for a command, which must be inside the granted one.
    pub fn start(&self, below: Option<&str>) -> Outcome<PathBuf> {
        let outside = || Fault::denied("That folder is outside what the owner allowed.");
        let gone = |_| Fault::new("not_found", "There is no such folder.");
        let root = self.folder.canonicalize().map_err(gone)?;
        let below = Path::new(below.unwrap_or("."));
        if !below
            .components()
            .all(|part| matches!(part, Component::Normal(_) | Component::CurDir))
        {
            return Err(outside());
        }
        let folder = root.join(below).canonicalize().map_err(gone)?;
        if !folder.starts_with(&root) {
            return Err(outside());
        }
        if !folder.is_dir() {
            return Err(Fault::invalid("That is not a folder."));
        }
        Ok(folder)
    }

    fn validate(&self, now: i64) -> Result<(), String> {
        if !good_id(&self.id) {
            return Err("grant ids use 1 to 32 lowercase letters, digits or hyphens.".into());
        }
        let id = &self.id;
        if !self.folder.to_str().is_some_and(absolute) {
            return Err(format!("grant {id} needs a full path to a folder below /."));
        }
        if !plain_line(&self.place, 64) {
            return Err(format!(
                "grant {id} needs a place to show, of 1 to 64 characters."
            ));
        }
        if self.commands.len() > MAX_COMMANDS {
            return Err(format!("grant {id} has too many commands."));
        }
        for known in &self.commands {
            known.validate(id)?;
        }
        for (name, value) in &self.environment {
            let good = (1..=64).contains(&name.len())
                && name
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
                && !name.starts_with(|c: char| c.is_ascii_digit())
                && !["PATH", "HOME"].contains(&name.as_str())
                && !name.starts_with("LD_");
            if !good || value.len() > 1_024 || value.contains('\0') {
                return Err(format!("grant {id} has a setting that is not allowed."));
            }
        }
        let end = clock::parse_utc(&self.expires_at)
            .ok_or_else(|| format!("grant {id} needs an end like 2026-12-31T00:00:00Z."))?;
        if end.saturating_sub(now) > MAX_GRANT_SECONDS {
            return Err(format!("grant {id} may last 90 days at most."));
        }
        Ok(())
    }
}

/// A program that no other account on this computer could have changed.
pub fn check_program(path: &str) -> Outcome<()> {
    let refuse = |why: &str| Fault::denied(format!("That program cannot be used: {why}"));
    let real = Path::new(path)
        .canonicalize()
        .map_err(|_| refuse("it does not exist."))?;
    let owners = [0, rustix::process::geteuid().as_raw()];
    for (depth, part) in real.ancestors().enumerate() {
        let info = std::fs::metadata(part).map_err(|_| refuse("it cannot be checked."))?;
        if depth == 0 && (!info.is_file() || info.mode() & 0o111 == 0) {
            return Err(refuse("it is not a program."));
        }
        // A shared folder such as /tmp protects its entries with the sticky bit,
        // but anyone could have put this one there.
        if !owners.contains(&info.uid()) || info.mode() & 0o002 != 0 {
            return Err(refuse("another account could change it."));
        }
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
        if !plain_line(&self.device_label, 64) {
            return Err("the policy needs a device label of 1 to 64 characters.".into());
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
                .any(|other| other.id == grant.id)
            {
                return Err(format!("grant {} is listed twice.", grant.id));
            }
        }
        Ok(())
    }

    /// Whether anything may run at all.
    pub fn ensure_open(&self) -> Outcome<()> {
        if self.disabled {
            return Err(Fault::denied("The owner has stopped all commands."));
        }
        if self.approvers.is_empty() {
            return Err(Fault::denied(
                "The owner has not set up a phone for approvals.",
            ));
        }
        Ok(())
    }

    pub fn grant(&self, id: &str, now: i64) -> Outcome<&Grant> {
        self.ensure_open()?;
        let grant = self
            .grants
            .iter()
            .find(|grant| grant.id == id)
            .ok_or_else(|| Fault::denied("The owner did not allow commands there."))?;
        if grant.expired(now) {
            return Err(Fault::denied(
                "The owner's permission for commands there has ended.",
            ));
        }
        Ok(grant)
    }
}
