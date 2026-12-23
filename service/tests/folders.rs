//! Creates, moves and removes made-up files and folders with the real program.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::io::Write;
use std::os::unix::fs::{symlink, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

use gc_commander::clock;
use serde_json::{json, Value};

static NEXT: AtomicU32 = AtomicU32::new(0);

struct Device {
    base: PathBuf,
    undo: PathBuf,
}

impl Drop for Device {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
        let _ = fs::remove_dir_all(&self.undo);
    }
}

impl Device {
    fn new() -> Self {
        Self::with_undo_in(None)
    }

    fn with_undo_in(other_disk: Option<&str>) -> Self {
        let name = format!(
            "gcf-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let base = fs::canonicalize(env!("CARGO_TARGET_TMPDIR"))
            .unwrap()
            .join(&name);
        fs::create_dir_all(base.join("shared/box/deep")).unwrap();
        fs::create_dir(base.join("shared/empty")).unwrap();
        fs::write(base.join("outside.txt"), "outside\n").unwrap();
        fs::write(base.join("shared/plan.txt"), "one\ntwo\n").unwrap();
        fs::write(base.join("shared/box/a.txt"), "a\n").unwrap();
        fs::write(base.join("shared/box/deep/b.bin"), b"b\0").unwrap();
        let undo = other_disk.map_or(base.join("undo"), |disk| Path::new(disk).join(name));
        let device = Self { base, undo };
        device.policy(|_| {});
        device
    }

    fn policy(&self, change: impl FnOnce(&mut Value)) {
        let mut policy = json!({"schema": 1, "device_label": "Test device", "grants": [{
            "id": "shared", "root": self.base.join("shared"), "capabilities": ["list", "read", "write", "remove"],
            "changes": "apply", "expires_at": clock::format_utc(clock::now() + 3_600)}]});
        change(&mut policy["grants"][0]);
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

    fn at(&self, name: &str) -> PathBuf {
        self.base.join("shared").join(name)
    }

    fn command(&self, action: &str) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_gc-commander"));
        command
            .arg(action)
            .arg("--policy")
            .arg(self.base.join("policy.json"));
        command
            .arg("--receipts")
            .arg(self.base.join("receipts.jsonl"))
            .arg("--changes")
            .arg(&self.undo);
        command.env_clear();
        command
    }

    fn owner(&self, action: &str, words: &[&str]) -> (bool, String) {
        let output = self.command(action).args(words).output().unwrap();
        let text = [output.stdout, output.stderr].concat();
        (output.status.success(), String::from_utf8(text).unwrap())
    }

    fn ask(&self, tool: &str, mut arguments: Value) -> (bool, Value) {
        if tool != "undo_change" {
            arguments["grant"] = json!("shared");
        }
        let output = self
            .command("call")
            .args([tool, &arguments.to_string()])
            .output()
            .unwrap();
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

    fn refused(&self, tool: &str, arguments: Value, code: &str) -> String {
        let (good, value) = self.ask(tool, arguments.clone());
        assert!(!good, "expected a refusal of {arguments}, got {value}");
        assert_eq!(value["error"], code, "{arguments}: {value}");
        value["message"].as_str().unwrap().to_owned()
    }

    fn preview(&self, path: &str) -> Value {
        self.ok("remove_item", json!({"path": path, "preview": true}))
    }

    fn remove(&self, path: &str) -> Value {
        let sha256 = self.preview(path)["sha256"].clone();
        self.ok("remove_item", json!({"path": path, "sha256": sha256}))
    }

    fn undo(&self, answer: &Value) -> Value {
        self.ok("undo_change", json!({"change": answer["change"]}))
    }

    /// Every path with what identifies the exact file behind it.
    fn everything(&self) -> Vec<String> {
        let mut found = Vec::new();
        let mut stack = vec![self.base.join("shared")];
        while let Some(folder) = stack.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                let info = fs::symlink_metadata(&path).unwrap();
                let time = if info.is_dir() { 0 } else { info.mtime_nsec() };
                found.push(format!("{path:?} {} {:o} {time}", info.ino(), info.mode()));
                if info.is_dir() {
                    stack.push(path);
                }
            }
        }
        found.sort();
        found
    }
}

/// Not a file or folder. A socket would do too, but its path must be short.
fn pipe(path: &Path) {
    let made = Command::new("/usr/bin/mkfifo").arg(path).status().unwrap();
    assert!(made.success());
}

#[test]
fn creates_folders_and_undoes_only_empty_ones() {
    let device = Device::new();
    let before = device.everything();
    assert_eq!(
        device.ok("create_folder", json!({"path": "new", "preview": true}))["state"],
        "preview"
    );
    assert_eq!(device.everything(), before);
    let outer = device.ok("create_folder", json!({"path": "new"}));
    assert_eq!(
        (&outer["state"], &outer["difference"]),
        (&json!("applied"), &json!("Creates this folder.\n"))
    );
    let inner = device.ok("create_folder", json!({"path": "new/inner"}));
    device.refused("create_folder", json!({"path": "new"}), "already_exists");
    device.refused(
        "create_folder",
        json!({"path": "plan.txt"}),
        "already_exists",
    );
    device.refused("create_folder", json!({"path": "no/such"}), "not_found");
    device.refused(
        "undo_change",
        json!({"change": outer["change"]}),
        "changed_meanwhile",
    );
    device.undo(&inner);
    device.undo(&outer);
    assert_eq!(device.everything(), before);
}

#[test]
fn moves_and_renames_and_moves_back() {
    let device = Device::new();
    fs::set_permissions(device.at("plan.txt"), fs::Permissions::from_mode(0o741)).unwrap();
    symlink("a.txt", device.at("box/link")).unwrap();
    let before = device.everything();
    let file = device.ok(
        "move_item",
        json!({"path": "plan.txt", "to": "empty/renamed.txt"}),
    );
    assert_eq!(
        (&file["path"], &file["to"]),
        (&json!("plan.txt"), &json!("empty/renamed.txt"))
    );
    assert_eq!(
        fs::read_to_string(device.at("empty/renamed.txt")).unwrap(),
        "one\ntwo\n"
    );
    assert!(!device.at("plan.txt").exists());
    let folder = device.ok("move_item", json!({"path": "box", "to": "empty/crate"}));
    assert_eq!(folder["difference"], "Moves this folder to empty/crate.\n");
    assert_eq!(
        fs::read(device.at("empty/crate/deep/b.bin")).unwrap(),
        b"b\0"
    );
    // Undoing in any order works while the old names are free.
    device.undo(&file);
    device.undo(&folder);
    assert_eq!(device.everything(), before);
}

#[test]
fn a_move_never_overwrites_or_leaves_the_folder() {
    let device = Device::new();
    fs::write(device.at("taken.txt"), "taken\n").unwrap();
    symlink(device.base.join("outside.txt"), device.at("link")).unwrap();
    symlink(&device.base, device.at("door")).unwrap();
    fs::write(device.at(".env"), "hidden\n").unwrap();
    fs::create_dir(device.at(".git")).unwrap();
    pipe(&device.at("pipe"));
    let before = device.everything();
    for (path, to, code) in [
        ("plan.txt", "taken.txt", "already_exists"),
        ("plan.txt", "empty", "already_exists"),
        ("plan.txt", "link", "already_exists"),
        ("plan.txt", "plan.txt", "invalid_request"),
        ("box", "box/deep/box", "invalid_request"),
        ("missing", "new", "not_found"),
        ("plan.txt", "missing/new", "not_found"),
        ("plan.txt", "../new", "denied"),
        ("../outside.txt", "new", "denied"),
        ("/etc/hosts", "new", "invalid_request"),
        ("plan.txt", "door/new", "denied"),
        ("door/outside.txt", "new", "denied"),
        ("link", "new", "denied"),
        ("pipe", "new", "denied"),
        (".env", "readable.txt", "denied"),
        ("plan.txt", ".env", "denied"),
        ("plan.txt", ".bashrc", "denied"),
        ("plan.txt", ".git/config", "denied"),
        (".git", "git", "denied"),
        (".", "new", "invalid_request"),
    ] {
        device.refused("move_item", json!({"path": path, "to": to}), code);
    }
    assert_eq!(device.everything(), before);
    let moved = device.ok("move_item", json!({"path": "plan.txt", "to": "new.txt"}));
    fs::write(device.at("plan.txt"), "newer\n").unwrap();
    device.refused(
        "undo_change",
        json!({"change": moved["change"]}),
        "already_exists",
    );
    assert_eq!(
        fs::read_to_string(device.at("plan.txt")).unwrap(),
        "newer\n"
    );
    assert_eq!(
        fs::read_to_string(device.at("new.txt")).unwrap(),
        "one\ntwo\n"
    );
}

#[test]
fn removes_a_file_and_brings_the_same_one_back() {
    let device = Device::new();
    fs::set_permissions(device.at("plan.txt"), fs::Permissions::from_mode(0o741)).unwrap();
    let before = device.everything();
    device.refused(
        "remove_item",
        json!({"path": "plan.txt"}),
        "invalid_request",
    );
    let preview = device.preview("plan.txt");
    assert_eq!(
        preview["difference"],
        "Removes this file.\n@@ line 1 @@\n-one\n-two\n"
    );
    let read = device.ok("read_file", json!({"path": "plan.txt"}));
    assert_eq!(preview["sha256"], read["sha256"]);
    assert_eq!(device.everything(), before);
    device.refused(
        "remove_item",
        json!({"path": "plan.txt", "sha256": "0"}),
        "changed_meanwhile",
    );
    let removed = device.remove("plan.txt");
    assert!(!device.at("plan.txt").exists());
    assert_eq!(
        fs::read_to_string(device.undo.join("e1/removed")).unwrap(),
        "one\ntwo\n"
    );
    device.undo(&removed);
    assert_eq!(device.everything(), before);

    let removed = device.remove("plan.txt");
    fs::write(device.at("plan.txt"), "newer\n").unwrap();
    device.refused(
        "undo_change",
        json!({"change": removed["change"]}),
        "already_exists",
    );
    assert_eq!(
        fs::read_to_string(device.at("plan.txt")).unwrap(),
        "newer\n"
    );
}

#[test]
fn removes_a_whole_folder_and_brings_it_back() {
    let device = Device::new();
    symlink(device.base.join("outside.txt"), device.at("box/link")).unwrap();
    fs::write(device.at("box/two\nlines"), "").unwrap();
    let before = device.everything();
    let preview = device.preview("box");
    let text = preview["difference"].as_str().unwrap();
    assert!(
        text.starts_with(
            "Removes this folder and the 5 things in it.\n\"a.txt\": file, 2 bytes, changed "
        ),
        "{text}"
    );
    assert!(
        text.contains("\"deep\": folder\n\"deep/b.bin\": file, 2 bytes"),
        "{text}"
    );
    assert!(text.contains("\"two\\nlines\": file"), "{text}");
    device.refused("remove_item", json!({"path": "box"}), "invalid_request");
    let removed = device.ok(
        "remove_item",
        json!({"path": "box", "sha256": preview["sha256"]}),
    );
    assert!(!device.at("box").exists());
    assert_eq!(
        fs::read_to_string(device.base.join("outside.txt")).unwrap(),
        "outside\n"
    );
    device.undo(&removed);
    assert_eq!(device.everything(), before);
    device.remove("empty");
    assert!(!device.at("empty").exists());
}

#[test]
fn a_folder_that_changed_since_the_preview_stays() {
    let changes: [fn(&Device); 4] = [
        |device| fs::write(device.at("box/late.txt"), "late\n").unwrap(),
        |device| fs::write(device.at("box/deep/b.bin"), "c\0").unwrap(),
        |device| fs::remove_file(device.at("box/a.txt")).unwrap(),
        |device| fs::rename(device.at("box/a.txt"), device.at("box/c.txt")).unwrap(),
    ];
    for change in changes {
        let device = Device::new();
        let sha256 = device.preview("box")["sha256"].clone();
        std::thread::sleep(std::time::Duration::from_millis(20));
        change(&device);
        let before = device.everything();
        device.refused(
            "remove_item",
            json!({"path": "box", "sha256": sha256}),
            "changed_meanwhile",
        );
        assert_eq!(device.everything(), before);
    }
}

#[test]
fn folders_with_protected_things_inside_stay() {
    let plants: [fn(&Device); 6] = [
        |device| fs::write(device.at("box/deep/.env"), "hidden\n").unwrap(),
        |device| fs::write(device.at("box/server.key"), "hidden\n").unwrap(),
        |device| fs::create_dir(device.at("box/deep/.git")).unwrap(),
        |device| fs::write(device.at("box/private-notes"), "hidden\n").unwrap(),
        |device| pipe(&device.at("box/pipe")),
        |device| {
            let mut path = device.at("box/deep");
            for _ in 0..70 {
                path.push("d");
            }
            fs::create_dir_all(path).unwrap();
        },
    ];
    for (number, plant) in plants.into_iter().enumerate() {
        let device = Device::new();
        plant(&device);
        let file = device.base.join("policy.json");
        let policy = fs::read_to_string(&file).unwrap();
        fs::write(
            &file,
            policy.replacen('{', "{\"deny_names\": [\"private-notes\"], ", 1),
        )
        .unwrap();
        let before = device.everything();
        let code = if number == 5 { "too_large" } else { "denied" };
        let message = device.refused("remove_item", json!({"path": "box", "preview": true}), code);
        assert!(!message.contains("server.key") && !message.contains("private-notes"));
        device.refused("remove_item", json!({"path": "box", "sha256": "0"}), code);
        device.refused("move_item", json!({"path": "box", "to": "new"}), code);
        assert_eq!(device.everything(), before);
    }
}

#[test]
fn removal_needs_its_own_permission() {
    let device = Device::new();
    let sha256 = device.preview("plan.txt")["sha256"].clone();
    let removed = device.remove("empty");
    device.policy(|grant| grant["capabilities"] = json!(["read", "write"]));
    device.refused(
        "remove_item",
        json!({"path": "plan.txt", "sha256": sha256}),
        "denied",
    );
    device.refused(
        "remove_item",
        json!({"path": "plan.txt", "preview": true}),
        "denied",
    );
    // Bringing something back is not a removal.
    device.undo(&removed);
    device.ok("move_item", json!({"path": "plan.txt", "to": "moved.txt"}));
    device.policy(|grant| {
        grant["capabilities"] = json!(["read"]);
        grant.as_object_mut().unwrap().remove("changes");
    });
    device.refused(
        "move_item",
        json!({"path": "moved.txt", "to": "x"}),
        "denied",
    );
    device.refused("create_folder", json!({"path": "x"}), "denied");
    // Removal without write is a mistake in the policy.
    device.policy(|grant| {
        grant["capabilities"] = json!(["read", "remove"]);
        grant.as_object_mut().unwrap().remove("changes");
    });
    let output = Command::new(env!("CARGO_BIN_EXE_gc-commander"))
        .arg("check-policy")
        .arg(device.base.join("policy.json"))
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&output.stderr).contains("also needs write"));
}

#[test]
fn the_owner_decides_by_default() {
    let device = Device::new();
    let review = |grant: &mut Value| {
        grant.as_object_mut().unwrap().remove("changes");
    };
    device.policy(review);
    let before = device.everything();
    device.ok("create_folder", json!({"path": "new"}));
    device.ok(
        "move_item",
        json!({"path": "plan.txt", "to": "empty/plan.txt"}),
    );
    assert_eq!(device.remove("box")["state"], "proposed");
    device.ok("create_folder", json!({"path": "unwanted"}));
    assert_eq!(device.everything(), before);

    let (_, list) = device.owner("changes", &[]);
    for line in [
        "create folder new in shared",
        "move plan.txt -> empty/plan.txt in shared",
        "remove box in shared",
    ] {
        assert!(list.contains(line), "{list}");
    }
    let (_, shown) = device.owner("show", &["e3"]);
    assert!(
        shown.contains("Removes this folder and the 3 things in it.")
            && shown.contains("deep/b.bin"),
        "{shown}"
    );
    let (_, shown) = device.owner("show", &["e2"]);
    assert!(
        shown.contains("Moves this file to empty/plan.txt."),
        "{shown}"
    );

    // A permission that ended meanwhile also stops the owner's approval.
    device.policy(|grant| {
        review(grant);
        grant["capabilities"] = json!(["read", "write"]);
    });
    assert!(!device.owner("apply", &["e3"]).0);
    assert!(device.at("box").exists());
    device.policy(review);
    for change in ["e1", "e2", "e3"] {
        let (good, text) = device.owner("apply", &[change]);
        assert!(good, "{text}");
    }
    assert!(device.owner("discard", &["e4"]).0);
    assert!(
        device.at("new").is_dir()
            && device.at("empty/plan.txt").exists()
            && !device.at("box").exists()
    );
    device.refused("undo_change", json!({"change": "e3"}), "denied");
    for change in ["e3", "e2", "e1"] {
        assert!(device.owner("undo", &[change]).0);
    }
    assert_eq!(device.everything(), before);

    let log = fs::read_to_string(device.base.join("receipts.jsonl")).unwrap();
    for text in [
        "\"plan.txt -> empty/plan.txt (e2)\"",
        "\"box (e3)\"",
        "owner_apply",
        "owner_undo",
        "undone",
    ] {
        assert!(log.contains(text), "{text}: {log}");
    }
    assert!(!log.contains("deep/b.bin"));
}

#[test]
fn an_outdated_proposal_to_remove_does_nothing() {
    let device = Device::new();
    device.policy(|grant| {
        grant.as_object_mut().unwrap().remove("changes");
    });
    device.remove("box");
    device.remove("plan.txt");
    fs::write(device.at("box/late.txt"), "late\n").unwrap();
    fs::write(device.at("plan.txt"), "rewritten\n").unwrap();
    let before = device.everything();
    for change in ["e1", "e2"] {
        assert!(!device.owner("apply", &[change]).0);
    }
    assert_eq!(device.everything(), before);
    assert_eq!(
        device.owner("changes", &[]).1.matches("proposed").count(),
        2
    );
}

#[test]
fn undo_copies_on_another_disk_work_for_files() {
    let device = Device::with_undo_in(Some("/dev/shm"));
    device.ok("create_folder", json!({"path": "new"}));
    assert_ne!(
        fs::metadata(&device.undo).unwrap().dev(),
        fs::metadata(device.at("box")).unwrap().dev(),
        "this test needs two disks"
    );
    fs::write(device.at("tool"), b"\x7fELF\0").unwrap();
    fs::set_permissions(device.at("tool"), fs::Permissions::from_mode(0o751)).unwrap();
    let removed = device.remove("tool");
    assert!(!device.at("tool").exists());
    device.undo(&removed);
    assert_eq!(fs::read(device.at("tool")).unwrap(), b"\x7fELF\0");
    assert_eq!(
        fs::metadata(device.at("tool")).unwrap().mode() & 0o7777,
        0o751
    );
    let before = device.everything();
    let sha256 = device.preview("box")["sha256"].clone();
    device.refused(
        "remove_item",
        json!({"path": "box", "sha256": sha256}),
        "unavailable",
    );
    assert_eq!(device.everything(), before);
}

#[test]
fn changes_from_older_versions_can_be_undone() {
    let device = Device::new();
    let made = device.ok("write_file", json!({"path": "made.txt", "text": "made\n"}));
    let file = device.undo.join("e1/change.json");
    let mut record: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    for name in ["kind", "to", "folder", "mode"] {
        record.as_object_mut().unwrap().remove(name).unwrap();
    }
    fs::write(&file, record.to_string()).unwrap();
    device.undo(&made);
    assert!(!device.at("made.txt").exists());
}

#[test]
fn an_interrupted_removal_can_be_undone() {
    let device = Device::new();
    let before = device.everything();
    let removed = device.remove("box");
    // As if the power failed right after the folder was taken away.
    let file = device.undo.join("e1/change.json");
    let text = fs::read_to_string(&file).unwrap();
    fs::write(&file, text.replace("\"applied\"", "\"applying\"")).unwrap();
    device.undo(&removed);
    assert_eq!(device.everything(), before);
}

#[test]
fn something_kept_can_always_be_brought_back() {
    let device = Device::new();
    device.policy(|grant| {
        grant.as_object_mut().unwrap().remove("changes");
    });
    device.remove("plan.txt");
    // As if the item was taken, but its name was in use again on the way back.
    fs::write(device.undo.join("e1/removed"), "kept\n").unwrap();
    assert!(!device.owner("apply", &["e1"]).0);
    assert_eq!(
        fs::read_to_string(device.at("plan.txt")).unwrap(),
        "one\ntwo\n"
    );
    assert!(!device.owner("undo", &["e1"]).0, "the name is still in use");
    fs::remove_file(device.at("plan.txt")).unwrap();
    let (good, text) = device.owner("undo", &["e1"]);
    assert!(good, "{text}");
    assert_eq!(fs::read_to_string(device.at("plan.txt")).unwrap(), "kept\n");
}

#[test]
fn nothing_moves_without_a_receipt() {
    let device = Device::new();
    let sha256 = device.preview("box")["sha256"].clone();
    let before = device.everything();
    fs::remove_file(device.base.join("receipts.jsonl")).unwrap();
    fs::create_dir(device.base.join("receipts.jsonl")).unwrap();
    device.refused("create_folder", json!({"path": "new"}), "unavailable");
    device.refused(
        "move_item",
        json!({"path": "box", "to": "new"}),
        "unavailable",
    );
    device.refused(
        "remove_item",
        json!({"path": "box", "sha256": sha256}),
        "unavailable",
    );
    assert_eq!(device.everything(), before);
}
