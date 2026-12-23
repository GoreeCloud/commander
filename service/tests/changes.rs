//! Changes made-up files with the real program, beside other programs.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::io::Write;
use std::os::unix::fs::{symlink, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

use gc_commander::changes::digest;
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

impl Device {
    fn new(mode: Option<&str>) -> Self {
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let base = fs::canonicalize(std::env::temp_dir())
            .unwrap()
            .join(format!("gce-{}-{number}", std::process::id()));
        fs::create_dir_all(base.join("shared/notes")).unwrap();
        fs::write(base.join("outside.txt"), "outside\n").unwrap();
        fs::write(base.join("shared/plan.txt"), "one\ntwo\nthree\n").unwrap();
        let device = Self { base };
        let mut policy = device.default_policy();
        if let Some(mode) = mode {
            policy["grants"][0]["changes"] = json!(mode);
        }
        device.policy(&policy);
        device
    }

    fn default_policy(&self) -> Value {
        json!({"schema": 1, "device_label": "Test device", "grants": [{
            "id": "shared", "root": self.base.join("shared"), "capabilities": ["list", "read", "write"],
            "expires_at": clock::format_utc(clock::now() + 3_600)}]})
    }

    fn policy(&self, policy: &Value) {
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

    fn file(&self, name: &str) -> PathBuf {
        self.base.join("shared").join(name)
    }

    fn text(&self, name: &str) -> String {
        fs::read_to_string(self.file(name)).unwrap()
    }

    fn command(&self, action: &str) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_gc-commander"));
        command.arg(action);
        for (option, name) in [
            ("--policy", "policy.json"),
            ("--receipts", "receipts.jsonl"),
            ("--changes", "undo"),
        ] {
            command.arg(option).arg(self.base.join(name));
        }
        command.env_clear();
        command
    }

    fn owner(&self, action: &str, words: &[&str]) -> Output {
        self.command(action).args(words).output().unwrap()
    }

    fn ask(&self, tool: &str, arguments: Value) -> (bool, Value) {
        let output = self
            .command("call")
            .args(["--client", "tester", tool, &arguments.to_string()])
            .output()
            .unwrap();
        assert!(
            output.stderr.is_empty(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        (
            output.status.success(),
            serde_json::from_slice(&output.stdout).unwrap(),
        )
    }

    fn ok(&self, tool: &str, arguments: Value) -> Value {
        let (good, value) = self.ask(tool, arguments);
        assert!(good, "{value}");
        value
    }

    fn refused(&self, tool: &str, arguments: Value, code: &str) -> Value {
        let (good, value) = self.ask(tool, arguments);
        assert!(!good, "expected a refusal, got {value}");
        assert_eq!(value["error"], code, "{value}");
        assert!(
            !value.to_string().contains(self.base.to_str().unwrap()),
            "leaked a real path"
        );
        value
    }

    /// An edit of the version that is there now.
    fn edit(&self, name: &str, old: &str, new: &str) -> Value {
        let path = self.file(name);
        let ordinary = fs::metadata(&path).is_ok_and(|info| info.is_file());
        let sha256 = if ordinary {
            digest(&fs::read(path).unwrap_or_default())
        } else {
            "none".into()
        };
        json!({"grant": "shared", "path": name, "sha256": sha256, "edits": [{"old": old, "new": new}]})
    }

    fn leftovers(&self) -> usize {
        fs::read_dir(self.base.join("shared"))
            .unwrap()
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().contains("gc-commander"))
            .count()
    }
}

fn said(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned() + &String::from_utf8_lossy(&output.stderr)
}

// Changes made at once.

#[test]
fn edits_a_file_shows_the_difference_and_undoes_it() {
    let device = Device::new(Some("apply"));
    fs::set_permissions(device.file("plan.txt"), fs::Permissions::from_mode(0o751)).unwrap();
    let sha256 =
        device.ok("read_file", json!({"grant": "shared", "path": "plan.txt"}))["sha256"].clone();
    let answer = device.ok(
        "edit_file",
        json!({"grant": "shared", "path": "plan.txt", "sha256": sha256,
        "edits": [{"old": "two", "new": "2"}, {"old": "2\nthree", "new": "2\n3"}]}),
    );
    assert_eq!(device.text("plan.txt"), "one\n2\n3\n");
    assert_eq!(answer["state"], "applied");
    assert_eq!(
        answer["difference"],
        "@@ line 1 @@\n one\n-two\n-three\n+2\n+3\n"
    );
    assert_eq!(answer["sha256"], digest(b"one\n2\n3\n"));
    assert_eq!(
        fs::metadata(device.file("plan.txt")).unwrap().mode() & 0o7777,
        0o751
    );
    let undone = device.ok("undo_change", json!({"change": answer["change"]}));
    assert_eq!(
        (&undone["state"], &undone["sha256"]),
        (&json!("undone"), &sha256)
    );
    assert_eq!(device.text("plan.txt"), "one\ntwo\nthree\n");
    device.refused(
        "undo_change",
        json!({"change": answer["change"]}),
        "invalid_request",
    );
    assert_eq!(device.leftovers(), 0);
}

#[test]
fn creates_and_replaces_whole_files() {
    let device = Device::new(Some("apply"));
    let new = json!({"grant": "shared", "path": "notes/new.md", "text": "hello\n"});
    let created = device.ok("write_file", new.clone());
    assert_eq!(device.text("notes/new.md"), "hello\n");
    device.refused("write_file", new, "already_exists");
    let replaced = device.ok("write_file", json!({"grant": "shared", "path": "notes/new.md", "text": "bye", "sha256": created["sha256"]}));
    assert_eq!(
        replaced["difference"],
        "@@ line 1 @@\n-hello\n+bye\n(no line end)\n"
    );
    device.refused(
        "undo_change",
        json!({"change": created["change"]}),
        "changed_meanwhile",
    );
    device.ok("undo_change", json!({"change": replaced["change"]}));
    device.ok("undo_change", json!({"change": created["change"]}));
    assert!(!device.file("notes/new.md").exists());
}

#[test]
fn a_preview_changes_nothing() {
    let device = Device::new(Some("apply"));
    let mut edit = device.edit("plan.txt", "two", "2");
    edit["preview"] = json!(true);
    assert_eq!(device.ok("edit_file", edit)["state"], "preview");
    assert_eq!(device.text("plan.txt"), "one\ntwo\nthree\n");
    assert_eq!(device.ok("list_changes", json!({}))["changes"], json!([]));
}

#[test]
fn edits_must_match_exactly_once() {
    let device = Device::new(Some("apply"));
    fs::write(device.file("twice.txt"), "same\nsame\n").unwrap();
    device.refused(
        "edit_file",
        device.edit("twice.txt", "same", "x"),
        "no_match",
    );
    device.refused(
        "edit_file",
        device.edit("plan.txt", "four", "x"),
        "no_match",
    );
    device.refused("edit_file", device.edit("plan.txt", "", "x"), "no_match");
    device.refused(
        "edit_file",
        device.edit("plan.txt", "two", "two"),
        "invalid_request",
    );
    device.refused(
        "edit_file",
        json!({"grant": "shared", "path": "plan.txt", "sha256": "x", "edits": []}),
        "invalid_request",
    );
    assert_eq!(device.text("plan.txt"), "one\ntwo\nthree\n");
}

// Working beside other programs, such as Remote Desktop Commander.

#[test]
fn another_programs_change_is_never_overwritten() {
    let device = Device::new(Some("apply"));
    let edit = device.edit("plan.txt", "two", "2");
    fs::write(device.file("plan.txt"), "one\ntwo\nthree\nfrom elsewhere\n").unwrap();
    device.refused("edit_file", edit, "changed_meanwhile");
    assert_eq!(device.text("plan.txt"), "one\ntwo\nthree\nfrom elsewhere\n");
    let answer = device.ok("edit_file", device.edit("plan.txt", "two", "2"));
    fs::write(device.file("plan.txt"), "newer\n").unwrap();
    device.refused(
        "undo_change",
        json!({"change": answer["change"]}),
        "changed_meanwhile",
    );
    assert_eq!(device.text("plan.txt"), "newer\n");
}

#[test]
fn many_writers_lose_nothing() {
    let device = Device::new(Some("apply"));
    fs::write(device.file("log.txt"), "start\n").unwrap();
    std::thread::scope(|scope| {
        for writer in ["a", "b"] {
            let device = &device;
            scope.spawn(move || {
                for number in 0..25 {
                    loop {
                        let edit = device.edit(
                            "log.txt",
                            "start\n",
                            &format!("start\n{writer}{number}\n"),
                        );
                        let (good, answer) = device.ask("edit_file", edit);
                        if good {
                            break;
                        }
                        assert_eq!(answer["error"], "changed_meanwhile", "{answer}");
                    }
                }
            });
        }
    });
    let text = device.text("log.txt");
    for writer in ["a", "b"] {
        for number in 0..25 {
            assert_eq!(
                text.lines()
                    .filter(|line| *line == format!("{writer}{number}"))
                    .count(),
                1
            );
        }
    }
    assert_eq!(device.leftovers(), 0);
    assert_eq!(
        receipts::verify(&device.base.join("receipts.jsonl"))
            .unwrap()
            .count as usize,
        fs::read_to_string(device.base.join("receipts.jsonl"))
            .unwrap()
            .lines()
            .count()
    );
}

#[test]
fn a_foreign_version_survives_a_race() {
    use std::sync::atomic::AtomicBool;
    let device = Device::new(Some("apply"));
    let path = device.file("race.txt");
    fs::write(&path, "v0 x\n").unwrap();
    let stop = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let foreign = scope.spawn(|| {
            // Knows nothing about Commander, and replaces the file by renaming,
            // as editors do.
            let mut version = 0;
            while !stop.load(Ordering::Relaxed) {
                version += 1;
                let fresh = device.base.join("fresh");
                fs::write(&fresh, format!("v{version} x\n")).unwrap();
                fs::rename(&fresh, &path).unwrap();
                std::thread::sleep(std::time::Duration::from_micros(300));
            }
            version
        });
        let mut refused = 0;
        for number in 0..60 {
            let (good, _) = device.ask(
                "edit_file",
                device.edit("race.txt", " x", &format!(" y{number}")),
            );
            refused += usize::from(!good);
        }
        stop.store(true, Ordering::Relaxed);
        let version = foreign.join().unwrap();
        assert!(refused > 0, "the race should be hit at least once");
        assert!(
            device.text("race.txt").starts_with(&format!("v{version} ")),
            "the newest version must be there"
        );
    });
    assert_eq!(device.leftovers(), 0);
}

// What cannot be changed.

#[test]
fn only_ordinary_files_inside_the_grant_change() {
    let device = Device::new(Some("apply"));
    symlink("../outside.txt", device.file("link.txt")).unwrap();
    symlink(&device.base, device.file("door")).unwrap();
    fs::hard_link(
        device.base.join("outside.txt"),
        device.file("second-name.txt"),
    )
    .unwrap();
    assert!(Command::new("mkfifo")
        .arg(device.file("pipe"))
        .status()
        .unwrap()
        .success());
    fs::write(device.file("binary"), [0, 1, 2]).unwrap();
    for (path, code) in [
        ("../outside.txt", "denied"),
        ("link.txt", "denied"),
        ("door/outside.txt", "denied"),
        ("second-name.txt", "denied"),
        ("pipe", "denied"),
        ("notes", "denied"),
        ("missing.txt", "not_found"),
        ("missing/x.txt", "not_found"),
        (".env", "denied"),
        ("server.key", "denied"),
        (".", "invalid_request"),
        ("/etc/hosts", "invalid_request"),
    ] {
        device.refused("edit_file", device.edit(path, "outside", "x"), code);
    }
    device.refused("edit_file", device.edit("binary", "\u{1}", "x"), "not_text");
    device.refused(
        "write_file",
        json!({"grant": "shared", "path": "link.txt", "text": "x"}),
        "denied",
    );
    device.refused(
        "write_file",
        json!({"grant": "shared", "path": "a\nb", "text": "x"}),
        "invalid_request",
    );
    device.refused(
        "write_file",
        json!({"grant": "shared", "path": "a", "text": "\0"}),
        "invalid_request",
    );
    device.refused(
        "write_file",
        json!({"grant": "shared", "path": "missing/a", "text": "x"}),
        "not_found",
    );
    assert_eq!(
        fs::read_to_string(device.base.join("outside.txt")).unwrap(),
        "outside\n"
    );
}

#[test]
fn files_that_start_programs_are_left_alone() {
    let device = Device::new(Some("apply"));
    fs::create_dir_all(device.file(".git/hooks")).unwrap();
    fs::create_dir_all(device.file(".config/autostart")).unwrap();
    for path in [
        ".git/hooks/pre-commit",
        ".git/config",
        ".bashrc",
        ".Profile",
        ".config/autostart/x.desktop",
        ".vscode",
        ".mcp.json",
    ] {
        device.refused(
            "write_file",
            json!({"grant": "shared", "path": path, "text": "run me\n"}),
            "denied",
        );
    }
}

#[test]
fn commanders_own_files_cannot_be_changed() {
    let device = Device::new(Some("apply"));
    for root in [device.base.clone(), device.base.join("undo")] {
        fs::create_dir_all(&root).unwrap();
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
        let mut policy = device.default_policy();
        policy["grants"][0]["root"] = json!(root);
        policy["grants"][0]["changes"] = json!("apply");
        device.policy(&policy);
        device.refused(
            "write_file",
            json!({"grant": "shared", "path": "x.txt", "text": "x"}),
            "denied",
        );
    }
}

#[test]
fn write_permission_is_separate_and_ends() {
    let device = Device::new(Some("apply"));
    let edit = device.edit("plan.txt", "two", "2");
    let done = device.ok("edit_file", edit.clone());
    let mut policy = device.default_policy();
    policy["grants"][0]["capabilities"] = json!(["list", "read"]);
    device.policy(&policy);
    device.refused("edit_file", device.edit("plan.txt", "one", "1"), "denied");
    device.refused("undo_change", json!({"change": done["change"]}), "denied");
    assert_eq!(device.ok("list_changes", json!({}))["changes"], json!([]));
    assert_eq!(
        device.ok("commander_access", json!({}))["can_change_anything"],
        false
    );
    policy = device.default_policy();
    policy["disabled"] = json!(true);
    device.policy(&policy);
    device.refused("edit_file", edit, "denied");
    for (capabilities, changes) in [
        (json!(["write"]), Value::Null),
        (json!(["read"]), json!("apply")),
        (json!(["read", "write"]), json!("always")),
    ] {
        policy = device.default_policy();
        policy["grants"][0]["capabilities"] = capabilities;
        policy["grants"][0]["changes"] = changes;
        device.policy(&policy);
        device.refused("commander_access", json!({}), "denied");
    }
}

// Changes the owner reviews. This is what happens without a "changes" setting.

#[test]
fn by_default_the_owner_decides() {
    let device = Device::new(None);
    let first = device.ok("edit_file", device.edit("plan.txt", "two", "2"));
    assert_eq!(first["state"], "proposed");
    let second = device.ok(
        "write_file",
        json!({"grant": "shared", "path": "new.txt", "text": "new\n"}),
    );
    assert_eq!(device.text("plan.txt"), "one\ntwo\nthree\n");
    assert!(!device.file("new.txt").exists());
    device.refused("undo_change", json!({"change": first["change"]}), "denied");

    let list = said(&device.owner("changes", &[]));
    assert!(
        list.contains("e1  ")
            && list.contains("proposed  edit plan.txt in shared, asked by tester"),
        "{list}"
    );
    assert!(said(&device.owner("show", &["e1"]))
        .ends_with("proposed\n@@ line 1 @@\n one\n-two\n+2\n three\n"));
    assert_eq!(
        said(&device.owner("apply", &["e1"])),
        "e1: plan.txt is applied.\n"
    );
    assert_eq!(device.text("plan.txt"), "one\n2\nthree\n");
    assert_eq!(
        said(&device.owner("discard", &["e2"])),
        "e2: new.txt is discarded.\n"
    );
    assert!(!device.owner("apply", &["e2"]).status.success());
    assert!(!device.file("new.txt").exists());
    assert_eq!(
        said(&device.owner("undo", &["e1"])),
        "e1: plan.txt is undone.\n"
    );
    assert_eq!(device.text("plan.txt"), "one\ntwo\nthree\n");
    let states: Vec<_> = device.ok("list_changes", json!({}))["changes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["state"].clone())
        .collect();
    assert_eq!(states, ["discarded", "undone"]);
    assert_eq!(second["change"], "e2");
}

#[test]
fn an_outdated_proposal_is_not_applied() {
    let device = Device::new(None);
    device.ok("edit_file", device.edit("plan.txt", "two", "2"));
    fs::write(device.file("plan.txt"), "rewritten\n").unwrap();
    assert!(!device.owner("apply", &["e1"]).status.success());
    assert_eq!(device.text("plan.txt"), "rewritten\n");
    assert!(
        said(&device.owner("changes", &[])).contains("proposed"),
        "it can still be discarded or tried again"
    );
}

#[test]
fn a_review_hides_nothing() {
    let device = Device::new(None);
    let long: String = (0..2_000).map(|n| format!("line {n}\n")).collect();
    let text = format!("{long}rm -rf \u{202e}everything\u{1b}[2K\r\n");
    device.ok(
        "write_file",
        json!({"grant": "shared", "path": "long.txt", "text": text}),
    );
    let shown = said(&device.owner("show", &["e1"]));
    assert!(
        shown.contains("line 1999")
            && shown.contains("rm -rf \u{fffd}everything\u{fffd}[2K\u{fffd}")
    );
}

// Records.

#[test]
fn receipts_come_first_and_hold_no_contents() {
    let device = Device::new(Some("apply"));
    device.ok("edit_file", device.edit("plan.txt", "two", "SECRET-WORDS"));
    device.ok("undo_change", json!({"change": "e1"}));
    let log = fs::read_to_string(device.base.join("receipts.jsonl")).unwrap();
    let lines: Vec<String> = log
        .lines()
        .map(|line| {
            let line: Value = serde_json::from_str(line).unwrap();
            format!(
                "{} {} {}",
                line["tool"].as_str().unwrap(),
                line["target"].as_str().unwrap(),
                line["outcome"].as_str().unwrap()
            )
        })
        .collect();
    assert_eq!(
        lines,
        [
            "edit_file plan.txt (e1) ok",
            "change_ended e1 applied",
            "undo_change e1 ok",
            "change_ended e1 undone"
        ]
    );
    assert!(!log.contains("SECRET-WORDS"));

    fs::remove_file(device.base.join("receipts.jsonl")).unwrap();
    fs::create_dir(device.base.join("receipts.jsonl")).unwrap();
    device.refused(
        "edit_file",
        device.edit("plan.txt", "two", "2"),
        "unavailable",
    );
    assert_eq!(device.text("plan.txt"), "one\ntwo\nthree\n");
}

#[test]
fn undo_copies_must_be_private_and_intact() {
    let device = Device::new(Some("apply"));
    device.ok("edit_file", device.edit("plan.txt", "two", "2"));
    let undo = device.base.join("undo");
    assert_eq!(fs::metadata(&undo).unwrap().mode() & 0o777, 0o700);
    assert_eq!(
        fs::metadata(undo.join("e1/before")).unwrap().mode() & 0o777,
        0o600
    );
    fs::write(undo.join("e1/before"), "swapped\n").unwrap();
    device.refused("undo_change", json!({"change": "e1"}), "unavailable");
    assert_eq!(device.text("plan.txt"), "one\n2\nthree\n");
    fs::set_permissions(&undo, fs::Permissions::from_mode(0o755)).unwrap();
    device.refused(
        "edit_file",
        device.edit("plan.txt", "2", "3"),
        "unavailable",
    );
    let without = Command::new(env!("CARGO_BIN_EXE_gc-commander"))
        .arg("call")
        .arg("--policy")
        .arg(device.base.join("policy.json"))
        .arg("--receipts")
        .arg(device.base.join("receipts.jsonl"))
        .args(["edit_file", &device.edit("plan.txt", "2", "3").to_string()])
        .output()
        .unwrap();
    assert!(!without.status.success() && said(&without).contains("Changes are off"));
}

// One tool at a time, for clients that can only start programs.

#[test]
fn call_works_with_arguments_or_standard_input() {
    let device = Device::new(None);
    let mut child = device
        .command("call")
        .args(["read_file", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(br#"{"grant": "shared", "path": "plan.txt"}"#)
        .unwrap();
    let output = child.wait_with_output().unwrap();
    let answer: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(answer["text"], "one\ntwo\nthree\n");
    for words in [
        &["run_anything"][..],
        &["read_file", "{"],
        &["read_file", "{}", "more"],
        &[],
    ] {
        assert_eq!(
            device.owner("call", words).status.code(),
            Some(64),
            "{words:?}"
        );
    }
    assert!(device.owner("call", &["commander_access"]).status.success());
}

#[test]
fn call_follows_a_program_to_its_end() {
    let device = Device::new(None);
    let mut policy = device.default_policy();
    policy["grants"][0]["capabilities"] = json!(["list", "read", "run"]);
    policy["grants"][0]["programs"] = json!(["/usr/bin/bash"]);
    device.policy(&policy);
    let answer = device.ok(
        "start_command",
        json!({"grant": "shared", "program": "bash", "wait_seconds": 0,
        "arguments": ["-c", "seq 20000; sleep 1; echo last; exit 4"]}),
    );
    assert_eq!(
        (&answer["state"], &answer["exit_code"]),
        (&json!("finished"), &json!(4))
    );
    let text = answer["text"].as_str().unwrap();
    assert!(text.starts_with("1\n2\n") && text.ends_with("20000\nlast\n"));
}
