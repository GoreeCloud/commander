//! Real commands in made-up folders, with keys and signatures made by OpenSSL,
//! which stands in for the phone. systemd runs them for real.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use gc_commander::receipts::{hex, unhex};
use gc_commander::{clock, receipts};
use serde_json::{json, Value};

static NEXT: AtomicU32 = AtomicU32::new(0);

struct Desk {
    base: PathBuf,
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

fn field<'a>(value: &'a Value, name: &str) -> &'a str {
    value[name]
        .as_str()
        .unwrap_or_else(|| panic!("no {name} in {value}"))
}

impl Desk {
    fn new() -> Self {
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("gcr-{}-{number}", std::process::id()));
        fs::create_dir_all(base.join("garden/beds")).unwrap();
        fs::create_dir_all(base.join("elsewhere")).unwrap();
        let desk = Self {
            base: base.canonicalize().unwrap(),
        };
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
        desk.policy(|_| {});
        desk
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
        let mut policy = json!({"schema": 1, "device_label": "Test device", "approvers": [{"name": "phone", "key": self.public("phone")}],
            "grants": [{"id": "garden", "folder": self.path("garden"), "place": "Home / garden", "anything": true, "environment": {"SEASON": "winter"},
                "commands": [
                    {"program": "/usr/bin/touch", "words": ["--"], "more": true, "title": "Plant something", "can": "make an empty file"},
                    {"program": "/usr/bin/touch", "words": ["--", "tree"], "more": false, "title": "Plant a tree", "can": "make an empty file",
                        "undo": "You can dig it out", "affects": "The view", "care": true},
                ], "expires_at": clock::format_utc(clock::now() + 3600)}]});
        change(&mut policy);
        let path = self.path("policy.json");
        let _ = fs::remove_file(&path);
        fs::write(&path, policy.to_string()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    }

    fn call(&self, approver: bool, tool: &str, arguments: &Value) -> Result<Value, String> {
        let mut command = Command::new(env!("CARGO_BIN_EXE_gc-run"));
        command.args([
            "call",
            "--policy",
            &self.path("policy.json"),
            "--receipts",
            &self.path("receipts"),
            "--changes",
            &self.path("runs"),
        ]);
        if approver {
            command.args(["--as", "approver"]);
        }
        let output = command
            .args([tool, &arguments.to_string()])
            .env("LEAKED", "from the connection")
            .output()
            .unwrap();
        let value: Value =
            serde_json::from_slice(&output.stdout).unwrap_or_else(|_| panic!("{tool}: {output:?}"));
        if output.status.success() {
            Ok(value)
        } else {
            Err(format!(
                "{}: {}",
                field(&value, "error"),
                field(&value, "message")
            ))
        }
    }

    fn ask(&self, more: &Value) -> Result<String, String> {
        let mut arguments = json!({"grant": "garden", "reason": "It is time."});
        for (name, value) in more.as_object().unwrap() {
            arguments[name] = value.clone();
        }
        self.call(false, "request_command", &arguments)
            .map(|answer| field(&answer, "request").to_owned())
    }

    fn shell(&self, script: &str) -> String {
        self.ask(&json!({"program": "/usr/bin/bash", "words": ["-c", script]}))
            .unwrap()
    }

    fn statement(&self, name: &str) -> String {
        field(
            &self
                .call(true, "read_proposal", &json!({"change": name}))
                .unwrap(),
            "statement",
        )
        .to_owned()
    }

    fn sign(&self, key: &str, text: &str) -> String {
        hex(&openssl(
            &["dgst", "-sha256", "-sign", &self.path(key)],
            text.as_bytes(),
        ))
    }

    fn signed(
        &self,
        name: &str,
        decision: &str,
        statement: &str,
        key: &str,
        seconds: i64,
    ) -> Value {
        let until = clock::format_utc(clock::now() + seconds);
        let signature = self.sign(
            key,
            &format!("{statement}decision: {decision}\nuntil: {until}\n"),
        );
        json!({"change": name, "decision": decision, "until": until, "signature": signature})
    }

    fn decide(&self, name: &str, decision: &str) -> Result<Value, String> {
        let signed = self.signed(name, decision, &self.statement(name), "phone", 120);
        self.call(true, "decide_proposal", &signed)
    }

    /// With the key that works without a fingerprint.
    fn quick(&self, name: &str, decision: &str) -> Result<Value, String> {
        let key = self.public("quick");
        let mut signed = self.signed(name, decision, &self.statement(name), "quick", 120);
        signed["vouched"] = json!(self.sign(
            "phone",
            &format!("GoreeCloud Commander deny key 1\nkey: {key}\n")
        ));
        signed["deny_key"] = json!(key);
        self.call(true, "decide_proposal", &signed)
    }

    fn outcome(&self, name: &str) -> Value {
        self.call(true, "read_outcome", &json!({"change": name}))
            .unwrap()
    }

    fn until(&self, name: &str, state: &str) -> Value {
        let end = Instant::now() + Duration::from_secs(40);
        loop {
            let now = self.outcome(name);
            if field(&now, "state") == state {
                return now;
            }
            assert!(Instant::now() < end, "{now} never became {state}");
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    fn run(&self, script: &str) -> Value {
        let name = self.shell(script);
        assert_eq!(
            field(&self.decide(&name, "apply").unwrap(), "state"),
            "running"
        );
        self.until(&name, "finished")
    }

    fn has(&self, name: &str) -> bool {
        self.base.join(name).exists()
    }

    fn receipts(&self) -> String {
        receipts::verify(self.base.join("receipts").as_path()).unwrap();
        fs::read_to_string(self.base.join("receipts")).unwrap()
    }
}

fn refused(answer: Result<impl std::fmt::Debug, String>, with: &str) {
    let fault = answer.unwrap_err();
    assert!(fault.contains(with), "{fault}");
}

#[test]
fn an_approved_command_runs_once_and_reports_back() {
    let desk = Desk::new();
    let name = desk
        .ask(&json!({"program": "touch", "words": ["--", "tulip"], "folder": "beds"}))
        .unwrap();
    assert!(!desk.has("garden/beds/tulip"));
    assert_eq!(
        desk.call(true, "list_proposals", &json!({})).unwrap()["proposals"],
        json!([{"change": name}])
    );
    let signed = desk.signed(&name, "apply", &desk.statement(&name), "phone", 120);
    assert_eq!(
        field(
            &desk.call(true, "decide_proposal", &signed).unwrap(),
            "state"
        ),
        "running"
    );
    let end = desk.until(&name, "finished");
    assert_eq!(end["exit_code"], 0);
    assert!(desk.has("garden/beds/tulip"));
    fs::remove_file(desk.base.join("garden/beds/tulip")).unwrap();
    // The same approval again does nothing.
    refused(desk.call(true, "decide_proposal", &signed), "not waiting");
    std::thread::sleep(Duration::from_millis(500));
    assert!(!desk.has("garden/beds/tulip"));
    let log = desk.receipts();
    assert!(
        log.contains("signed by phone")
            && log.contains("\"command_ended\"")
            && log.contains("exit_0")
    );
}

#[test]
fn the_statement_holds_every_fact() {
    let desk = Desk::new();
    let name = desk
        .ask(&json!({"program": "touch", "words": ["--", "tulip"], "folder": "beds", "seconds": 9}))
        .unwrap();
    let text = desk.statement(&name);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], "GoreeCloud command approval 1");
    assert_eq!(lines[1], "change: r1");
    assert_eq!(lines[2].len(), "nonce: ".len() + 32);
    assert!(lines[3].starts_with("asked: 20"));
    let folder = format!("folder: {}", json!(desk.path("garden/beds")));
    assert_eq!(
        lines[4..],
        [
            "client: \"command line\"",
            "grant: \"garden\"",
            "device: \"Test device\"",
            "title: \"Plant something\"",
            "command: [\"/usr/bin/touch\",\"--\",\"tulip\"]",
            &folder,
            "place: \"Home / garden / beds\"",
            "can: \"make an empty file\"",
            "undo: \"Commander can’t undo this\"",
            "affects: -",
            "seconds: 9",
            "reason: \"It is time.\"",
            "care: no"
        ]
    );
}

#[test]
fn nothing_runs_without_the_right_signature() {
    let desk = Desk::new();
    let name = desk.shell("touch ran");
    let text = desk.statement(&name);
    let try_it = |signed: Value| desk.call(true, "decide_proposal", &signed);
    refused(
        try_it(desk.signed(&name, "apply", &text, "stranger", 120)),
        "signature",
    );
    refused(
        try_it(desk.signed(
            &name,
            "apply",
            &text.replace("touch ran", "touch run"),
            "phone",
            120,
        )),
        "signature",
    );
    refused(
        try_it(desk.signed(
            &name,
            "apply",
            &text.replace("command approval", "merge approval"),
            "phone",
            120,
        )),
        "signature",
    );
    refused(
        try_it(desk.signed(&name, "apply", &text, "phone", -1)),
        "too late",
    );
    refused(
        try_it(desk.signed(&name, "apply", &text, "phone", 900)),
        "too long",
    );
    let mut turned = desk.signed(&name, "discard", &text, "phone", 120);
    turned["decision"] = json!("apply");
    refused(try_it(turned), "signature");
    let mut damaged = desk.signed(&name, "apply", &text, "phone", 120);
    let mut bytes = unhex(field(&damaged, "signature")).unwrap();
    *bytes.last_mut().unwrap() ^= 1;
    damaged["signature"] = json!(hex(&bytes));
    refused(try_it(damaged), "signature");
    // The key for one tap can turn down, and never approve.
    refused(desk.quick(&name, "apply"), "signature");
    // A signature for one request is worth nothing for another.
    let other = desk.shell("touch ran");
    let mut moved = desk.signed(&name, "apply", &text, "phone", 120);
    moved["change"] = json!(other);
    refused(try_it(moved), "signature");
    assert_eq!(
        field(&desk.quick(&name, "discard").unwrap(), "state"),
        "discarded"
    );
    refused(
        desk.call(true, "read_proposal", &json!({"change": name})),
        "not waiting",
    );
    std::thread::sleep(Duration::from_millis(500));
    assert!(!desk.has("garden/ran"));
    // An AI client has no way to decide, and the phone has none to ask.
    refused(
        desk.call(false, "decide_proposal", &json!({})),
        "no such tool",
    );
    refused(
        desk.call(true, "request_command", &json!({})),
        "no such tool",
    );
}

#[test]
fn a_running_command_stops_with_one_tap() {
    let desk = Desk::new();
    // It ignores the polite signal, and leaves a helper that left its group.
    let name =
        desk.shell("trap '' TERM; setsid sleep 77.25 & echo ready; while :; do sleep 0.1; done");
    desk.decide(&name, "apply").unwrap();
    desk.until(&name, "running");
    let listed = desk.call(true, "list_proposals", &json!({})).unwrap();
    assert_eq!(
        (&listed["proposals"], &listed["running"]),
        (&json!([]), &json!([{"change": name}]))
    );
    refused(desk.decide(&name, "apply"), "not waiting");
    // A stranger's tap changes nothing.
    let signed = desk.signed(&name, "discard", &desk.statement(&name), "stranger", 120);
    refused(desk.call(true, "decide_proposal", &signed), "signature");
    assert_eq!(
        field(&desk.quick(&name, "discard").unwrap(), "state"),
        "stopping"
    );
    let end = desk.until(&name, "stopped");
    assert_eq!(
        (&end["exit_code"], field(&end, "ending")),
        (&Value::Null, "ready\n")
    );
    let gone = Instant::now() + Duration::from_secs(10);
    while Command::new("/usr/bin/pgrep")
        .args(["-xf", "sleep 77.25"])
        .output()
        .unwrap()
        .status
        .success()
    {
        assert!(Instant::now() < gone, "a helper is still there");
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// The desktop app stops a command with this file, and everything with `disabled`. See `owner.cpp`.
#[test]
fn the_desktop_app_can_stop_one_command_or_all() {
    let desk = Desk::new();
    let name = desk.shell("echo ready; sleep 30");
    desk.decide(&name, "apply").unwrap();
    desk.until(&name, "running");
    fs::write(desk.path(&format!("runs/{name}.stop")), "").unwrap();
    desk.until(&name, "stopped");
    let name = desk.shell("echo ready; sleep 30");
    desk.decide(&name, "apply").unwrap();
    desk.until(&name, "running");
    desk.policy(|policy| policy["disabled"] = json!(true));
    std::thread::sleep(Duration::from_secs(4));
    desk.policy(|policy| policy["disabled"] = json!(false));
    desk.until(&name, "access_ended");
}

#[test]
fn the_client_can_take_back_or_stop_only_in_its_grant() {
    let desk = Desk::new();
    let name = desk.shell("touch ran");
    refused(
        desk.call(
            false,
            "withdraw_command",
            &json!({"grant": "other", "request": name}),
        ),
        "no such request",
    );
    let done = desk
        .call(
            false,
            "withdraw_command",
            &json!({"grant": "garden", "request": name}),
        )
        .unwrap();
    assert_eq!(field(&done, "state"), "withdrawn");
    refused(
        desk.call(true, "read_proposal", &json!({"change": name})),
        "not waiting",
    );
    let name = desk.shell("sleep 60");
    desk.decide(&name, "apply").unwrap();
    desk.until(&name, "running");
    refused(
        desk.call(
            false,
            "withdraw_command",
            &json!({"grant": "other", "request": name}),
        ),
        "no such request",
    );
    desk.call(
        false,
        "withdraw_command",
        &json!({"grant": "garden", "request": name}),
    )
    .unwrap();
    desk.until(&name, "stopped");
}

#[test]
fn time_and_the_owner_end_a_command() {
    let desk = Desk::new();
    let name = desk
        .ask(&json!({"program": "/usr/bin/sleep", "words": ["60"], "seconds": 1}))
        .unwrap();
    desk.decide(&name, "apply").unwrap();
    desk.until(&name, "time_limit");
    for end in ["disabled", "gone"] {
        let name = desk.shell("sleep 60; touch late");
        desk.decide(&name, "apply").unwrap();
        desk.until(&name, "running");
        desk.policy(|policy| {
            if end == "disabled" {
                policy["disabled"] = json!(true)
            } else {
                policy["grants"] = json!([])
            }
        });
        std::thread::sleep(Duration::from_secs(3));
        desk.policy(|_| {});
        desk.until(&name, "access_ended");
    }
    assert!(!desk.has("garden/late"));
}

#[test]
fn a_change_of_the_policy_ends_what_waits() {
    let desk = Desk::new();
    let name = desk
        .ask(&json!({"program": "touch", "words": ["--", "tulip"]}))
        .unwrap();
    let signed = desk.signed(&name, "apply", &desk.statement(&name), "phone", 120);
    let changes: [fn(&mut Value); 8] = [
        |p| p["grants"][0]["commands"][0]["can"] = json!("do more"),
        |p| p["grants"][0]["commands"][0]["title"] = json!("Water something"),
        |p| p["grants"][0]["commands"][0]["care"] = json!(true),
        |p| p["grants"][0]["commands"][0]["undo"] = json!("Never"),
        |p| p["grants"][0]["place"] = json!("Another place"),
        |p| p["device_label"] = json!("Another device"),
        |p| {
            p["grants"][0]["folder"] = json!(p["grants"][0]["folder"]
                .as_str()
                .unwrap()
                .replace("garden", "elsewhere"))
        },
        |p| p["grants"][0]["expires_at"] = json!("2026-01-01T00:00:00Z"),
    ];
    for change in changes {
        desk.policy(change);
        assert!(desk.call(true, "decide_proposal", &signed).is_err());
        let listed = desk.call(true, "list_proposals", &json!({})).unwrap();
        assert_eq!(listed["proposals"], json!([]));
    }
    desk.policy(|policy| policy["approvers"] = json!([]));
    refused(desk.call(true, "decide_proposal", &signed), "phone");
    desk.policy(|policy| policy["disabled"] = json!(true));
    refused(desk.call(true, "decide_proposal", &signed), "stopped all");
    desk.policy(|_| {});
    desk.call(true, "decide_proposal", &signed).unwrap();
    desk.until(&name, "finished");
}

#[test]
fn a_moved_folder_or_an_old_request_does_not_run() {
    let desk = Desk::new();
    let name = desk
        .ask(&json!({"program": "touch", "words": ["--", "tulip"], "folder": "beds"}))
        .unwrap();
    let signed = desk.signed(&name, "apply", &desk.statement(&name), "phone", 120);
    fs::rename(desk.base.join("garden/beds"), desk.base.join("garden/old")).unwrap();
    std::os::unix::fs::symlink(desk.base.join("elsewhere"), desk.base.join("garden/beds")).unwrap();
    refused(desk.call(true, "decide_proposal", &signed), "outside");
    fs::remove_file(desk.base.join("garden/beds")).unwrap();
    fs::rename(desk.base.join("garden/old"), desk.base.join("garden/beds")).unwrap();
    let file = desk.base.join(format!("runs/{name}.json"));
    let mut record: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    record["asked"] = json!(clock::format_utc(clock::now() - 3_700));
    fs::write(&file, record.to_string()).unwrap();
    refused(desk.decide_with(&signed), "too old");
    assert_eq!(
        desk.call(false, "list_requests", &json!({})).unwrap()["requests"][0]["state"],
        "lapsed"
    );
    assert!(!desk.has("elsewhere/tulip") && !desk.has("garden/beds/tulip"));
}

impl Desk {
    fn decide_with(&self, signed: &Value) -> Result<Value, String> {
        self.call(true, "decide_proposal", signed)
    }

    fn care(&self, more: &Value) -> bool {
        self.statement(&self.ask(more).unwrap())
            .ends_with("care: yes\n")
    }
}

#[test]
fn unusual_commands_need_a_second_look() {
    let desk = Desk::new();
    let touch = |word: &str| json!({"program": "touch", "words": ["--", word]});
    for word in ["tulip", "feat/clearer-notes", "v1.2", "a_b@c"] {
        assert!(!desk.care(&touch(word)), "{word}");
        desk.quick(&format!("r{}", desk.count()), "discard")
            .unwrap();
    }
    for word in [
        "tree",
        "--force",
        "+main",
        ":main",
        "a b",
        "../x",
        "$(x)",
        "tülip",
        "",
        "a\nb",
        &"x".repeat(301),
    ] {
        assert!(desk.care(&touch(word)), "{word}");
        desk.quick(&format!("r{}", desk.count()), "discard")
            .unwrap();
    }
    // The most exact entry of the owner's list counts.
    let text = desk.statement(&desk.ask(&touch("tree")).unwrap());
    assert!(
        text.contains("title: \"Plant a tree\"\n")
            && text.contains("undo: \"You can dig it out\"\naffects: \"The view\"\n"),
        "{text}"
    );
    let text = desk.statement(&desk.shell("true"));
    assert!(text.ends_with("care: yes\n"), "{text}");
    assert!(
        text.contains("title: \"Run a program\"\n")
            && text.contains("can: \"do anything your account can do on this device\"\n")
    );
}

impl Desk {
    fn count(&self) -> usize {
        self.call(false, "list_requests", &json!({})).unwrap()["requests"]
            .as_array()
            .unwrap()
            .len()
    }
}

#[test]
fn what_cannot_be_shown_or_trusted_is_refused() {
    let desk = Desk::new();
    for word in [
        "a\u{202e}b",
        "a\u{200b}",
        "\u{1b}[2J",
        "a\rb",
        "a\0b",
        "\u{e0041}",
        "a\u{ad}",
    ] {
        refused(
            desk.ask(&json!({"program": "touch", "words": ["--", word]})),
            "could not see",
        );
    }
    for reason in ["", " x", "two\nlines", "hid\u{200b}den", &"y".repeat(301)] {
        refused(
            desk.ask(&json!({"program": "touch", "words": ["--", "a"], "reason": reason})),
            "reason",
        );
    }
    refused(
        desk.ask(&json!({"program": "touch", "words": ["--", "x".repeat(9_000)]})),
        "too long",
    );
    refused(
        desk.ask(&json!({"program": "touch", "words": ["--", "a"], "seconds": 3_601})),
        "seconds",
    );
    refused(
        desk.ask(&json!({"program": "bash", "words": ["-c", "true"]})),
        "full path",
    );
    refused(
        desk.ask(&json!({"program": "/usr/bin/../bin/bash"})),
        "full path",
    );
    refused(
        desk.ask(&json!({"program": "/usr/bin/does-not-exist"})),
        "does not exist",
    );
    refused(
        desk.ask(&json!({"program": "/etc/hostname"})),
        "not a program",
    );
    let tool = desk.base.join("tool");
    fs::write(&tool, "#!/bin/sh\n").unwrap();
    fs::set_permissions(&tool, fs::Permissions::from_mode(0o777)).unwrap();
    refused(
        desk.ask(&json!({"program": tool.to_str().unwrap()})),
        "another account",
    );
    for folder in ["..", "beds/../..", "/usr"] {
        refused(
            desk.ask(&json!({"program": "touch", "words": ["--", "a"], "folder": folder})),
            "outside",
        );
    }
    std::os::unix::fs::symlink("/usr", desk.base.join("garden/link")).unwrap();
    refused(
        desk.ask(&json!({"program": "touch", "words": ["--", "a"], "folder": "link"})),
        "outside",
    );
    desk.policy(|policy| policy["grants"][0]["anything"] = json!(false));
    refused(
        desk.ask(&json!({"program": "/usr/bin/bash", "words": ["-c", "true"]})),
        "did not allow",
    );
    refused(
        desk.ask(&json!({"program": "touch", "words": ["tulip"]})),
        "did not allow",
    );
    refused(
        desk.ask(&json!({"grant": "other", "program": "touch"})),
        "did not allow",
    );
    assert_eq!(desk.count(), 0);
}

#[test]
fn words_and_surroundings_arrive_exactly() {
    let desk = Desk::new();
    let name = desk
        .ask(&json!({"program": "/usr/bin/printf", "words": ["[%s]", "a b", "$HOME", "*", "\"q\"", "é", "x\ny"]}))
        .unwrap();
    desk.decide(&name, "apply").unwrap();
    assert_eq!(
        field(&desk.until(&name, "finished"), "ending"),
        "[a b][$HOME][*][\"q\"][é][x\ny]"
    );
    let seen =
        desk.run("env; id -un; pwd; grep NoNewPrivs /proc/self/status; cat; ls /proc/self/fd");
    let text = field(&seen, "ending");
    assert!(
        text.contains("SEASON=winter\n")
            && text.contains("NoNewPrivs:\t1")
            && text.contains(&desk.path("garden")),
        "{text}"
    );
    assert!(!text.contains("LEAKED"), "{text}");
    // systemd tells the unit about itself. A command has no use for that.
    assert!(!text.contains("INVOCATION_ID"), "{text}");
    assert!(text.ends_with("0\n1\n2\n3\n"), "{text}");
}

#[test]
fn a_failure_is_told_as_it_is() {
    let desk = Desk::new();
    let end = desk.run("echo out; echo trouble >&2; exit 3");
    assert_eq!(
        (&end["exit_code"], field(&end, "ending")),
        (&json!(3), "out\ntrouble\n")
    );
    let end = desk.run("kill -9 $$");
    assert_eq!(
        (&end["exit_code"], field(&end, "note")),
        (&Value::Null, "Something else ended it.")
    );
    // A helper in the background does not keep it open.
    let began = Instant::now();
    desk.run("sleep 60 & echo done");
    assert!(began.elapsed() < Duration::from_secs(20));
}

#[test]
fn a_lot_of_output_keeps_its_start_and_end() {
    let desk = Desk::new();
    let name = desk.shell("echo first; head -c 9000000 /dev/zero | tr '\\0' x; echo; echo last");
    desk.decide(&name, "apply").unwrap();
    let end = desk.until(&name, "finished");
    assert!(field(&end, "ending").ends_with("x\nlast\n") && end["cut"] == json!(true));
    let page = desk
        .call(false, "read_command_output", &json!({"request": name}))
        .unwrap();
    assert!(field(&page, "text").starts_with("first\nxxx") && page["more_ready"] == json!(true));
    let size = fs::metadata(desk.base.join(format!("runs/{name}.out")))
        .unwrap()
        .len();
    assert!((4_194_304..4_400_000).contains(&size), "{size}");
    let last = desk
        .call(
            false,
            "read_command_output",
            &json!({"request": name, "offset": size - 5}),
        )
        .unwrap();
    assert_eq!(
        (field(&last, "text"), &last["more_ready"]),
        ("last\n", &json!(false))
    );
}

#[test]
fn a_restart_in_the_middle_is_noticed() {
    let desk = Desk::new();
    let name = desk.shell("sleep 60");
    desk.decide(&name, "apply").unwrap();
    desk.until(&name, "running");
    let nonce: Value =
        serde_json::from_slice(&fs::read(desk.base.join(format!("runs/{name}.json"))).unwrap())
            .unwrap();
    let unit = format!("gc-run-{name}-{}.service", &field(&nonce, "nonce")[..12]);
    assert!(Command::new("/usr/bin/systemctl")
        .args(["--user", "kill", "--signal=KILL", &unit])
        .status()
        .unwrap()
        .success());
    let end = desk.until(&name, "failed");
    assert!(field(&end, "note").contains("without a result"));
    refused(
        desk.call(
            true,
            "decide_proposal",
            &desk.signed(&name, "apply", "x", "phone", 60),
        ),
        "not waiting",
    );
}

#[test]
fn only_so_many_wait_or_run() {
    let desk = Desk::new();
    let names: Vec<String> = (0..10).map(|_| desk.shell("sleep 60")).collect();
    refused(
        desk.ask(&json!({"program": "touch", "words": ["--", "a"]})),
        "Too many",
    );
    for name in &names[..4] {
        desk.decide(name, "apply").unwrap();
    }
    refused(desk.decide(&names[4], "apply"), "running already");
    for name in &names[..4] {
        desk.until(name, "running");
        desk.quick(name, "discard").unwrap();
    }
    for name in &names[..4] {
        desk.until(name, "stopped");
    }
    desk.decide(&names[4], "apply").unwrap();
    desk.until(&names[4], "running");
    desk.quick(&names[4], "discard").unwrap();
    desk.until(&names[4], "stopped");
}

#[test]
fn an_approval_that_arrives_twice_at_once_runs_once() {
    let desk = Desk::new();
    let name = desk.shell("echo x >> count; sleep 0.3");
    let signed = desk.signed(&name, "apply", &desk.statement(&name), "phone", 120);
    let good = std::thread::scope(|scope| {
        let all: Vec<_> = (0..8)
            .map(|_| scope.spawn(|| desk.call(true, "decide_proposal", &signed).is_ok()))
            .collect();
        all.into_iter()
            .filter(|_| true)
            .map(|one| usize::from(one.join().unwrap()))
            .sum::<usize>()
    });
    assert_eq!(good, 1);
    desk.until(&name, "finished");
    assert_eq!(
        fs::read_to_string(desk.base.join("garden/count")).unwrap(),
        "x\n"
    );
    desk.receipts();
}

#[test]
fn a_bad_policy_opens_nothing() {
    let desk = Desk::new();
    let bad: [fn(&mut Value); 12] = [
        |p| p["schema"] = json!(2),
        |p| p["extra"] = json!(1),
        |p| p["device_label"] = json!(""),
        |p| p["grants"][0]["folder"] = json!("garden"),
        |p| p["grants"][0]["folder"] = json!("/"),
        |p| p["grants"][0]["place"] = json!("hid\u{200b}den"),
        |p| p["grants"][0]["commands"][0]["program"] = json!("touch"),
        |p| p["grants"][0]["commands"][0]["title"] = json!("x".repeat(49)),
        |p| p["grants"][0]["environment"] = json!({"LD_PRELOAD": "x"}),
        |p| p["grants"][0]["environment"] = json!({"PATH": "x"}),
        |p| p["grants"][0]["expires_at"] = json!("2099-01-01T00:00:00Z"),
        |p| p["grants"] = json!([p["grants"][0], p["grants"][0]]),
    ];
    for change in bad {
        desk.policy(change);
        refused(desk.call(false, "command_access", &json!({})), "No access");
    }
    desk.policy(|_| {});
    let shown = desk.call(false, "command_access", &json!({})).unwrap();
    assert_eq!(
        shown["grants"][0]["commands"][0]["title"],
        "Plant something"
    );
}
