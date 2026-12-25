//! Approves made-up changes with keys and signatures made by OpenSSL, which
//! stands in for the phone.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

use gc_commander::changes::digest;
use gc_commander::receipts::{hex, unhex};
use gc_commander::{clock, receipts};
use serde_json::{json, Value};

static NEXT: AtomicU32 = AtomicU32::new(0);

struct Device {
    base: PathBuf,
}

impl Drop for Device {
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

impl Device {
    fn new() -> Self {
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let base = fs::canonicalize(env!("CARGO_TARGET_TMPDIR"))
            .unwrap()
            .join(format!("gcp-{}-{number}", std::process::id()));
        fs::create_dir_all(base.join("shared/box")).unwrap();
        fs::write(base.join("shared/plan.txt"), "one\ntwo\n").unwrap();
        fs::write(base.join("shared/box/a.txt"), "a\n").unwrap();
        let device = Self { base };
        for name in ["phone", "tablet", "quick"] {
            openssl(
                &[
                    "genpkey",
                    "-algorithm",
                    "EC",
                    "-pkeyopt",
                    "ec_paramgen_curve:P-256",
                    "-out",
                    &device.path(name),
                ],
                b"",
            );
        }
        device.policy(|_| {});
        device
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
        let mut policy = json!({"schema": 1, "device_label": "Test device",
            "approvers": [{"name": "phone", "key": self.public("phone")}],
            "grants": [{"id": "shared", "root": self.base.join("shared"), "capabilities": ["list", "read", "write", "remove"],
                "expires_at": clock::format_utc(clock::now() + 3_600)}]});
        change(&mut policy);
        let path = self.base.join("policy.json");
        let _ = fs::remove_file(&path);
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
            .unwrap();
        file.write_all(policy.to_string().as_bytes()).unwrap();
    }

    fn command(&self, action: &str, approver: bool) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_gc-commander"));
        command.arg(action);
        for (option, name) in [
            ("--policy", "policy.json"),
            ("--receipts", "receipts.jsonl"),
            ("--changes", "undo"),
        ] {
            command.arg(option).arg(self.base.join(name));
        }
        if approver {
            command.args(["--as", "approver"]);
        }
        command.env_clear();
        command
    }

    fn call(&self, approver: bool, tool: &str, arguments: &Value) -> (bool, Value) {
        let output = self
            .command("call", approver)
            .args([tool, &arguments.to_string()])
            .output()
            .unwrap();
        (
            output.status.success(),
            serde_json::from_slice(&output.stdout).unwrap_or(Value::Null),
        )
    }

    /// The AI client asks for something. Returns the change id.
    fn ask(&self, tool: &str, mut arguments: Value) -> String {
        arguments["grant"] = json!("shared");
        let (good, answer) = self.call(false, tool, &arguments);
        assert!(good && answer["state"] == "proposed", "{answer}");
        answer["change"].as_str().unwrap().to_owned()
    }

    fn phone(&self, tool: &str, arguments: Value) -> Value {
        let (good, answer) = self.call(true, tool, &arguments);
        assert!(good, "{answer}");
        answer
    }

    fn statement(&self, change: &str) -> String {
        self.phone("read_proposal", json!({"change": change}))["statement"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    /// What the phone sends after the owner unlocked its key.
    fn signed(&self, key: &str, change: &str, decision: &str, seconds: i64) -> Value {
        let until = clock::format_utc(clock::now() + seconds);
        let text = format!(
            "{}decision: {decision}\nuntil: {until}\n",
            self.statement(change)
        );
        let signature = openssl(
            &["dgst", "-sha256", "-sign", &self.path(key)],
            text.as_bytes(),
        );
        json!({"change": change, "decision": decision, "until": until, "signature": hex(&signature)})
    }

    fn refused(&self, arguments: &Value, code: &str) {
        let (good, answer) = self.call(true, "decide_proposal", arguments);
        assert!(!good, "expected a refusal, got {answer}");
        assert_eq!(answer["error"], code, "{answer}");
    }

    fn text(&self, name: &str) -> String {
        fs::read_to_string(self.base.join("shared").join(name)).unwrap()
    }

    fn edit(&self) -> String {
        self.ask("edit_file", json!({"path": "plan.txt", "sha256": digest(self.text("plan.txt").as_bytes()), "edits": [{"old": "two", "new": "2"}]}))
    }
}

#[test]
fn a_signed_approval_makes_exactly_that_change() {
    let device = Device::new();
    let change = device.edit();
    let list = device.phone("list_proposals", json!({}));
    assert_eq!(list["device"], "Test device");
    assert_eq!(
        (
            &list["proposals"][0]["change"],
            &list["proposals"][0]["kind"]
        ),
        (&json!(change), &json!("edit"))
    );
    let statement = device.statement(&change);
    let lines: Vec<&str> = statement.lines().collect();
    assert_eq!(lines[0], "GoreeCloud Commander approval 1");
    let expected = [
        "grant: \"shared\"".to_owned(),
        "action: edit".into(),
        "item: file".into(),
        "path: \"plan.txt\"".into(),
        "to: -".into(),
        format!("before: {}", digest(b"one\ntwo\n")),
        format!("after: {}", digest(b"one\n2\n")),
        "program: no".into(),
    ];
    assert_eq!(lines[5..], expected);
    let after = device.phone("read_proposal", json!({"change": change, "part": "after"}));
    assert_eq!(unhex(after["hex"].as_str().unwrap()).unwrap(), b"one\n2\n");
    assert_eq!(device.text("plan.txt"), "one\ntwo\n");

    let answer = device.phone(
        "decide_proposal",
        device.signed("phone", &change, "apply", 60),
    );
    assert_eq!(answer["state"], "applied");
    assert_eq!(device.text("plan.txt"), "one\n2\n");
    assert_eq!(
        device.phone("list_proposals", json!({}))["proposals"],
        json!([])
    );
    let log = fs::read_to_string(device.base.join("receipts.jsonl")).unwrap();
    assert!(
        log.contains("e1: apply, signed by phone") && log.contains("approver phone"),
        "{log}"
    );
    assert!(receipts::verify(&device.base.join("receipts.jsonl")).is_ok());
}

#[test]
fn turning_a_change_down_leaves_everything_as_it_was() {
    let device = Device::new();
    let change = device.edit();
    assert_eq!(
        device.phone(
            "decide_proposal",
            device.signed("phone", &change, "discard", 60)
        )["state"],
        "discarded"
    );
    device.refused(&json!({"change": change, "decision": "apply", "until": "2026-01-01T00:00:00Z", "signature": ""}), "invalid_request");
    assert_eq!(device.text("plan.txt"), "one\ntwo\n");
}

#[test]
fn only_the_right_signature_counts() {
    let device = Device::new();
    let change = device.edit();
    let other = device.ask("create_folder", json!({"path": "new"}));
    let good = device.signed("phone", &change, "apply", 60);
    device.refused(&device.signed("tablet", &change, "apply", 60), "denied");
    device.refused(&device.signed("phone", &change, "apply", -1), "denied");
    device.refused(&device.signed("phone", &change, "apply", 400), "denied");
    for (field, value) in [
        ("change", json!(other)),
        ("until", json!(clock::format_utc(clock::now() + 90))),
        ("signature", json!("")),
        ("signature", json!("zz")),
        (
            "signature",
            json!(good["signature"].as_str().unwrap().to_uppercase()),
        ),
    ] {
        let mut bad = good.clone();
        bad[field] = value;
        device.refused(&bad, "denied");
    }
    // A decision to turn down cannot be passed off as an approval.
    let mut turned = device.signed("phone", &change, "discard", 60);
    turned["decision"] = json!("apply");
    device.refused(&turned, "denied");
    let mut bytes = unhex(good["signature"].as_str().unwrap()).unwrap();
    for index in 0..bytes.len() {
        bytes[index] ^= 1;
        let mut bad = good.clone();
        bad["signature"] = json!(hex(&bytes));
        if index % 9 == 0 {
            device.refused(&bad, "denied");
        }
        bytes[index] ^= 1;
    }
    assert_eq!(device.text("plan.txt"), "one\ntwo\n");
    device.phone("decide_proposal", good.clone());
    // The same approval again, also after the change was undone.
    device.refused(&good, "invalid_request");
    assert!(device
        .command("undo", false)
        .arg(&change)
        .output()
        .unwrap()
        .status
        .success());
    device.refused(&good, "invalid_request");
    assert_eq!(device.text("plan.txt"), "one\ntwo\n");
}

/// The approver's signature for a second key.
fn vouched(device: &Device, by: &str, key: &str) -> String {
    let text = format!("GoreeCloud Commander deny key 1\nkey: {key}\n");
    hex(&openssl(
        &["dgst", "-sha256", "-sign", &device.path(by)],
        text.as_bytes(),
    ))
}

#[test]
fn a_vouched_key_can_only_turn_down() {
    let device = Device::new();
    let change = device.edit();
    let quick = device.public("quick");
    let with = |mut decision: Value, key: &str, by: &str| {
        decision["deny_key"] = json!(key);
        decision["vouched"] = json!(vouched(&device, by, key));
        decision
    };
    let answer = device.phone("read_proposal", json!({"change": change}));
    assert_eq!(answer["deny_keys"], true);

    // It never makes a change happen, whoever signs and however it is sent.
    for signer in ["quick", "phone"] {
        let apply = device.signed(signer, &change, "apply", 60);
        device.refused(&with(apply, &quick, "phone"), "denied");
    }
    device.refused(&device.signed("quick", &change, "apply", 60), "denied");
    let mut turned = with(
        device.signed("quick", &change, "discard", 60),
        &quick,
        "phone",
    );
    turned["decision"] = json!("apply");
    device.refused(&turned, "denied");

    // Only a key that this approver vouched for counts, and only with both parts.
    let down = device.signed("quick", &change, "discard", 60);
    device.refused(&down, "denied");
    device.refused(&with(down.clone(), &quick, "tablet"), "denied");
    device.refused(&with(down.clone(), &quick, "quick"), "denied");
    device.refused(
        &with(down.clone(), &device.public("tablet"), "phone"),
        "denied",
    );
    let good = with(down, &quick, "phone");
    for part in ["deny_key", "vouched"] {
        let mut half = good.clone();
        half.as_object_mut().unwrap().remove(part);
        device.refused(&half, "denied");
    }
    let mut other = good.clone();
    other["vouched"] = json!(vouched(&device, "phone", &device.public("tablet")));
    device.refused(&other, "denied");
    // A signature for a decision does not vouch for a key.
    let mut borrowed = good.clone();
    borrowed["vouched"] = device.signed("phone", &change, "discard", 60)["signature"].clone();
    device.refused(&borrowed, "denied");
    let late = device.signed("quick", &change, "discard", -1);
    device.refused(&with(late, &quick, "phone"), "denied");
    // Taking the approver out ends its second key as well.
    let approvers = json!([{"name": "tablet", "key": device.public("tablet")}]);
    device.policy(|policy| policy["approvers"] = approvers);
    device.refused(&good, "denied");
    device.policy(|_| {});

    assert_eq!(
        device.phone("decide_proposal", good.clone())["state"],
        "discarded"
    );
    device.refused(&good, "invalid_request");
    assert_eq!(device.text("plan.txt"), "one\ntwo\n");
    let log = fs::read_to_string(device.base.join("receipts.jsonl")).unwrap();
    assert!(
        log.contains("e1: discard, signed by phone with its deny key"),
        "{log}"
    );
}

#[test]
fn an_approval_is_tied_to_what_was_shown() {
    let device = Device::new();
    let change = device.edit();
    let good = device.signed("phone", &change, "apply", 60);
    // Someone swaps the proposal for another one after the owner looked.
    let file = device.base.join("undo/e1/change.json");
    let before = fs::read_to_string(&file).unwrap();
    for (old, new) in [
        ("plan.txt", "box/a.txt"),
        ("\"executable\":false", "\"executable\":true"),
    ] {
        let changed = before.replacen(old, new, 1);
        assert_ne!(changed, before);
        fs::write(&file, &changed).unwrap();
        if old == "plan.txt" {
            device.refused(&good, "denied");
        }
    }
    fs::write(&file, &before).unwrap();
    let blob = device.base.join("undo/e1/after");
    fs::write(&blob, "swapped\n").unwrap();
    device.refused(&good, "unavailable");
    fs::write(&blob, "one\n2\n").unwrap();
    // The file itself changed after the owner looked.
    fs::write(device.base.join("shared/plan.txt"), "newer\n").unwrap();
    device.refused(&good, "changed_meanwhile");
    assert_eq!(device.text("plan.txt"), "newer\n");
}

#[test]
fn every_kind_of_change_can_be_approved() {
    let device = Device::new();
    let folder = device.ask("create_folder", json!({"path": "new"}));
    assert!(device.statement(&folder).contains(
        "action: create folder\nitem: folder\npath: \"new\"\nto: -\nbefore: -\nafter: -\n"
    ));
    let moved = device.ask(
        "move_item",
        json!({"path": "plan.txt", "to": "box/plan.txt"}),
    );
    assert!(device
        .statement(&moved)
        .contains("action: move\nitem: file\npath: \"plan.txt\"\nto: \"box/plan.txt\"\n"));
    for change in [&folder, &moved] {
        device.phone(
            "decide_proposal",
            device.signed("phone", change, "apply", 60),
        );
    }
    assert!(
        device.base.join("shared/new").is_dir() && device.base.join("shared/box/plan.txt").exists()
    );
    let (_, preview) = device.call(
        false,
        "remove_item",
        &json!({"grant": "shared", "path": "box", "preview": true}),
    );
    let removed = device.ask(
        "remove_item",
        json!({"path": "box", "sha256": preview["sha256"]}),
    );
    let listing = device.phone(
        "read_proposal",
        json!({"change": removed, "part": "before"}),
    );
    let listing = unhex(listing["hex"].as_str().unwrap()).unwrap();
    assert!(String::from_utf8_lossy(&listing).contains("\"plan.txt\": file, 8 bytes"));
    assert!(device.statement(&removed).contains(&format!(
        "action: remove\nitem: folder\npath: \"box\"\nto: -\nbefore: {}\n",
        digest(&listing)
    )));
    device.phone(
        "decide_proposal",
        device.signed("phone", &removed, "apply", 60),
    );
    assert!(!device.base.join("shared/box").exists());
}

#[test]
fn large_contents_come_in_pieces_that_match() {
    let device = Device::new();
    let text: String = (0..60_000).map(|n| format!("line {n}\n")).collect();
    let change = {
        let mut child = device
            .command("call", false)
            .args(["write_file", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let ask = json!({"grant": "shared", "path": "long.txt", "text": text});
        child
            .stdin
            .take()
            .unwrap()
            .write_all(ask.to_string().as_bytes())
            .unwrap();
        let answer: Value =
            serde_json::from_slice(&child.wait_with_output().unwrap().stdout).unwrap();
        answer["change"].as_str().unwrap().to_owned()
    };
    let mut whole = Vec::new();
    let mut offset = json!(0);
    let mut pieces = 0;
    while !offset.is_null() {
        let piece = device.phone(
            "read_proposal",
            json!({"change": change, "part": "after", "offset": offset}),
        );
        whole.extend(unhex(piece["hex"].as_str().unwrap()).unwrap());
        offset = piece["next_offset"].clone();
        pieces += 1;
    }
    assert_eq!((pieces, whole.as_slice()), (3, text.as_bytes()));
    assert!(device
        .statement(&change)
        .contains(&format!("after: {}", digest(&whole))));
}

#[test]
fn names_cannot_forge_another_line() {
    let device = Device::new();
    fs::write(device.base.join("shared/x\nbefore: -"), "x").unwrap();
    let change = device.ask("move_item", json!({"path": "box", "to": "y\" to: \"z"}));
    let statement = device.statement(&change);
    assert!(
        statement.contains("to: \"y\\\" to: \\\"z\"\n"),
        "{statement}"
    );
    assert_eq!(statement.lines().count(), 13);
    let (good, _) = device.call(
        false,
        "move_item",
        &json!({"grant": "shared", "path": "x\nbefore: -", "to": "z"}),
    );
    assert!(!good, "names with control characters are refused");
}

#[test]
fn the_two_roles_share_no_tools() {
    let device = Device::new();
    device.edit();
    for tool in gc_commander::changes::approval::NAMES {
        assert!(
            !device.call(false, tool, &json!({"change": "e1"})).0,
            "{tool}"
        );
    }
    for tool in [
        "read_file",
        "write_file",
        "undo_change",
        "list_changes",
        "commander_access",
        "start_command",
    ] {
        assert!(
            !device
                .call(true, tool, &json!({"grant": "shared", "path": "plan.txt"}))
                .0,
            "{tool}"
        );
    }
    let request = |method: &str, params: Value| {
        let mut params = params;
        params["_meta"] = json!({"io.modelcontextprotocol/protocolVersion": "2026-07-28", "io.modelcontextprotocol/clientCapabilities": {}});
        json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).to_string() + "\n"
    };
    for (approver, count) in [(true, 3), (false, 19)] {
        let mut child = device
            .command("serve", approver)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let wrong = if approver {
            "read_file"
        } else {
            "list_proposals"
        };
        let input = request("tools/list", json!({}))
            + &request("tools/call", json!({"name": wrong, "arguments": {}}));
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let output = String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap();
        let answers: Vec<Value> = output
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(
            answers[0]["result"]["tools"].as_array().unwrap().len(),
            count
        );
        assert_eq!(answers[1]["error"]["message"], "Unknown tool");
    }
    for action in ["changes", "apply"] {
        assert_eq!(
            device
                .command(action, true)
                .arg("e1")
                .output()
                .unwrap()
                .status
                .code(),
            Some(64)
        );
    }
}

#[test]
fn approval_ends_with_the_owners_permission() {
    let device = Device::new();
    let change = device.edit();
    let (_, preview) = device.call(
        false,
        "remove_item",
        &json!({"grant": "shared", "path": "box", "preview": true}),
    );
    let removal = device.ask(
        "remove_item",
        json!({"path": "box", "sha256": preview["sha256"]}),
    );
    let (edit, remove) = (
        device.signed("phone", &change, "apply", 200),
        device.signed("phone", &removal, "apply", 200),
    );
    device.policy(|policy| policy["grants"][0]["capabilities"] = json!(["read", "write"]));
    device.refused(&remove, "denied");
    assert_eq!(
        device.phone("list_proposals", json!({}))["proposals"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let ways: [fn(&mut Value); 4] = [
        |policy| policy["disabled"] = json!(true),
        |policy| policy["approvers"] = json!([]),
        |policy| policy["grants"] = json!([]),
        |policy| policy["grants"][0]["expires_at"] = json!("2026-01-01T00:00:00Z"),
    ];
    for way in ways {
        device.policy(way);
        device.refused(&edit, "denied");
    }
    device.policy(|policy| policy["approvers"][0]["key"] = json!(device.public("tablet")));
    device.refused(&edit, "denied");
    assert_eq!(device.text("plan.txt"), "one\ntwo\n");
}

#[test]
fn unusable_keys_grant_nothing() {
    let device = Device::new();
    let good = device.public("phone");
    openssl(
        &[
            "genpkey",
            "-algorithm",
            "EC",
            "-pkeyopt",
            "ec_paramgen_curve:P-384",
            "-out",
            &device.path("other"),
        ],
        b"",
    );
    let other = device.public("other");
    for approvers in [
        json!([{"name": "phone", "key": ""}]),
        json!([{"name": "phone", "key": good.to_uppercase()}]),
        json!([{"name": "phone", "key": &good[..good.len() - 2]}]),
        json!([{"name": "phone", "key": format!("{good}00")}]),
        json!([{"name": "phone", "key": other}]),
        // The same length, but labeled as another kind of key.
        json!([{"name": "phone", "key": good.replacen("3d030107", "3d030106", 1)}]),
        json!([{"name": "My Phone", "key": good}]),
        json!([{"name": "phone", "key": good}, {"name": "phone", "key": device.public("tablet")}]),
        json!([{"name": "phone", "key": good}, {"name": "tablet", "key": good}]),
    ] {
        device.policy(|policy| policy["approvers"] = approvers.clone());
        let (good, answer) = device.call(false, "commander_access", &json!({}));
        assert!(
            !good && answer["error"] == "denied",
            "{approvers}: {answer}"
        );
    }
}

#[test]
fn older_proposals_wait_for_the_device_itself() {
    let device = Device::new();
    let change = device.edit();
    let file = device.base.join("undo/e1/change.json");
    let mut record: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    assert_eq!(record["nonce"].as_str().unwrap().len(), 32);
    record.as_object_mut().unwrap().remove("nonce");
    fs::write(&file, record.to_string()).unwrap();
    assert_eq!(
        device.phone("list_proposals", json!({}))["proposals"],
        json!([])
    );
    assert!(
        !device
            .call(true, "read_proposal", &json!({"change": change}))
            .0
    );
    assert!(device
        .command("apply", false)
        .arg(&change)
        .output()
        .unwrap()
        .status
        .success());
}

#[test]
fn nothing_is_approved_without_a_receipt() {
    let device = Device::new();
    let change = device.edit();
    let good = device.signed("phone", &change, "apply", 60);
    fs::remove_file(device.base.join("receipts.jsonl")).unwrap();
    fs::create_dir(device.base.join("receipts.jsonl")).unwrap();
    device.refused(&good, "unavailable");
    assert_eq!(device.text("plan.txt"), "one\ntwo\n");
}
