//! Changes at a made-up Porkbun and Cloudflare on this computer, with keys and
//! signatures made by OpenSSL, which stands in for the phone.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use gc_commander::receipts::hex;
use gc_commander::{clock, receipts};
use serde_json::{json, Value};

const KEY: &str = "pk1_made_up_0123456789abcdef";
const SECRET: &str = "sk1_made_up_fedcba9876543210";
const TOKEN: &str = "made-up_token.0123456789abcdef";
const ACCOUNT: &str = "0123456789abcdef0123456789abcdef";
static NEXT: AtomicU32 = AtomicU32::new(0);

fn version(letter: char) -> String {
    let part = |n: usize| letter.to_string().repeat(n);
    format!(
        "{}-{}-{}-{}-{}",
        part(8),
        part(4),
        part(4),
        part(4),
        part(12)
    )
}

fn deployed(letter: char, environment: &str, status: &str) -> Value {
    json!({"id": version(letter), "url": format!("https://{}.garden.pages.dev", letter.to_string().repeat(8)), "environment": environment,
        "created_on": "2026-11-14T23:33:01.422027Z", "latest_stage": {"name": "deploy", "status": status},
        "deployment_trigger": {"metadata": {"branch": "main", "commit_hash": letter.to_string().repeat(40), "commit_message": format!("Version {letter} \"new\"\nmore")}}})
}

fn record(id: &str, kind: &str, name: &str, content: &str, prio: &str) -> Value {
    json!({"id": id, "type": kind, "name": name, "content": content, "ttl": "600", "prio": prio, "notes": "mine"})
}

/// How the services answer to a real change.
#[derive(Clone, Copy, PartialEq)]
enum Mood {
    Works,
    /// Makes the change, then hangs up.
    Mute,
    /// Hangs up without a change.
    Gone,
    /// Says yes without a change.
    Liar,
    Refuses,
}

struct World {
    records: Vec<Value>,
    safe: bool,
    would: bool,
    mood: Mood,
    /// Porkbun writes this instead of what it was told.
    writes: Option<&'static str>,
    live: char,
    versions: Vec<Value>,
    /// Right before the request with this number, someone else changes the record and the website.
    meddles_at: Option<usize>,
    seen: usize,
    sent: Vec<String>,
    /// Copies of all records that existed when the real change came.
    copies: PathBuf,
    copy: Option<Value>,
}

impl World {
    fn new() -> Self {
        Self {
            records: vec![
                record("100", "NS", "example.com", "a.ns.example.net", "0"),
                record("101", "A", "photos.example.com", "192.0.2.10", "0"),
                record("102", "A", "example.com", "192.0.2.10", "0"),
                record("103", "MX", "example.com", "mail.example.net", "10"),
                record("104", "CNAME", "www.example.com", "garden.pages.dev", "0"),
                record("105", "TXT", "example.com", "v=spf1 -all", "0"),
                record("106", "A", "twice.example.com", "192.0.2.11", "0"),
                record("107", "A", "twice.example.com", "192.0.2.11", "0"),
            ],
            safe: true,
            would: true,
            mood: Mood::Works,
            writes: None,
            live: 'a',
            versions: vec![
                deployed('a', "production", "success"),
                deployed('c', "preview", "success"),
                deployed('d', "production", "failure"),
                deployed('b', "production", "success"),
            ],
            meddles_at: None,
            seen: 0,
            sent: vec![],
            copies: PathBuf::new(),
            copy: None,
        }
    }

    fn meddle(&mut self) {
        self.records[1]["content"] = json!("192.0.2.99");
        self.live = 'd';
    }

    fn answer(&mut self, method: &str, path: &str, body: &str) -> Option<(u16, Value)> {
        self.seen += 1;
        if self.meddles_at == Some(self.seen) {
            self.meddle();
        }
        let body: Value = serde_json::from_str(body).unwrap_or(Value::Null);
        if let Some(rest) = path.strip_prefix("/porkbun/dns/") {
            return self.porkbun(method, rest, &body);
        }
        let rest = path.strip_prefix(&format!(
            "/cloudflare/accounts/{ACCOUNT}/pages/projects/garden"
        ))?;
        self.cloudflare(method, rest)
    }

    fn porkbun(&mut self, method: &str, path: &str, body: &Value) -> Option<(u16, Value)> {
        let mut parts = path.split('/');
        let (what, domain, number) = (parts.next()?, parts.next()?, parts.next());
        assert_eq!(domain, "example.com");
        match (method, what) {
            ("GET", "retrieve") => {
                return Some((200, json!({"status": "SUCCESS", "records": self.records})))
            }
            ("GET", "preflight") => {
                return Some((
                    200,
                    json!({"status": "SUCCESS", "safe": self.safe, "blockers": [], "warnings": []}),
                ))
            }
            _ => assert_eq!(method, "POST"),
        }
        let place = number.map(|n| self.records.iter().position(|r| r["id"] == n).unwrap());
        if body["dryRun"] == true {
            return Some((
                200,
                json!({"status": "SUCCESS", "wouldSucceed": self.would}),
            ));
        }
        self.sent.push(format!("{path} {body}"));
        self.copy = fs::read_dir(&self.copies).ok().and_then(|mut all| {
            serde_json::from_slice(&fs::read(all.next()?.ok()?.path()).ok()?).ok()
        });
        if matches!(self.mood, Mood::Works | Mood::Mute) {
            let made = |id: &str| {
                let own = body["name"].as_str().unwrap();
                let name = if own.is_empty() {
                    domain.to_owned()
                } else {
                    format!("{own}.{domain}")
                };
                json!({"id": id, "type": body["type"], "name": name, "content": self.writes.map_or(body["content"].clone(), |w| json!(w)),
                    "ttl": body["ttl"], "prio": body.get("prio").cloned().unwrap_or(json!("0")), "notes": null})
            };
            match (what, place) {
                ("create", None) => {
                    let id = (200 + self.sent.len()).to_string();
                    self.records.push(made(&id));
                }
                ("edit", Some(place)) => self.records[place] = made(number?),
                ("delete", Some(place)) => drop(self.records.remove(place)),
                _ => panic!("{path}"),
            }
        }
        match self.mood {
            Mood::Works | Mood::Liar => Some((200, json!({"status": "SUCCESS"}))),
            Mood::Refuses => Some((400, json!({"status": "ERROR", "message": "no"}))),
            _ => None,
        }
    }

    fn cloudflare(&mut self, method: &str, path: &str) -> Option<(u16, Value)> {
        let ok = |result: Value| Some((200, json!({"success": true, "result": result})));
        let find = |id: &str| self.versions.iter().find(|v| v["id"] == id).cloned();
        if method == "POST" {
            let id = path
                .strip_prefix("/deployments/")?
                .strip_suffix("/rollback")?
                .to_owned();
            self.sent.push(path.to_owned());
            if matches!(self.mood, Mood::Works | Mood::Mute) {
                self.live = id.chars().next()?;
            }
            return match self.mood {
                Mood::Works | Mood::Liar => ok(json!({})),
                Mood::Refuses => Some((403, json!({"success": false}))),
                _ => None,
            };
        }
        if path.is_empty() {
            return ok(
                json!({"name": "garden", "domains": ["garden.pages.dev", "www.example.com"], "canonical_deployment": find(&version(self.live))}),
            );
        }
        if let Some(id) = path.strip_prefix("/deployments/") {
            return find(id).map_or(Some((404, json!({"success": false}))), ok);
        }
        assert_eq!(path, "/deployments?page=1&per_page=25");
        ok(json!(self.versions))
    }
}

fn answer(stream: TcpStream, world: &Mutex<World>) -> Option<()> {
    let mut input = BufReader::new(stream.try_clone().ok()?);
    let mut line = String::new();
    input.read_line(&mut line).ok()?;
    let mut words = line.split(' ');
    let (method, path) = (words.next()?.to_owned(), words.next()?.to_owned());
    let (mut length, mut keys) = (0, Vec::new());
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
            "authorization" | "x-api-key" | "x-secret-api-key" => keys.push(value.to_owned()),
            _ => {}
        }
    }
    let mut body = vec![0; length];
    input.read_exact(&mut body).ok()?;
    keys.sort();
    // Each service gets its own key, and never the other's.
    let allowed = if path.starts_with("/porkbun/") {
        keys == [KEY, SECRET]
    } else {
        keys == [format!("Bearer {TOKEN}")]
    };
    let (status, value) = if allowed {
        world
            .lock()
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
    world: Arc<Mutex<World>>,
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
            .join(format!("gcw-{}-{number}", std::process::id()));
        fs::create_dir_all(&base).unwrap();
        let world = Arc::new(Mutex::new(World::new()));
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let shared = Arc::clone(&world);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                answer(stream, &shared);
            }
        });
        let desk = Self { base, world, port };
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
        desk.keep(
            "porkbun",
            &json!({"api_key": KEY, "secret_api_key": SECRET}).to_string(),
        );
        desk.keep(
            "cloudflare",
            &json!({"account_id": ACCOUNT, "api_token": TOKEN}).to_string(),
        );
        desk.policy(|_| {});
        desk.world(|w| w.copies = desk.base.join("web/copies"));
        desk
    }

    fn with(change: impl FnOnce(&mut World)) -> Self {
        let desk = Self::new();
        desk.world(change);
        desk
    }

    fn world(&self, change: impl FnOnce(&mut World)) {
        change(&mut self.world.lock().unwrap());
    }

    /// What really changed something: dry runs do not count.
    fn sent(&self) -> Vec<String> {
        self.world.lock().unwrap().sent.clone()
    }

    fn keep(&self, name: &str, text: &str) {
        let _ = fs::remove_file(self.path(name));
        fs::write(self.path(name), text).unwrap();
        fs::set_permissions(self.path(name), fs::Permissions::from_mode(0o600)).unwrap();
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
        let ends = clock::format_utc(clock::now() + 3600);
        let mut policy = json!({"schema": 1, "device_label": "Test device", "test_api": format!("http://127.0.0.1:{}", self.port),
            "approvers": [{"name": "phone", "key": self.public("phone")}],
            "domains": [{"id": "home", "domain": "example.com", "keys_file": self.path("porkbun"), "careful": ["login.example.com"], "expires_at": ends}],
            "sites": [{"id": "site", "site": "garden", "keys_file": self.path("cloudflare"), "expires_at": ends}]});
        change(&mut policy);
        let path = self.path("policy.json");
        let _ = fs::remove_file(&path);
        fs::write(&path, policy.to_string()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    }

    fn call(&self, approver: bool, tool: &str, arguments: &Value) -> Result<Value, String> {
        let mut command = Command::new(env!("CARGO_BIN_EXE_gc-web"));
        command.args([
            "call",
            "--policy",
            &self.path("policy.json"),
            "--receipts",
            &self.path("receipts"),
            "--changes",
            &self.path("web"),
        ]);
        if approver {
            command.args(["--as", "approver"]);
        }
        let output = command
            .args([tool, &arguments.to_string()])
            .output()
            .unwrap();
        let text = String::from_utf8(output.stdout).unwrap();
        for key in [KEY, SECRET, TOKEN, ACCOUNT] {
            assert!(!text.contains(key), "a key leaked");
        }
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

    fn dns(&self, arguments: Value) -> Result<Value, String> {
        let mut all = json!({"domain": "example.com", "type": "A", "name": "photos.example.com", "value": "192.0.2.10"});
        for (key, value) in arguments.as_object().unwrap() {
            all[key] = value.clone();
        }
        all.as_object_mut()
            .unwrap()
            .retain(|_, value| !value.is_null());
        self.call(false, "request_dns_change", &all)
    }

    fn change(&self) -> Result<Value, String> {
        self.dns(json!({"action": "change", "new_value": "192.0.2.25"}))
    }

    fn back(&self) -> Result<Value, String> {
        self.call(
            false,
            "request_site_version",
            &json!({"site": "garden", "version": "bbbbbbbb"}),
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
        let all = self.call(false, "list_requests", &json!({})).unwrap();
        all["requests"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["request"] == change)
            .unwrap()
            .clone()
    }
}

fn lines(statement: &str) -> Vec<(String, String)> {
    statement
        .lines()
        .skip(1)
        .map(|line| line.split_once(": ").unwrap())
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .collect()
}

fn fact(statement: &str, key: &str) -> String {
    lines(statement)
        .into_iter()
        .find(|(name, _)| name == key)
        .unwrap()
        .1
}

#[test]
fn an_approved_record_changes_once_and_exactly() {
    let desk = Desk::new();
    assert_eq!(desk.change().unwrap()["request"], "w1");
    assert!(desk.sent().is_empty(), "asking must not change anything");
    assert_eq!(
        desk.call(true, "list_proposals", &json!({})).unwrap(),
        json!({"device": "Test device", "proposals": [{"change": "w1"}]})
    );
    assert_eq!(
        desk.call(
            true,
            "read_proposal",
            &json!({"change": "w1", "part": "now"})
        )
        .unwrap(),
        json!({"change": "w1", "part": "now", "ready": true, "moved": false, "problems": []})
    );
    let statement = desk.statement("w1");
    assert!(statement.starts_with("GoreeCloud domain approval 1\nchange: w1\nnonce: "));
    let keys: Vec<_> = lines(&statement).into_iter().map(|(key, _)| key).collect();
    assert_eq!(
        keys.join(" "),
        "change nonce asked client grant domain action type name before before-ttl before-priority after after-ttl after-priority records near careful"
    );
    for (key, value) in [
        ("grant", "\"home\""),
        ("domain", "\"example.com\""),
        ("action", "change"),
        ("type", "A"),
        ("name", "\"photos.example.com\""),
        ("before", "\"192.0.2.10\""),
        ("before-ttl", "600"),
        ("before-priority", "-"),
        ("after", "\"192.0.2.25\""),
        ("after-ttl", "600"),
        ("after-priority", "-"),
        ("records", "8"),
        ("careful", "-"),
    ] {
        assert_eq!(fact(&statement, key), value, "{key}");
    }
    assert_eq!(
        desk.decide("w1", "apply").unwrap(),
        json!({"change": "w1", "state": "done", "checked": true})
    );
    assert_eq!(
        desk.sent(),
        [r#"edit/example.com/101 {"content":"192.0.2.25","name":"photos","ttl":"600","type":"A"}"#]
    );
    desk.world(|w| {
        // Everything was saved before the change, with the old value.
        let copy = w.copy.clone().unwrap();
        assert_eq!(copy["records"].as_array().unwrap().len(), 8);
        assert_eq!(copy["records"][1]["content"], "192.0.2.10");
        assert_eq!(w.records[1]["content"], "192.0.2.25");
        assert_eq!(w.records.len(), 8);
    });
    // Used up: the same request cannot be read, approved or listed again.
    assert!(desk
        .call(true, "read_proposal", &json!({"change": "w1"}))
        .unwrap_err()
        .contains("done, not waiting"));
    assert_eq!(
        desk.call(true, "list_proposals", &json!({})).unwrap()["proposals"],
        json!([])
    );
    let log = fs::read_to_string(desk.path("receipts")).unwrap();
    assert!(
        log.contains("change A photos.example.com (w1): apply, signed by phone")
            && log.contains("\"change_ended\"")
    );
    assert!(!log.contains(KEY) && !log.contains(SECRET) && !log.contains("192.0.2"));
    receipts::verify(desk.path("receipts").as_ref()).unwrap();
    for folder in ["web", "web/copies"] {
        for file in fs::read_dir(desk.path(folder)).unwrap() {
            let file = file.unwrap();
            assert_eq!(file.metadata().unwrap().permissions().mode() & 0o077, 0);
        }
    }
}

#[test]
fn records_can_be_added_and_removed() {
    let desk = Desk::new();
    desk.dns(json!({"action": "add", "type": "txt", "name": "_Check.Example.com.", "value": "code=\"a b\"", "ttl": 3600}))
        .unwrap();
    let statement = desk.statement("w1");
    assert_eq!(fact(&statement, "name"), "\"_check.example.com\"");
    assert_eq!(fact(&statement, "before"), "-");
    assert_eq!(fact(&statement, "after"), r#""code=\"a b\"""#);
    assert_eq!(fact(&statement, "after-ttl"), "3600");
    assert_eq!(desk.decide("w1", "apply").unwrap()["checked"], true);
    desk.dns(json!({"action": "add", "type": "MX", "name": "example.com", "value": "second.example.net", "priority": 20}))
        .unwrap();
    assert_eq!(fact(&desk.statement("w2"), "after-priority"), "20");
    assert_eq!(desk.decide("w2", "apply").unwrap()["checked"], true);
    desk.dns(json!({"action": "remove", "type": "MX", "name": "example.com", "value": "mail.example.net"}))
        .unwrap();
    let statement = desk.statement("w3");
    assert_eq!(
        (
            fact(&statement, "before-priority"),
            fact(&statement, "after")
        ),
        ("10".to_owned(), "-".to_owned())
    );
    assert_eq!(fact(&statement, "careful"), "remove,mail,main");
    assert_eq!(desk.decide("w3", "apply").unwrap()["checked"], true);
    // Only the priority or the time can change too.
    desk.dns(json!({"action": "change", "type": "MX", "name": "example.com", "value": "second.example.net", "priority": 5, "ttl": 700}))
        .unwrap();
    assert_eq!(desk.decide("w4", "apply").unwrap()["checked"], true);
    assert_eq!(
        desk.sent(),
        [
            r#"create/example.com {"content":"code=\"a b\"","name":"_check","ttl":"3600","type":"TXT"}"#,
            r#"create/example.com {"content":"second.example.net","name":"","prio":"20","ttl":"600","type":"MX"}"#,
            "delete/example.com/103 {}",
            r#"edit/example.com/202 {"content":"second.example.net","name":"","prio":"5","ttl":"700","type":"MX"}"#,
        ]
    );
}

#[test]
fn an_older_website_goes_live_once() {
    let desk = Desk::new();
    desk.back().unwrap();
    let statement = desk.statement("w1");
    assert!(statement.starts_with("GoreeCloud website approval 1\nchange: w1\n"));
    let keys: Vec<_> = lines(&statement).into_iter().map(|(key, _)| key).collect();
    assert_eq!(
        keys.join(" "),
        "change nonce asked client grant site addresses live live-made live-title live-commit back back-made back-title back-commit look"
    );
    for (key, value) in [
        ("site", "\"garden\"".to_owned()),
        (
            "addresses",
            r#"["garden.pages.dev","www.example.com"]"#.into(),
        ),
        ("live", version('a')),
        ("live-title", r#""Version a \"new\"""#.into()),
        ("back", version('b')),
        ("back-made", "2026-11-14T23:33:01Z".into()),
        ("back-title", r#""Version b \"new\"""#.into()),
        ("back-commit", "b".repeat(40)),
        ("look", "\"https://bbbbbbbb.garden.pages.dev\"".into()),
    ] {
        assert_eq!(fact(&statement, key), value, "{key}");
    }
    assert_eq!(
        desk.decide("w1", "apply").unwrap(),
        json!({"change": "w1", "state": "done", "checked": true})
    );
    assert_eq!(
        desk.sent(),
        [format!("/deployments/{}/rollback", version('b'))]
    );
    assert!(desk.back().unwrap_err().contains("live already"));
}

#[test]
fn what_makes_no_sense_cannot_even_be_asked_for() {
    let desk = Desk::new();
    let add = |more: Value| {
        let mut all = json!({"action": "add", "name": "new.example.com", "value": "192.0.2.1"});
        for (key, value) in more.as_object().unwrap() {
            all[key] = value.clone();
        }
        all
    };
    for (why, arguments) in [
        (
            "type cannot be changed",
            add(json!({"type": "NS", "value": "a.example.net"})),
        ),
        ("type cannot be changed", add(json!({"type": "SOA"}))),
        ("must be complete", add(json!({"name": "new"}))),
        ("must be complete", add(json!({"name": "new.example.org"}))),
        ("must be complete", add(json!({"name": "newexample.com"}))),
        ("must be complete", add(json!({"name": "a..example.com"}))),
        ("must be complete", add(json!({"name": "a b.example.com"}))),
        ("must be complete", add(json!({"name": "a.*.example.com"}))),
        ("must be complete", add(json!({"name": ".example.com"}))),
        (
            "must be complete",
            add(json!({"name": "a/../x.example.com"})),
        ),
        ("not possible", add(json!({"value": "192.0.2.256"}))),
        ("not possible", add(json!({"value": "example.com"}))),
        ("not possible", add(json!({"value": ""}))),
        ("not possible", add(json!({"type": "AAAA"}))),
        (
            "not possible",
            add(json!({"type": "CNAME", "value": "no dots"})),
        ),
        (
            "not possible",
            add(json!({"type": "TXT", "value": "two\nlines"})),
        ),
        ("not possible", add(json!({"type": "TXT", "value": " x"}))),
        (
            "not possible",
            add(json!({"type": "TXT", "value": "x".repeat(3000)})),
        ),
        (
            "not possible",
            add(json!({"type": "SRV", "value": "1 2", "priority": 1})),
        ),
        ("ttl must be", add(json!({"ttl": 5}))),
        ("ttl must be", add(json!({"ttl": 90000}))),
        ("priority is only", add(json!({"priority": 5}))),
        (
            "priority is missing",
            add(json!({"type": "MX", "value": "m.example.net"})),
        ),
        ("Leave out", add(json!({"new_value": "192.0.2.2"}))),
        (
            "exists already",
            add(json!({"name": "photos.example.com", "value": "192.0.2.10"})),
        ),
        (
            "cannot share its name",
            add(json!({"name": "www.example.com"})),
        ),
        (
            "cannot share its name",
            add(json!({"name": "photos.example.com", "type": "CNAME", "value": "a.example.net"})),
        ),
        ("did not allow", add(json!({"domain": "example.org"}))),
        ("do not match", add(json!({"force": true}))),
        ("do not match", json!({"action": "replace"})),
        (
            "no record with that",
            json!({"action": "remove", "value": "192.0.2.77"}),
        ),
        (
            "no record with that",
            json!({"action": "remove", "name": "twice.example.com"}),
        ),
        (
            "more than once",
            json!({"action": "remove", "name": "twice.example.com", "value": "192.0.2.11"}),
        ),
        (
            "change nothing",
            json!({"action": "change", "new_value": "192.0.2.10"}),
        ),
        (
            "value is missing",
            json!({"action": "change", "value": null}),
        ),
        (
            "not possible",
            json!({"action": "change", "new_value": "x"}),
        ),
        ("Leave out", json!({"action": "remove", "ttl": 700})),
    ] {
        let refusal = desk.dns(arguments.clone()).unwrap_err();
        assert!(refusal.contains(why), "{why}: {refusal} for {arguments}");
    }
    for (why, site, version) in [
        ("only a preview", "garden", "cccccccc"),
        ("never finished", "garden", "dddddddd"),
        ("live already", "garden", "aaaaaaaa"),
        ("no such version", "garden", "eeeeeeee"),
        ("8 characters", "garden", "../../x"),
        ("8 characters", "garden", "BBBBBBBB"),
        ("did not allow", "other", "bbbbbbbb"),
        ("did not allow", "garden/x", "bbbbbbbb"),
    ] {
        let refusal = desk
            .call(
                false,
                "request_site_version",
                &json!({"site": site, "version": version}),
            )
            .unwrap_err();
        assert!(refusal.contains(why), "{why}: {refusal}");
    }
    assert!(desk.sent().is_empty());
    assert_eq!(
        desk.call(true, "list_proposals", &json!({})).unwrap()["proposals"],
        json!([])
    );
}

#[test]
fn risky_changes_are_named() {
    let desk = Desk::new();
    for (why, arguments) in [
        ("-", json!({"action": "change", "new_value": "192.0.2.25"})),
        ("remove", json!({"action": "remove"})),
        (
            "main",
            json!({"action": "change", "name": "example.com", "new_value": "192.0.2.25"}),
        ),
        (
            "mail",
            json!({"action": "add", "type": "TXT", "name": "_dmarc.example.com", "value": "v=DMARC1; p=none"}),
        ),
        (
            "mail",
            json!({"action": "add", "type": "TXT", "name": "k1._domainkey.example.com", "value": "p=abc"}),
        ),
        (
            "mail,main",
            json!({"action": "change", "type": "TXT", "name": "example.com", "value": "v=spf1 -all", "new_value": "gone"}),
        ),
        (
            "listed",
            json!({"action": "add", "name": "Login.example.com", "value": "192.0.2.1"}),
        ),
        (
            "many",
            json!({"action": "add", "name": "*.example.com", "value": "192.0.2.1"}),
        ),
        (
            "main,certificates",
            json!({"action": "add", "type": "CAA", "name": "example.com", "value": "0 issue \"ca.example\""}),
        ),
    ] {
        let name = desk.dns(arguments.clone()).unwrap()["request"]
            .as_str()
            .unwrap()
            .to_owned();
        assert_eq!(fact(&desk.statement(&name), "careful"), why, "{arguments}");
    }
}

#[test]
fn an_approval_counts_only_for_what_was_seen() {
    type Case = (&'static str, bool, fn(&mut World));
    let cases: Vec<Case> = vec![
        ("changed after you looked", true, |w| w.meddle()),
        ("changed after you looked", true, |w| {
            w.records
                .push(record("300", "A", "photos.example.com", "192.0.2.3", "0"))
        }),
        ("changed after you looked", true, |w| {
            w.records[1]["ttl"] = json!("900")
        }),
        ("not ready for a change", true, |w| w.safe = false),
        ("would not work", true, |w| w.would = false),
        ("Porkbun refused it", true, |w| w.mood = Mood::Refuses),
        ("changed after you looked", false, |w| w.meddle()),
        ("never finished", false, |w| {
            w.versions[3]["latest_stage"]["status"] = json!("canceled")
        }),
        ("describes that version differently", false, |w| {
            w.versions[3]["deployment_trigger"]["metadata"]["commit_message"] = json!("Else")
        }),
        ("may not do that", false, |w| w.mood = Mood::Refuses),
    ];
    for (why, dns, change) in cases {
        let desk = Desk::new();
        if dns { desk.change() } else { desk.back() }.unwrap();
        desk.world(change);
        let refused = desk.world.lock().unwrap().mood == Mood::Refuses;
        let refusal = desk.decide("w1", "apply").unwrap_err();
        assert!(
            refusal.contains(why) && refusal.contains("Nothing was changed."),
            "{why}: {refusal}"
        );
        assert_eq!(desk.sent().len(), usize::from(refused), "{why}");
        // The approval is used up, even if everything looks right again.
        assert_eq!(desk.state("w1")["state"], "failed", "{why}");
        assert!(desk
            .call(true, "read_proposal", &json!({"change": "w1"}))
            .is_err());
    }
    // A change to another name does not matter.
    let desk = Desk::new();
    desk.change().unwrap();
    desk.world(|w| w.records[4]["content"] = json!("other.example.net"));
    assert_eq!(desk.decide("w1", "apply").unwrap()["checked"], true);
}

#[test]
fn the_phone_hears_what_changed_meanwhile() {
    let desk = Desk::new();
    desk.change().unwrap();
    desk.back().unwrap();
    let now = |change: &str| {
        let now = desk
            .call(
                true,
                "read_proposal",
                &json!({"change": change, "part": "now"}),
            )
            .unwrap();
        (
            now["ready"] == true,
            now["moved"] == true,
            now["problems"].clone(),
        )
    };
    desk.world(|w| w.versions[3]["latest_stage"]["status"] = json!("failure"));
    let (ready, moved, problems) = now("w2");
    assert!(!ready && !moved && problems[0].as_str().unwrap().contains("never finished"));
    desk.world(World::meddle);
    assert_eq!(now("w1"), (false, true, json!([])));
    assert_eq!(now("w2"), (false, true, json!([])));
}

#[test]
fn nothing_is_sent_without_a_copy() {
    let desk = Desk::new();
    desk.change().unwrap();
    fs::write(desk.path("web/copies"), "in the way").unwrap();
    assert!(desk
        .decide("w1", "apply")
        .unwrap_err()
        .contains("Nothing was changed."));
    assert!(desk.sent().is_empty());
}

#[test]
fn a_lost_answer_is_looked_up_and_never_sent_again() {
    for ask in [Desk::change, Desk::back] {
        let desk = Desk::with(|w| w.mood = Mood::Mute);
        ask(&desk).unwrap();
        assert_eq!(desk.decide("w1", "apply").unwrap()["checked"], true);
        assert_eq!(desk.sent().len(), 1);
        let desk = Desk::with(|w| w.mood = Mood::Gone);
        ask(&desk).unwrap();
        assert!(desk
            .decide("w1", "apply")
            .unwrap_err()
            .contains("Nobody said whether"));
        assert_eq!(desk.state("w1")["state"], "working");
        let age = || {
            let file = desk.base.join("web/w1.json");
            let mut record: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
            record["decided_at"] = json!(clock::format_utc(clock::now() - 600));
            fs::write(&file, record.to_string()).unwrap();
        };
        age();
        assert_eq!(desk.state("w1")["state"], "failed");
        assert_eq!(desk.sent().len(), 1);
    }
}

#[test]
fn it_says_so_when_the_result_is_not_what_was_approved() {
    // Porkbun wrote something else.
    let desk = Desk::with(|w| w.writes = Some("192.0.2.26"));
    desk.change().unwrap();
    assert_eq!(desk.decide("w1", "apply").unwrap()["checked"], false);
    assert_eq!(desk.state("w1")["checked"], false);
    // The service said yes, but shows no change yet.
    for ask in [Desk::change, Desk::back] {
        let desk = Desk::with(|w| w.mood = Mood::Liar);
        ask(&desk).unwrap();
        assert_eq!(desk.decide("w1", "apply").unwrap()["checked"], Value::Null);
    }
}

#[test]
fn a_change_that_was_turned_down_does_not_happen() {
    let desk = Desk::new();
    desk.change().unwrap();
    assert_eq!(desk.decide("w1", "discard").unwrap()["state"], "discarded");
    // The key that needs no fingerprint can turn down, but never approve.
    desk.back().unwrap();
    let until = clock::format_utc(clock::now() + 120);
    let quick = desk.public("quick");
    let vouched = desk.sign(
        "phone",
        &format!("GoreeCloud Commander deny key 1\nkey: {quick}\n"),
    );
    let decide = |word: &str| {
        let text = format!("{}decision: {word}\nuntil: {until}\n", desk.statement("w2"));
        desk.call(true, "decide_proposal", &json!({"change": "w2", "decision": word, "until": until, "signature": desk.sign("quick", &text), "deny_key": quick, "vouched": vouched}))
    };
    assert!(decide("apply")
        .unwrap_err()
        .contains("signature does not match"));
    assert_eq!(decide("discard").unwrap()["state"], "discarded");
    assert!(desk.sent().is_empty());
}

#[test]
fn wrong_decisions_are_refused() {
    let desk = Desk::new();
    desk.change().unwrap();
    for (key, signed, seconds, why) in [
        ("stranger", "apply", 120, "signature does not match"),
        ("phone", "discard", 120, "signature does not match"),
        ("phone", "apply", -1, "too late"),
        ("phone", "apply", 900, "too long"),
    ] {
        assert!(desk
            .decide_as(key, "w1", "apply", signed, seconds)
            .unwrap_err()
            .contains(why));
    }
    // An approval for one request is no good for the next one about the same record.
    let until = clock::format_utc(clock::now() + 120);
    let old = desk.sign(
        "phone",
        &format!("{}decision: apply\nuntil: {until}\n", desk.statement("w1")),
    );
    desk.change().unwrap();
    assert_eq!(desk.state("w1")["state"], "replaced");
    assert!(desk
        .call(
            true,
            "decide_proposal",
            &json!({"change": "w2", "decision": "apply", "until": until, "signature": old})
        )
        .unwrap_err()
        .contains("signature does not match"));
    // If the owner lists the name as important meanwhile, the phone did not say so.
    desk.policy(|p| p["domains"][0]["careful"] = json!(["photos.example.com"]));
    assert!(desk
        .call(true, "read_proposal", &json!({"change": "w2"}))
        .unwrap_err()
        .contains("policy changed"));
    desk.policy(|p| p["approvers"] = json!([]));
    assert!(desk
        .change()
        .unwrap_err()
        .contains("has not set up a phone"));
    assert!(desk.back().unwrap_err().contains("has not set up a phone"));
    desk.policy(|p| p["disabled"] = json!(true));
    assert!(desk
        .call(true, "list_proposals", &json!({}))
        .unwrap_err()
        .contains("stopped all"));
    assert!(desk.sent().is_empty());
}

#[test]
fn one_approval_sent_many_times_at_once_counts_once() {
    // The services refuse here, so nothing but the used approval stops a second try.
    let desk = Desk::with(|w| w.mood = Mood::Refuses);
    desk.change().unwrap();
    let until = clock::format_utc(clock::now() + 120);
    let signature = desk.sign(
        "phone",
        &format!("{}decision: apply\nuntil: {until}\n", desk.statement("w1")),
    );
    let decision =
        json!({"change": "w1", "decision": "apply", "until": until, "signature": signature});
    std::thread::scope(|scope| {
        for _ in 0..12 {
            scope.spawn(|| desk.call(true, "decide_proposal", &decision).unwrap_err());
        }
    });
    assert_eq!(desk.sent().len(), 1);
}

#[test]
fn a_change_in_the_last_moment_stops_it() {
    // Asking takes one look at the records. The decision then reads them after Porkbun's own check.
    let desk = Desk::new();
    desk.change().unwrap();
    let seen = desk.world.lock().unwrap().seen;
    desk.world(|w| w.meddles_at = Some(seen + 2));
    assert!(desk
        .decide("w1", "apply")
        .unwrap_err()
        .contains("changed after you looked"));
    assert!(desk.sent().is_empty());
}

#[test]
fn each_side_has_its_own_tools_and_places() {
    let desk = Desk::new();
    desk.change().unwrap();
    for (approver, tool) in [
        (false, "decide_proposal"),
        (false, "read_proposal"),
        (true, "request_dns_change"),
        (true, "request_site_version"),
        (true, "web_access"),
    ] {
        assert!(desk
            .call(approver, tool, &json!({"change": "w1"}))
            .unwrap_err()
            .contains("no such tool"));
    }
    for change in ["e1", "m1", "w0", "w01", "w+1", "w2", "../w1", ""] {
        assert!(
            desk.call(true, "read_proposal", &json!({"change": change}))
                .unwrap_err()
                .contains("no such request"),
            "{change}"
        );
    }
    for list in ["domains", "sites"] {
        desk.policy(|p| p[list][0]["expires_at"] = json!("2026-01-01T00:00:00Z"));
        let refusal = if list == "domains" {
            desk.change()
        } else {
            desk.back()
        };
        assert!(refusal.unwrap_err().contains("has ended"));
        assert_eq!(
            desk.call(false, "web_access", &json!({})).unwrap()[list][0]["active"],
            false
        );
    }
}

#[test]
fn the_keys_and_the_policy_must_be_safe() {
    let desk = Desk::new();
    fs::set_permissions(desk.path("porkbun"), fs::Permissions::from_mode(0o644)).unwrap();
    assert!(desk.change().unwrap_err().contains("not in a private file"));
    for bad in [
        json!({"api_key": "short", "secret_api_key": SECRET}),
        json!({"api_key": format!("{KEY}\r\nX: y"), "secret_api_key": SECRET}),
        json!({"api_key": KEY}),
    ] {
        desk.keep("porkbun", &bad.to_string());
        assert!(desk
            .change()
            .unwrap_err()
            .contains("does not look like one"));
    }
    for bad in [
        json!({"account_id": "../x", "api_token": TOKEN}),
        json!({"account_id": ACCOUNT, "api_token": "bad token bad token bad"}),
    ] {
        desk.keep("cloudflare", &bad.to_string());
        assert!(desk.back().unwrap_err().contains("does not look like one"));
    }
    type Case = fn(&mut Value);
    let bad: Vec<Case> = vec![
        |p| p["test_api"] = json!("https://example.org"),
        |p| p["test_api"] = json!("http://127.0.0.1:80@example.org"),
        |p| p["schema"] = json!(2),
        |p| p["extra"] = json!(1),
        |p| p["domains"][0]["domain"] = json!("localhost"),
        |p| p["domains"][0]["domain"] = json!("Example.com"),
        |p| p["domains"][0]["careful"] = json!(["login.example.org"]),
        |p| p["domains"][0]["keys_file"] = json!("porkbun"),
        |p| p["domains"][0]["expires_at"] = json!("2099-01-01T00:00:00Z"),
        |p| p["sites"][0]["site"] = json!("../x"),
        |p| p["sites"][0]["id"] = json!("home"),
        |p| {
            let mut g = p["sites"][0].clone();
            g["id"] = json!("again");
            p["sites"].as_array_mut().unwrap().push(g)
        },
    ];
    for change in bad {
        desk.policy(change);
        let refusal = desk.call(false, "web_access", &json!({})).unwrap_err();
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
        let mut command = Command::new(env!("CARGO_BIN_EXE_gc-web"));
        command.args([
            "serve",
            "--policy",
            &desk.path("policy.json"),
            "--receipts",
            &desk.path("receipts"),
            "--changes",
            &desk.path("web"),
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
        ask(approver, "tools/list", json!({}))["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| {
                let name = t["name"].as_str().unwrap();
                let changes = name.starts_with("request_") || name == "decide_proposal";
                assert_eq!(t["annotations"]["readOnlyHint"], !changes);
                name.to_owned()
            })
            .collect()
    };
    assert_eq!(
        names(false),
        [
            "list_requests",
            "request_dns_change",
            "request_site_version",
            "web_access"
        ]
    );
    assert_eq!(
        names(true),
        ["decide_proposal", "list_proposals", "read_proposal"]
    );
    let asked = ask(
        false,
        "tools/call",
        json!({"name": "request_site_version", "arguments": {"site": "garden", "version": "bbbbbbbb"}}),
    );
    assert_eq!(asked["isError"], false);
    assert_eq!(fact(&desk.statement("w1"), "client"), "\"Claude\"");
}
