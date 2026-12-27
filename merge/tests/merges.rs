//! Merges in a made-up GitHub on this computer, with keys and signatures made
//! by OpenSSL, which stands in for the phone.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use gc_commander::changes::digest;
use gc_commander::receipts::{hex, unhex};
use gc_commander::{clock, receipts};
use serde_json::{json, Value};

const KEY: &str = "made_up_key_0123456789abcdef";
const REPO: &str = "Example/garden";
static NEXT: AtomicU32 = AtomicU32::new(0);

fn id(letter: char) -> String {
    letter.to_string().repeat(40)
}

/// What the made-up GitHub says. Commit "a" is the pull request, "b" is main.
#[derive(Clone)]
struct Hub {
    pull: Value,
    main: String,
    required: Vec<&'static str>,
    rules: Vec<&'static str>,
    runs: Vec<(&'static str, &'static str, Value)>,
    statuses: Vec<(&'static str, &'static str)>,
    files: Value,
    behind: u64,
    /// Who ran the tests, and what they say.
    app: &'static str,
    summary: String,
    /// The answer to a merge. 0 means: merge it, but hang up without an answer. 1 means: only hang up.
    merge: u16,
    new_tree: String,
    /// Before the request with this number, the pull request gets another commit.
    moves_at: Option<usize>,
    seen: Vec<String>,
}

impl Hub {
    fn new() -> Self {
        Self {
            pull: json!({"state": "open", "draft": false, "merged": false, "mergeable": true, "title": "Water the plants\nat night",
                "head": {"sha": id('a')}, "base": {"ref": "main", "repo": {"private": false}}, "merge_commit_sha": id('9')}),
            main: id('b'),
            required: vec!["build", "rules"],
            rules: vec![],
            runs: vec![
                ("build", "completed", json!("success")),
                ("rules", "completed", json!("success")),
                ("extra", "completed", json!("skipped")),
            ],
            statuses: vec![("old style", "success")],
            files: json!([{"filename": "plan.md", "status": "modified", "additions": 1, "deletions": 1, "patch": "@@ -1 +1 @@\n-day\n+night"}]),
            behind: 0,
            app: "cloudflare-workers-and-pages",
            summary: String::new(),
            merge: 200,
            new_tree: id('7'),
            moves_at: None,
            seen: vec![],
        }
    }

    fn answer(&mut self, method: &str, path: &str, body: &str) -> Option<(u16, Value)> {
        if self.moves_at == Some(self.seen.len()) {
            self.pull["head"]["sha"] = json!(id('e'));
        }
        self.seen.push(format!("{method} {path} {body}"));
        let (path, query) = path.split_once('?').unwrap_or((path, ""));
        let first_page = !query.contains("page=") || query.ends_with("page=1");
        let rest = path.strip_prefix("/repos/Example/garden")?;
        let head = id(if path.contains(&id('e')) { 'e' } else { 'a' });
        let ok = |value| Some((200, value));
        if method == "PUT" {
            assert_eq!(rest, "/pulls/12/merge");
            if self.merge <= 1 || self.merge == 200 {
                if self.merge != 1 {
                    self.pull["merged"] = json!(true);
                    self.pull["state"] = json!("closed");
                }
                return if self.merge == 200 {
                    ok(json!({"merged": true, "sha": id('9')}))
                } else {
                    None
                };
            }
            return Some((self.merge, json!({"message": "no"})));
        }
        let page = |all: Value| if first_page { all } else { json!([]) };
        if rest == "/pulls/12" {
            return ok(self.pull.clone());
        }
        if rest == "/branches/main" {
            return ok(
                json!({"commit": {"sha": self.main}, "protection": {"required_status_checks": {"enforcement_level": "everyone", "contexts": self.required}}}),
            );
        }
        if rest == "/rules/branches/main" {
            let checks: Vec<_> = self
                .rules
                .iter()
                .map(|name| json!({"context": name}))
                .collect();
            return ok(page(
                json!([{"type": "deletion"}, {"type": "required_status_checks", "parameters": {"required_status_checks": checks}}]),
            ));
        }
        if rest == format!("/commits/{head}/check-runs") {
            let runs: Vec<_> = self
                .runs
                .iter()
                .map(|(name, status, end)| {
                    json!({"name": name, "status": status, "conclusion": end,
                "started_at": "2026-12-25T00:00:00Z", "completed_at": "2026-12-25T00:02:05Z",
                "app": {"slug": self.app}, "output": {"summary": self.summary}})
                })
                .collect();
            return ok(json!({"check_runs": page(json!(runs))}));
        }
        if rest == format!("/commits/{head}/status") {
            let all: Vec<_> = self
                .statuses
                .iter()
                .map(|(name, state)| json!({"context": name, "state": state}))
                .collect();
            return ok(json!({"statuses": page(json!(all))}));
        }
        if rest == "/pulls/12/files" {
            return ok(page(self.files.clone()));
        }
        if rest == format!("/compare/{}...{head}", self.main) {
            return ok(json!({"behind_by": self.behind}));
        }
        if rest == format!("/git/commits/{}", id('9')) {
            return ok(
                json!({"tree": {"sha": self.new_tree}, "parents": [{"sha": id('b')}, {"sha": id('a')}]}),
            );
        }
        if rest == format!("/git/commits/{}", id('a')) {
            return ok(json!({"tree": {"sha": id('7')}, "parents": []}));
        }
        Some((404, json!({"message": "Not Found"})))
    }

    fn merges(&self) -> Vec<String> {
        self.seen
            .iter()
            .filter(|line| line.starts_with("PUT"))
            .cloned()
            .collect()
    }
}

fn answer(stream: TcpStream, hub: &Mutex<Hub>) -> Option<()> {
    let mut input = BufReader::new(stream.try_clone().ok()?);
    let mut line = String::new();
    input.read_line(&mut line).ok()?;
    let mut words = line.split(' ');
    let (method, path) = (words.next()?.to_owned(), words.next()?.to_owned());
    let (mut length, mut allowed) = (0, false);
    loop {
        let mut header = String::new();
        input.read_line(&mut header).ok()?;
        let header = header.trim();
        if header.is_empty() {
            break;
        }
        let (name, value) = header.split_once(": ")?;
        match name.to_lowercase().as_str() {
            "content-length" => length = value.parse().ok()?,
            "authorization" => allowed = value == format!("Bearer {KEY}"),
            _ => {}
        }
    }
    let mut body = vec![0; length];
    input.read_exact(&mut body).ok()?;
    let (status, value) = if allowed {
        hub.lock()
            .unwrap()
            .answer(&method, &path, &String::from_utf8(body).ok()?)?
    } else {
        (401, json!({"message": "Bad credentials"}))
    };
    let text = value.to_string();
    let mut stream = stream;
    write!(
        stream,
        "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
        text.len()
    )
    .ok()
}

struct Desk {
    base: PathBuf,
    hub: Arc<Mutex<Hub>>,
    port: u16,
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}

fn openssl(args: &[&str], input: &[u8]) -> Vec<u8> {
    let mut child = Command::new("/usr/bin/openssl")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "openssl {args:?}");
    output.stdout
}

impl Desk {
    fn new() -> Self {
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("gcm-{}-{number}", std::process::id()));
        fs::create_dir_all(&base).unwrap();
        let hub = Arc::new(Mutex::new(Hub::new()));
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let shared = Arc::clone(&hub);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                answer(stream, &shared);
            }
        });
        let desk = Self { base, hub, port };
        for name in ["phone", "quick", "stranger"] {
            openssl(
                &[
                    "genpkey",
                    "-algorithm",
                    "EC",
                    "-pkeyopt",
                    "ec_paramgen_curve:P-256",
                    "-out",
                    &desk.path(name),
                ],
                b"",
            );
        }
        fs::write(desk.path("key"), format!("{KEY}\n")).unwrap();
        fs::set_permissions(desk.path("key"), fs::Permissions::from_mode(0o600)).unwrap();
        desk.policy(|_| {});
        desk
    }

    fn with(change: impl FnOnce(&mut Hub)) -> Self {
        let desk = Self::new();
        desk.github(change);
        desk
    }

    fn github(&self, change: impl FnOnce(&mut Hub)) {
        change(&mut self.hub.lock().unwrap());
    }

    fn merges(&self) -> Vec<String> {
        self.hub.lock().unwrap().merges()
    }

    fn path(&self, name: &str) -> String {
        self.base.join(name).to_str().unwrap().to_owned()
    }

    fn public(&self, name: &str) -> String {
        hex(&openssl(
            &[
                "pkey",
                "-in",
                &self.path(name),
                "-pubout",
                "-outform",
                "DER",
            ],
            b"",
        ))
    }

    fn policy(&self, change: impl FnOnce(&mut Value)) {
        let mut policy = json!({"schema": 1, "device_label": "Test device", "token_file": self.path("key"),
            "test_api": format!("http://127.0.0.1:{}", self.port), "approvers": [{"name": "phone", "key": self.public("phone")}],
            "grants": [{"id": "garden", "repository": REPO, "guard": ["scripts/"], "expires_at": clock::format_utc(clock::now() + 3600)}]});
        change(&mut policy);
        let path = self.path("policy.json");
        let _ = fs::remove_file(&path);
        fs::write(&path, policy.to_string()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    }

    fn call(&self, approver: bool, tool: &str, arguments: &Value) -> Result<Value, String> {
        let mut command = Command::new(env!("CARGO_BIN_EXE_gc-merge"));
        command.args([
            "call",
            "--policy",
            &self.path("policy.json"),
            "--receipts",
            &self.path("receipts"),
            "--changes",
            &self.path("merges"),
        ]);
        if approver {
            command.args(["--as", "approver"]);
        }
        let output = command
            .args([tool, &arguments.to_string()])
            .output()
            .unwrap();
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(!text.contains(KEY), "the key leaked");
        let value: Value = serde_json::from_str(&text)
            .unwrap_or_else(|_| panic!("{tool}: {text} {:?}", output.stderr));
        if output.status.success() {
            Ok(value)
        } else {
            Err(format!(
                "{}: {}",
                value["error"].as_str().unwrap(),
                value["message"].as_str().unwrap()
            ))
        }
    }

    fn ask(&self) -> Result<Value, String> {
        self.call(
            false,
            "request_merge",
            &json!({"repository": REPO, "pull": 12, "head": id('a')}),
        )
    }

    fn statement(&self, change: &str) -> String {
        self.call(true, "read_proposal", &json!({"change": change}))
            .unwrap()["statement"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    fn sign(&self, key: &str, text: &str) -> String {
        hex(&openssl(
            &["dgst", "-sha256", "-sign", &self.path(key)],
            text.as_bytes(),
        ))
    }

    fn decide_as(
        &self,
        key: &str,
        change: &str,
        decision: &str,
        signed: &str,
        seconds: i64,
    ) -> Result<Value, String> {
        let until = clock::format_utc(clock::now() + seconds);
        let text = format!(
            "{}decision: {signed}\nuntil: {until}\n",
            self.statement(change)
        );
        self.call(true, "decide_proposal", &json!({"change": change, "decision": decision, "until": until, "signature": self.sign(key, &text)}))
    }

    fn decide(&self, change: &str, decision: &str) -> Result<Value, String> {
        self.decide_as("phone", change, decision, decision, 120)
    }

    fn state(&self, change: &str) -> Value {
        let all = self.call(false, "list_merges", &json!({})).unwrap();
        all["merges"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["merge"] == change)
            .unwrap()
            .clone()
    }
}

#[test]
fn an_approved_merge_happens_once_and_exactly() {
    let desk = Desk::new();
    let status = desk
        .call(
            false,
            "pull_request_status",
            &json!({"repository": REPO, "pull": 12}),
        )
        .unwrap();
    assert_eq!(
        (&status["ready"], &status["head"]),
        (&json!(true), &json!(id('a')))
    );
    assert_eq!(desk.ask().unwrap()["merge"], "m1");
    assert!(desk.merges().is_empty(), "asking must not merge");
    assert_eq!(
        desk.call(true, "list_proposals", &json!({})).unwrap()["proposals"],
        json!([{"change": "m1"}])
    );
    assert_eq!(
        desk.call(
            true,
            "read_proposal",
            &json!({"change": "m1", "part": "now"})
        )
        .unwrap()["ready"],
        true
    );
    let statement = desk.statement("m1");
    assert!(statement.starts_with("GoreeCloud merge approval 1\nchange: m1\nnonce: "));
    for line in [
        "repository: \"Example/garden\"",
        "pull: 12",
        "title: \"Water the plants\\nat night\"",
        &format!("head: {}", id('a')),
        "branch: \"main\"",
        &format!("main: {}", id('b')),
        "method: merge",
        "public: yes",
        "guard: no",
        "unseen: no",
    ] {
        assert!(
            statement.lines().any(|l| l == line),
            "{line} in {statement}"
        );
    }
    assert_eq!(statement.lines().count(), 18);
    let done = desk.decide("m1", "apply").unwrap();
    assert_eq!(
        done,
        json!({"change": "m1", "state": "merged", "commit": id('9'), "as_tested": true})
    );
    let merges = desk.merges();
    assert_eq!(merges.len(), 1);
    let sent: Value = serde_json::from_str(merges[0].splitn(3, ' ').nth(2).unwrap()).unwrap();
    assert_eq!(
        sent,
        json!({"sha": id('a'), "merge_method": "merge", "commit_title": "Merge pull request #12", "commit_message": "Water the plants\nat night"})
    );
    assert_eq!(desk.state("m1")["state"], "merged");
    // Used up: the same request cannot be read, approved or listed again.
    assert!(desk
        .call(true, "read_proposal", &json!({"change": "m1"}))
        .unwrap_err()
        .contains("merged, not waiting"));
    assert_eq!(
        desk.call(true, "list_proposals", &json!({})).unwrap()["proposals"],
        json!([])
    );
    assert!(desk.ask().unwrap_err().contains("already merged"));
    let log = fs::read_to_string(desk.path("receipts")).unwrap();
    assert!(
        log.contains("m1): apply, signed by phone")
            && log.contains("\"merge_ended\"")
            && !log.contains(KEY)
    );
    receipts::verify(desk.path("receipts").as_ref()).unwrap();
    for file in fs::read_dir(desk.path("merges")).unwrap() {
        let file = file.unwrap();
        assert_eq!(file.metadata().unwrap().permissions().mode() & 0o077, 0);
        assert!(!fs::read_to_string(file.path()).unwrap().contains(KEY));
    }
}

#[test]
fn a_repeated_decision_is_refused() {
    let desk = Desk::new();
    desk.ask().unwrap();
    let until = clock::format_utc(clock::now() + 120);
    let signature = desk.sign(
        "phone",
        &format!("{}decision: apply\nuntil: {until}\n", desk.statement("m1")),
    );
    let decision =
        json!({"change": "m1", "decision": "apply", "until": until, "signature": signature});
    desk.call(true, "decide_proposal", &decision).unwrap();
    desk.github(|hub| hub.pull = Hub::new().pull);
    assert!(desk
        .call(true, "decide_proposal", &decision)
        .unwrap_err()
        .contains("not waiting"));
    // The same signature is no good for a new request about the same pull request.
    desk.ask().unwrap();
    let mut again = decision;
    again["change"] = json!("m2");
    assert!(desk
        .call(true, "decide_proposal", &again)
        .unwrap_err()
        .contains("signature does not match"));
    assert_eq!(desk.merges().len(), 1);
}

#[test]
fn a_merge_that_was_turned_down_does_not_happen() {
    let desk = Desk::new();
    desk.ask().unwrap();
    assert_eq!(desk.decide("m1", "discard").unwrap()["state"], "discarded");
    assert!(desk
        .call(true, "read_proposal", &json!({"change": "m1"}))
        .unwrap_err()
        .contains("discarded"));
    // The key that needs no fingerprint can turn down, but never approve.
    desk.ask().unwrap();
    let until = clock::format_utc(clock::now() + 120);
    let quick = desk.public("quick");
    let vouched = desk.sign(
        "phone",
        &format!("GoreeCloud Commander deny key 1\nkey: {quick}\n"),
    );
    let decide = |word: &str| {
        let text = format!("{}decision: {word}\nuntil: {until}\n", desk.statement("m2"));
        desk.call(true, "decide_proposal", &json!({"change": "m2", "decision": word, "until": until, "signature": desk.sign("quick", &text), "deny_key": quick, "vouched": vouched}))
    };
    assert!(decide("apply")
        .unwrap_err()
        .contains("signature does not match"));
    assert_eq!(decide("discard").unwrap()["state"], "discarded");
    assert!(desk.merges().is_empty());
}

#[test]
fn wrong_decisions_are_refused() {
    let desk = Desk::new();
    desk.ask().unwrap();
    assert!(desk
        .decide_as("stranger", "m1", "apply", "apply", 120)
        .unwrap_err()
        .contains("signature does not match"));
    assert!(desk
        .decide_as("phone", "m1", "apply", "discard", 120)
        .unwrap_err()
        .contains("signature does not match"));
    assert!(desk
        .decide_as("phone", "m1", "apply", "apply", -1)
        .unwrap_err()
        .contains("too late"));
    assert!(desk
        .decide_as("phone", "m1", "apply", "apply", 900)
        .unwrap_err()
        .contains("too long"));
    // A change to the policy also ends an open request.
    desk.policy(|policy| policy["grants"][0]["method"] = json!("squash"));
    assert!(desk
        .call(true, "read_proposal", &json!({"change": "m1"}))
        .unwrap_err()
        .contains("policy changed"));
    desk.policy(|policy| policy["approvers"] = json!([]));
    assert!(desk.call(true, "list_proposals", &json!({})).is_err());
    assert!(desk.ask().unwrap_err().contains("has not set up a phone"));
    desk.policy(|policy| policy["disabled"] = json!(true));
    assert!(desk
        .call(true, "list_proposals", &json!({}))
        .unwrap_err()
        .contains("stopped all merges"));
    assert!(desk.merges().is_empty());
}

#[test]
fn what_is_not_ready_cannot_even_be_asked_for() {
    type Case = (&'static str, fn(&mut Hub));
    let cases: Vec<Case> = vec![
        ("still a draft", |h| h.pull["draft"] = json!(true)),
        ("It is closed", |h| h.pull["state"] = json!("closed")),
        ("already merged", |h| h.pull["merged"] = json!(true)),
        ("another branch", |h| h.pull["base"]["ref"] = json!("next")),
        ("conflicts", |h| h.pull["mergeable"] = json!(false)),
        ("lacks the newest", |h| h.behind = 1),
        ("requires no test", |h| h.required.clear()),
        ("changes nothing", |h| h.files = json!([])),
        ("build failed", |h| h.runs[0].2 = json!("failure")),
        ("build failed", |h| h.runs[0].2 = json!("cancelled")),
        ("build is still running", |h| {
            h.runs[0] = ("build", "in_progress", json!(null))
        }),
        ("build was skipped", |h| h.runs[0].2 = json!("skipped")),
        ("build has not run", |h| drop(h.runs.remove(0))),
        ("extra failed", |h| h.runs[2].2 = json!("failure")),
        ("old style failed", |h| h.statuses[0].1 = "error"),
        ("old style is still running", |h| {
            h.statuses[0].1 = "pending"
        }),
        ("locked has not run", |h| h.rules.push("locked")),
        // Two tests with one name: the good one must not hide the bad one.
        ("build failed", |h| {
            h.runs.push(("build", "completed", json!("failure")))
        }),
        ("newest commit of that pull request", |h| {
            h.pull["head"]["sha"] = json!(id('e'))
        }),
        ("changing right now", |h| h.moves_at = Some(3)),
        ("makes no sense", |h| h.pull["head"]["sha"] = json!("main")),
    ];
    for (why, change) in cases {
        let desk = Desk::with(change);
        let refusal = desk.ask().unwrap_err();
        assert!(refusal.contains(why), "{why}: {refusal}");
        assert_eq!(
            desk.call(true, "list_proposals", &json!({})).unwrap()["proposals"],
            json!([]),
            "{why}"
        );
        assert!(desk.merges().is_empty());
    }
}

#[test]
fn an_approval_counts_only_for_what_was_seen() {
    type Case = (&'static str, fn(&mut Hub));
    let cases: Vec<Case> = vec![
        ("changed after you looked", |h| {
            h.pull["head"]["sha"] = json!(id('e'))
        }),
        ("changed after you looked", |h| h.main = id('c')),
        ("build failed", |h| h.runs[0].2 = json!("failure")),
        ("still a draft", |h| h.pull["draft"] = json!(true)),
        ("requires no test", |h| h.required.clear()),
        ("GitHub refused, because", |h| h.merge = 405),
        ("GitHub refused, because", |h| h.merge = 409),
        ("may not merge this", |h| h.merge = 403),
    ];
    for (why, change) in cases {
        let desk = Desk::new();
        desk.ask().unwrap();
        desk.github(change);
        let refused = desk.hub.lock().unwrap().merge != 200;
        if !refused {
            let now = desk
                .call(
                    true,
                    "read_proposal",
                    &json!({"change": "m1", "part": "now"}),
                )
                .unwrap();
            assert_eq!(
                (&now["ready"], &now["moved"]),
                (&json!(false), &json!(why.contains("looked"))),
                "{why}"
            );
        }
        let refusal = desk.decide("m1", "apply").unwrap_err();
        assert!(
            refusal.contains(why) && refusal.to_lowercase().contains("nothing was merged"),
            "{why}: {refusal}"
        );
        assert_eq!(desk.merges().len(), usize::from(refused), "{why}");
        // The approval is used up, even if everything looks right again.
        desk.github(|hub| *hub = Hub::new());
        assert_eq!(desk.state("m1")["state"], "failed", "{why}");
        assert!(desk
            .call(true, "read_proposal", &json!({"change": "m1"}))
            .is_err());
    }
}

#[test]
fn a_lost_answer_is_looked_up_and_never_guessed() {
    let desk = Desk::with(|hub| hub.merge = 0);
    desk.ask().unwrap();
    assert_eq!(desk.decide("m1", "apply").unwrap()["state"], "merged");
    assert_eq!(desk.merges().len(), 1, "it must not be sent twice");
    let desk = Desk::with(|hub| hub.merge = 1);
    desk.ask().unwrap();
    assert!(desk
        .decide("m1", "apply")
        .unwrap_err()
        .contains("did not say"));
    assert_eq!(desk.state("m1")["state"], "merging");
    // It turns out later that it was merged after all.
    desk.github(|hub| hub.pull["merged"] = json!(true));
    let found = desk.state("m1");
    assert_eq!(
        (&found["state"], &found["commit"]),
        (&json!("merged"), &json!(id('9')))
    );
    let desk = Desk::with(|hub| hub.merge = 1);
    desk.ask().unwrap();
    desk.decide("m1", "apply").unwrap_err();
    let file = desk.base.join("merges/m1.json");
    let mut record: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    record["decided_at"] = json!(clock::format_utc(clock::now() - 600));
    fs::write(&file, record.to_string()).unwrap();
    assert_eq!(desk.state("m1")["state"], "failed");
    assert_eq!(desk.merges().len(), 1);
}

#[test]
fn it_says_so_when_the_result_is_not_what_was_tested() {
    let desk = Desk::with(|hub| hub.new_tree = id('8'));
    desk.ask().unwrap();
    let done = desk.decide("m1", "apply").unwrap();
    assert_eq!(
        (&done["state"], &done["as_tested"]),
        (&json!("merged"), &json!(false))
    );
    assert_eq!(desk.state("m1")["as_tested"], false);
}

#[test]
fn the_phone_can_check_everything_it_shows() {
    let long = "x".repeat(400_000);
    let desk = Desk::with(|hub| {
        hub.rules.push("rules");
        hub.files = json!([
            {"filename": ".github/workflows/night.yml", "status": "added", "additions": 1, "deletions": 0, "patch": "@@ -0,0 +1 @@\n+on: push"},
            {"filename": "old.sh", "previous_filename": "scripts/old.sh", "status": "renamed", "additions": 0, "deletions": 0},
            {"filename": "picture.png", "status": "added", "additions": 0, "deletions": 0},
            {"filename": "one.txt", "status": "added", "additions": 1, "deletions": 0, "patch": long},
            {"filename": "two.txt", "status": "added", "additions": 1, "deletions": 0, "patch": long},
        ]);
    });
    desk.ask().unwrap();
    let statement = desk.statement("m1");
    assert!(statement.contains("\nguard: yes\nunseen: yes\n"));
    let part = |name: &str| {
        let (mut data, mut offset) = (Vec::new(), json!(0));
        while !offset.is_null() {
            let piece = desk
                .call(
                    true,
                    "read_proposal",
                    &json!({"change": "m1", "part": name, "offset": offset}),
                )
                .unwrap();
            data.extend(unhex(piece["hex"].as_str().unwrap()).unwrap());
            offset = piece["next_offset"].clone();
        }
        assert!(
            statement.contains(&format!("\n{name}: {}\n", digest(&data))),
            "{name}"
        );
        serde_json::from_slice::<Value>(&data).unwrap()
    };
    let tests = part("tests");
    assert_eq!(
        tests["tests"][0],
        json!({"name": "build", "required": true, "state": "passed", "seconds": 125})
    );
    assert_eq!(
        tests["tests"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|t| t["required"] == true)
            .count(),
        2
    );
    let files = part("files");
    let guard: Vec<_> = files["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| (f["guard"] == true, f["lines"].is_null()))
        .collect();
    // The second long file does not fit any more. Leaving a guarded folder counts as touching it.
    assert_eq!(
        guard,
        [
            (true, false),
            (true, true),
            (false, true),
            (false, false),
            (false, true)
        ]
    );
    // Moving a file without changing it hides nothing.
    let desk = Desk::with(
        |hub| hub.files = json!([{"filename": "b", "previous_filename": "a", "status": "renamed", "additions": 0, "deletions": 0}]),
    );
    desk.ask().unwrap();
    assert!(desk.statement("m1").contains("\nguard: no\nunseen: no\n"));
}

#[test]
fn each_side_has_its_own_tools_and_places() {
    let desk = Desk::new();
    desk.ask().unwrap();
    let refused = |approver: bool, tool: &str, arguments: Value| {
        desk.call(approver, tool, &arguments).unwrap_err()
    };
    assert!(refused(false, "decide_proposal", json!({"change": "m1"})).contains("no such tool"));
    assert!(refused(false, "read_proposal", json!({"change": "m1"})).contains("no such tool"));
    assert!(refused(true, "request_merge", json!({})).contains("no such tool"));
    for repository in [
        "Example/other",
        "example/garden",
        "Example/garden/../other",
        "",
    ] {
        assert!(refused(
            false,
            "request_merge",
            json!({"repository": repository, "pull": 12, "head": id('a')})
        )
        .contains("did not allow"));
    }
    assert!(refused(
        false,
        "request_merge",
        json!({"repository": REPO, "pull": 12, "head": "main"})
    )
    .contains("full commit"));
    assert!(refused(
        false,
        "request_merge",
        json!({"repository": REPO, "pull": 12, "head": id('a'), "force": true})
    )
    .contains("do not match"));
    for change in ["e1", "m0", "m01", "m+1", "m2", "../m1", ""] {
        assert!(
            refused(true, "read_proposal", json!({"change": change})).contains("no such merge"),
            "{change}"
        );
    }
    desk.policy(|policy| policy["grants"][0]["expires_at"] = json!("2026-01-01T00:00:00Z"));
    assert!(desk.ask().unwrap_err().contains("has ended"));
    assert_eq!(
        desk.call(true, "list_proposals", &json!({})).unwrap()["proposals"],
        json!([])
    );
    assert_eq!(
        desk.call(false, "merge_access", &json!({})).unwrap()["projects"][0]["active"],
        false
    );
}

#[test]
fn a_newer_request_takes_the_place_of_an_older_one() {
    let desk = Desk::new();
    desk.ask().unwrap();
    desk.ask().unwrap();
    assert_eq!(
        desk.call(true, "list_proposals", &json!({})).unwrap()["proposals"],
        json!([{"change": "m2"}])
    );
    assert_eq!(desk.state("m1")["state"], "replaced");
}

#[test]
fn the_key_and_the_policy_must_be_safe() {
    let desk = Desk::new();
    fs::set_permissions(desk.path("key"), fs::Permissions::from_mode(0o644)).unwrap();
    assert!(desk.ask().unwrap_err().contains("not in a private file"));
    fs::set_permissions(desk.path("key"), fs::Permissions::from_mode(0o600)).unwrap();
    // A key that could add its own line to curl's settings never gets there.
    for bad in [
        "short",
        "made_up_key_0123456789\"\nurl = \"http://127.0.0.1:1",
    ] {
        fs::write(desk.path("key"), bad).unwrap();
        assert!(desk.ask().unwrap_err().contains("does not look like one"));
    }
    fs::write(desk.path("key"), "another_key_0123456789abcdef").unwrap();
    assert!(desk.ask().unwrap_err().contains("GitHub refused the key"));
    fs::remove_file(desk.path("key")).unwrap();
    assert!(desk.ask().unwrap_err().contains("is missing"));
    type Case = fn(&mut Value);
    let bad: Vec<Case> = vec![
        |p| p["test_api"] = json!("https://example.org"),
        |p| p["test_api"] = json!("http://127.0.0.1:80@example.org"),
        |p| p["schema"] = json!(2),
        |p| p["extra"] = json!(1),
        |p| p["grants"][0]["repository"] = json!("garden"),
        |p| p["grants"][0]["repository"] = json!("Example/.."),
        |p| p["grants"][0]["branch"] = json!("main?x"),
        |p| p["grants"][0]["method"] = json!("rebase"),
        |p| p["grants"][0]["expires_at"] = json!("2099-01-01T00:00:00Z"),
        |p| p["token_file"] = json!("key"),
        |p| {
            let g = p["grants"][0].clone();
            p["grants"].as_array_mut().unwrap().push(g)
        },
    ];
    for change in bad {
        desk.policy(change);
        let refusal = desk.call(false, "merge_access", &json!({})).unwrap_err();
        assert!(refusal.contains("No access"), "{refusal}");
    }
}

#[test]
fn it_speaks_the_same_protocol_as_commander() {
    let desk = Desk::new();
    let meta = json!({"io.modelcontextprotocol/protocolVersion": "2026-07-28", "io.modelcontextprotocol/clientCapabilities": {},
        "io.modelcontextprotocol/clientInfo": {"name": "Claude"}});
    let ask = |approver: bool, method: &str, params: Value| {
        let mut params = params;
        params["_meta"] = meta.clone();
        let mut command = Command::new(env!("CARGO_BIN_EXE_gc-merge"));
        command.args([
            "serve",
            "--policy",
            &desk.path("policy.json"),
            "--receipts",
            &desk.path("receipts"),
            "--changes",
            &desk.path("merges"),
        ]);
        if approver {
            command.args(["--as", "approver"]);
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        writeln!(
            child.stdin.take().unwrap(),
            "{}",
            json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params})
        )
        .unwrap();
        let output = child.wait_with_output().unwrap();
        serde_json::from_slice::<Value>(&output.stdout).unwrap()["result"].clone()
    };
    let names = |approver| -> Vec<String> {
        let list = ask(approver, "tools/list", json!({}));
        list["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| {
                let changes = matches!(
                    t["name"].as_str(),
                    Some("request_merge" | "decide_proposal")
                );
                assert_eq!(t["annotations"]["readOnlyHint"], !changes);
                t["name"].as_str().unwrap().to_owned()
            })
            .collect()
    };
    assert_eq!(
        names(false),
        [
            "list_merges",
            "merge_access",
            "pull_request_status",
            "request_merge"
        ]
    );
    assert_eq!(
        names(true),
        ["decide_proposal", "list_proposals", "read_proposal"]
    );
    let asked = ask(
        false,
        "tools/call",
        json!({"name": "request_merge", "arguments": {"repository": REPO, "pull": 12, "head": id('a')}}),
    );
    assert_eq!(asked["isError"], false);
    assert!(desk.statement("m1").contains("\nclient: \"Claude\"\n"));
}

#[test]
fn one_approval_sent_many_times_at_once_counts_once() {
    // GitHub refuses here, so nothing but the used approval stops a second try.
    let desk = Desk::with(|hub| hub.merge = 409);
    desk.ask().unwrap();
    let until = clock::format_utc(clock::now() + 120);
    let signature = desk.sign(
        "phone",
        &format!("{}decision: apply\nuntil: {until}\n", desk.statement("m1")),
    );
    let decision =
        json!({"change": "m1", "decision": "apply", "until": until, "signature": signature});
    std::thread::scope(|scope| {
        for _ in 0..12 {
            scope.spawn(|| desk.call(true, "decide_proposal", &decision).unwrap_err());
        }
    });
    assert_eq!(desk.merges().len(), 1);
}

#[test]
fn a_merge_that_publishes_a_website_says_so_and_shows_it_first() {
    let site = |desk: &Desk| {
        desk.policy(|p| {
            p["grants"][0]["publishes"] =
                json!({"address": "www.example.com", "preview": "garden.pages.dev"})
        });
    };
    let built = |hub: &mut Hub| {
        hub.runs
            .push(("Cloudflare Pages", "completed", json!("success")));
        hub.summary = "<a href='https://0a1b2c3d.garden.pages.dev'>https://0a1b2c3d.garden.pages.dev</a> <a href='https://main.garden.pages.dev'>".into();
    };
    let desk = Desk::with(built);
    site(&desk);
    desk.ask().unwrap();
    let statement = desk.statement("m1");
    assert!(statement.starts_with("GoreeCloud merge approval 2\nchange: m1\n"));
    assert!(statement.ends_with("\nguard: no\nunseen: no\npublishes: \"www.example.com\"\nlook: \"https://0a1b2c3d.garden.pages.dev\"\n"));
    // Another address would be another promise.
    desk.policy(|p| {
        p["grants"][0]["publishes"] =
            json!({"address": "example.com", "preview": "garden.pages.dev"})
    });
    assert!(desk
        .call(true, "read_proposal", &json!({"change": "m1"}))
        .unwrap_err()
        .contains("policy changed"));
    site(&desk);
    assert_eq!(desk.decide("m1", "apply").unwrap()["state"], "merged");
    // If Cloudflare did not build it, a merge would not reach the website.
    type Case = (&'static str, fn(&mut Hub));
    let cases: Vec<Case> = vec![
        ("Cloudflare Pages has not run", |h| drop(h.runs.pop())),
        ("Cloudflare Pages failed", |h| {
            h.runs[3].2 = json!("failure")
        }),
        ("Cloudflare Pages was skipped", |h| {
            h.runs[3].2 = json!("skipped")
        }),
        ("does not say where", |h| h.app = "someone-else"),
        ("does not say where", |h| h.summary = "Done".into()),
        ("does not say where", |h| {
            h.summary = "https://0a1b2c3d.garden.pages.dev.example.org".into()
        }),
        ("does not say where", |h| {
            h.summary = "https://0a1b2c3d.garden.pages.dev@example.org".into()
        }),
        ("does not say where", |h| {
            h.summary = "https://main.garden.pages.dev".into()
        }),
        // A name of the same length that always shows the newest version, not this one.
        ("does not say where", |h| {
            h.summary = "https://branches.garden.pages.dev".into()
        }),
        ("requires no test", |h| h.required.clear()),
    ];
    for (why, change) in cases {
        let desk = Desk::with(built);
        desk.github(change);
        site(&desk);
        let refusal = desk.ask().unwrap_err();
        assert!(refusal.contains(why), "{why}: {refusal}");
    }
    let desk = Desk::new();
    for bad in [
        json!({"address": "https://x.y", "preview": "garden.pages.dev"}),
        json!({"address": "www.example.com", "preview": "garden.example.com"}),
    ] {
        desk.policy(|p| p["grants"][0]["publishes"] = bad);
        assert!(desk.ask().unwrap_err().contains("No access"));
    }
}
