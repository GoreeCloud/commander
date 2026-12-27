//! What a pull request is right now, and what stops it from being merged.

use std::collections::{BTreeMap, BTreeSet};

use gc_commander::clock;
use gc_commander::fault::{Fault, Outcome};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::github::GitHub;
use crate::policy::Grant;

/// Lines beyond this are left out, and the phone then says that it cannot show them.
const MAX_LINES_BYTES: usize = 700_000;

/// From best to worst. If two tests share a name, the worse one counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TestState {
    Passed,
    Skipped,
    Missing,
    Running,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Test {
    pub name: String,
    /// GitHub itself refuses to merge without this one.
    pub required: bool,
    pub state: TestState,
    pub seconds: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Changed {
    pub path: String,
    pub was: Option<String>,
    pub kind: String,
    pub added: u64,
    pub removed: u64,
    /// It decides how the project is tested.
    pub guard: bool,
    /// The changed lines, or nothing if they cannot be shown.
    pub lines: Option<String>,
}

impl Changed {
    fn unseen(&self) -> bool {
        self.lines.is_none() && !(self.kind == "renamed" && self.added + self.removed == 0)
    }
}

#[derive(Debug, Clone)]
pub struct Look {
    pub title: String,
    pub head: String,
    /// The newest version of the branch it goes into.
    pub main: String,
    pub public: bool,
    /// Where the finished website can be seen before it is public, if Cloudflare built it.
    pub preview: Option<String>,
    pub tests: Vec<Test>,
    pub files: Vec<Changed>,
    /// Why it cannot be merged. Empty when it can.
    pub problems: Vec<String>,
}

impl Look {
    pub fn guard(&self) -> bool {
        self.files.iter().any(|file| file.guard)
    }

    pub fn unseen(&self) -> bool {
        self.files.iter().any(Changed::unseen)
    }

    pub fn tests_text(&self) -> String {
        json!({"tests": self.tests}).to_string()
    }

    pub fn files_text(&self) -> String {
        json!({"files": self.files}).to_string()
    }
}

fn text<'a>(value: &'a Value, at: &str) -> Option<&'a str> {
    value.pointer(at).and_then(Value::as_str)
}

fn odd() -> Fault {
    Fault::unavailable("GitHub gave an answer that makes no sense.")
}

pub fn commit(value: &Value, at: &str) -> Outcome<String> {
    text(value, at)
        .filter(|id| good_commit(id))
        .map(str::to_owned)
        .ok_or_else(odd)
}

pub fn good_commit(id: &str) -> bool {
    id.len() == 40 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The tests that GitHub itself requires, from both places where they can be set.
fn required(github: &GitHub, grant: &Grant, branch: &Value) -> Outcome<BTreeSet<String>> {
    let mut names = BTreeSet::new();
    let checks = branch.pointer("/protection/required_status_checks");
    let off = checks.and_then(|checks| text(checks, "/enforcement_level")) == Some("off");
    if let Some(Value::Array(contexts)) = checks.and_then(|c| c.get("contexts")).filter(|_| !off) {
        names.extend(contexts.iter().filter_map(Value::as_str).map(str::to_owned));
    }
    let rules = github.list(
        &format!(
            "/repos/{}/rules/branches/{}",
            grant.repository, grant.branch
        ),
        None,
    )?;
    for rule in rules {
        if text(&rule, "/type") == Some("required_status_checks") {
            if let Some(Value::Array(checks)) = rule.pointer("/parameters/required_status_checks") {
                names.extend(
                    checks
                        .iter()
                        .filter_map(|c| text(c, "/context"))
                        .map(str::to_owned),
                );
            }
        }
    }
    Ok(names)
}

/// The name of the test by which Cloudflare says that it built a version of the website.
const BUILT: &str = "Cloudflare Pages";
const BUILDER: &str = "cloudflare-workers-and-pages";

/// The address of this very version, as Cloudflare gave it.
fn preview(run: &Value, ends: &str) -> Option<String> {
    if text(run, "/name") != Some(BUILT) || text(run, "/app/slug") != Some(BUILDER) {
        return None;
    }
    text(run, "/output/summary")?
        .split("https://")
        .skip(1)
        .find_map(|rest| {
            let (version, rest) = rest.split_at_checked(8)?;
            let own = version
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
            let after = rest.strip_prefix('.')?.strip_prefix(ends)?;
            (own && !after.starts_with(|c: char| c.is_ascii_alphanumeric() || "-.@:".contains(c)))
                .then(|| format!("https://{version}.{ends}"))
        })
}

fn tests(
    github: &GitHub,
    grant: &Grant,
    head: &str,
    required: &BTreeSet<String>,
) -> Outcome<(Vec<Test>, Option<String>)> {
    let mut shown = None;
    let mut found: BTreeMap<String, (TestState, Option<i64>)> = BTreeMap::new();
    let mut add = |name: &str, state: TestState, seconds: Option<i64>| {
        let entry = found.entry(name.to_owned()).or_insert((state, seconds));
        if state > entry.0 {
            *entry = (state, seconds);
        }
    };
    let at = format!("/repos/{}/commits/{head}", grant.repository);
    for run in github.list(&format!("{at}/check-runs"), Some("check_runs"))? {
        let name = text(&run, "/name").ok_or_else(odd)?;
        if let Some(site) = &grant.publishes {
            shown = shown.or_else(|| preview(&run, &site.preview));
        }
        let state = match (text(&run, "/status"), text(&run, "/conclusion")) {
            (Some("completed"), Some("success")) => TestState::Passed,
            (Some("completed"), Some("skipped" | "neutral")) => TestState::Skipped,
            (Some("completed"), _) => TestState::Failed,
            _ => TestState::Running,
        };
        let time = |at| text(&run, at).and_then(clock::parse_utc);
        let seconds = match (time("/started_at"), time("/completed_at")) {
            (Some(start), Some(end)) if end >= start => Some(end - start),
            _ => None,
        };
        add(name, state, seconds);
    }
    for status in github.list(&format!("{at}/status"), Some("statuses"))? {
        let name = text(&status, "/context").ok_or_else(odd)?;
        let state = match text(&status, "/state") {
            Some("success") => TestState::Passed,
            Some("pending") => TestState::Running,
            _ => TestState::Failed,
        };
        add(name, state, None);
    }
    for name in required {
        found
            .entry(name.clone())
            .or_insert((TestState::Missing, None));
    }
    let mut all: Vec<Test> = found
        .into_iter()
        .map(|(name, (state, seconds))| Test {
            required: required.contains(&name),
            name,
            state,
            seconds,
        })
        .collect();
    all.sort_by_key(|test| !test.required);
    Ok((all, shown))
}

fn files(github: &GitHub, grant: &Grant, pull: u64) -> Outcome<Vec<Changed>> {
    let mut room = MAX_LINES_BYTES;
    let path = format!("/repos/{}/pulls/{pull}/files", grant.repository);
    github
        .list(&path, None)?
        .iter()
        .map(|file| {
            let path = text(file, "/filename").ok_or_else(odd)?.to_owned();
            let was = text(file, "/previous_filename").map(str::to_owned);
            let number = |at| file.pointer(at).and_then(Value::as_u64).ok_or_else(odd);
            let lines = text(file, "/patch")
                .filter(|lines| lines.len() <= room)
                .map(str::to_owned);
            room -= lines.as_ref().map_or(0, String::len);
            Ok(Changed {
                guard: grant.guards(&path) || was.as_deref().is_some_and(|was| grant.guards(was)),
                kind: text(file, "/status").ok_or_else(odd)?.to_owned(),
                added: number("/additions")?,
                removed: number("/deletions")?,
                path,
                was,
                lines,
            })
        })
        .collect()
}

pub fn look(github: &GitHub, grant: &Grant, pull: u64) -> Outcome<Look> {
    let repository = &grant.repository;
    let here = format!("/repos/{repository}/pulls/{pull}");
    let first = github.get(&here)?;
    let head = commit(&first, "/head/sha")?;
    let branch = github.get(&format!("/repos/{repository}/branches/{}", grant.branch))?;
    let main = commit(&branch, "/commit/sha")?;
    let mut required = required(github, grant, &branch)?;
    let unprotected = required.is_empty();
    if grant.publishes.is_some() {
        // Without this, a merge would not reach the website, and the phone must not say that it does.
        required.insert(BUILT.to_owned());
    }
    let (tests, preview) = tests(github, grant, &head, &required)?;
    let files = files(github, grant, pull)?;
    let apart = github.get(&format!(
        "/repos/{repository}/compare/{main}...{head}?per_page=1"
    ))?;
    let behind = apart
        .pointer("/behind_by")
        .and_then(Value::as_u64)
        .ok_or_else(odd)?;
    // The list of files names no version, so make sure that nothing moved while it was read.
    let last = github.get(&here)?;
    if commit(&last, "/head/sha")? != head {
        return Err(Fault::new(
            "conflict",
            "The pull request is changing right now. Look again.",
        ));
    }
    let mut problems = Vec::new();
    let is = |at| last.pointer(at).and_then(Value::as_bool);
    if is("/merged") == Some(true) {
        problems.push("It is already merged.".to_owned());
    } else if text(&last, "/state") != Some("open") {
        problems.push("It is closed.".into());
    }
    if is("/draft") != Some(false) {
        problems.push("It is still a draft.".into());
    }
    if text(&last, "/base/ref") != Some(grant.branch.as_str()) {
        problems.push("It goes into another branch.".into());
    }
    if is("/mergeable") == Some(false) {
        problems.push("It conflicts with the main version.".into());
    }
    if behind > 0 {
        problems.push(
            "It lacks the newest main version. Update it and let the tests run again.".into(),
        );
    }
    if unprotected {
        problems.push("GitHub requires no test for this branch, so nothing protects it.".into());
    }
    if files.is_empty() {
        problems.push("It changes nothing.".into());
    }
    if grant.publishes.is_some()
        && preview.is_none()
        && tests
            .iter()
            .any(|test| test.name == BUILT && test.state == TestState::Passed)
    {
        problems.push("Cloudflare does not say where the finished website can be seen.".into());
    }
    for test in &tests {
        problems.extend(match test.state {
            TestState::Passed => None,
            TestState::Skipped if !test.required => None,
            TestState::Skipped => Some(format!("The test {} was skipped.", test.name)),
            TestState::Missing => Some(format!("The test {} has not run.", test.name)),
            TestState::Running => Some(format!("The test {} is still running.", test.name)),
            TestState::Failed => Some(format!("The test {} failed.", test.name)),
        });
    }
    Ok(Look {
        title: text(&last, "/title")
            .ok_or_else(odd)?
            .chars()
            .take(300)
            .collect(),
        head,
        main,
        // Unless GitHub says that it is private, treat it as public.
        public: is("/base/repo/private") != Some(true),
        preview,
        tests,
        files,
        problems,
    })
}
