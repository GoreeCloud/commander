//! Builds things from made-up files, in the real sandbox and work area.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::io::Write;
use std::os::unix::fs::{symlink, OpenOptionsExt, PermissionsExt};
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use gc_commander::changes::digest;
use gc_commander::clock;
use serde_json::{json, Value};

static NEXT: AtomicU32 = AtomicU32::new(0);

struct Device {
    base: PathBuf,
}

impl Drop for Device {
    fn drop(&mut self) {
        let _ = Command::new("/usr/bin/chmod")
            .args(["-R", "u+rwx"])
            .arg(&self.base)
            .stderr(Stdio::null())
            .status();
        let _ = fs::remove_dir_all(&self.base);
    }
}

impl Device {
    fn new() -> Self {
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let base = fs::canonicalize(env!("CARGO_TARGET_TMPDIR"))
            .unwrap()
            .join(format!("gcb-{}-{number}", std::process::id()));
        fs::create_dir_all(base.join("shared/sub")).unwrap();
        fs::create_dir_all(base.join("kit/bin")).unwrap();
        fs::write(base.join("outside.txt"), "OUTSIDE-MARKER\n").unwrap();
        fs::write(base.join("shared/source.txt"), "source\n").unwrap();
        fs::write(base.join("shared/.env"), "HIDDEN-MARKER\n").unwrap();
        fs::write(base.join("shared/sub/server.key"), "HIDDEN-MARKER\n").unwrap();
        fs::write(base.join("kit/credentials.toml"), "HIDDEN-MARKER\n").unwrap();
        fs::write(
            base.join("kit/bin/make-it"),
            "#!/bin/bash\ntr a-z A-Z < \"$1\" > \"$2\"\n",
        )
        .unwrap();
        fs::set_permissions(
            base.join("kit/bin/make-it"),
            fs::Permissions::from_mode(0o755),
        )
        .unwrap();
        let device = Self { base };
        device.change_policy(|_| {});
        device
    }

    fn change_policy(&self, change: impl FnOnce(&mut Value)) {
        let mut policy = json!({"schema": 1, "device_label": "Test device", "grants": [{
            "id": "shared", "root": self.base.join("shared"), "capabilities": ["list", "read", "run", "write"],
            "programs": ["/usr/bin/bash", self.base.join("kit/bin/make-it")], "changes": "apply",
            "build": {"tools": [self.base.join("kit")], "environment": {"BUILD_NAME": "made-up"}},
            "expires_at": clock::format_utc(clock::now() + 3_600)}]});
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

    fn shared(&self, name: &str) -> PathBuf {
        self.base.join("shared").join(name)
    }

    fn command(&self, action: &str) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_gc-commander"));
        command.arg(action);
        for (option, name) in [
            ("--policy", "policy.json"),
            ("--receipts", "receipts.jsonl"),
            ("--changes", "state"),
        ] {
            command.arg(option).arg(self.base.join(name));
        }
        command.env_clear();
        command
    }

    fn ask(&self, tool: &str, arguments: Value) -> (bool, Value) {
        let output = self
            .command("call")
            .args([tool, &arguments.to_string()])
            .output()
            .unwrap();
        (
            output.status.success(),
            serde_json::from_slice(&output.stdout).unwrap_or_else(|_| panic!("{output:?}")),
        )
    }

    fn ok(&self, tool: &str, arguments: Value) -> Value {
        let (good, value) = self.ask(tool, arguments);
        assert!(good, "{value}");
        value
    }

    fn refused(&self, tool: &str, arguments: Value, code: &str) {
        let (good, value) = self.ask(tool, arguments);
        assert!(!good, "expected a refusal, got {value}");
        assert_eq!(value["error"], code, "{value}");
    }

    fn run(&self, script: &str) -> Value {
        self.ok(
            "start_command",
            json!({"grant": "shared", "program": "bash", "arguments": ["-c", script]}),
        )
    }

    fn says(&self, script: &str) -> String {
        self.run(script)["text"].as_str().unwrap().to_owned()
    }

    fn save(&self, path: &str) -> Value {
        json!({"grant": "shared", "path": path})
    }

    fn real_files(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(self.base.join("shared"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

fn said(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned() + &String::from_utf8_lossy(&output.stderr)
}

#[test]
fn builds_stay_in_the_work_area_and_are_kept() {
    let device = Device::new();
    assert_eq!(device.says("mkdir out && cp source.txt out/a && echo more >> source.txt && rm -r sub 2>/dev/null; cat source.txt"), "source\nmore\n");
    assert_eq!(
        device.says("cat out/a source.txt"),
        "source\nsource\nmore\n",
        "a later command sees the earlier one's files"
    );
    assert_eq!(device.real_files(), [".env", "source.txt", "sub"]);
    assert_eq!(
        fs::read_to_string(device.shared("source.txt")).unwrap(),
        "source\n"
    );
    assert_eq!(fs::read_dir(device.shared("sub")).unwrap().count(), 1);
    fs::write(device.shared("later.txt"), "added later\n").unwrap();
    assert_eq!(
        device.says("cat later.txt"),
        "added later\n",
        "new real files show up"
    );
}

#[test]
fn tool_folders_are_usable_and_read_only() {
    let device = Device::new();
    let made = device.ok(
        "start_command",
        json!({"grant": "shared", "program": "make-it", "arguments": ["source.txt", "loud.txt"]}),
    );
    assert_eq!(made["exit_code"], 0, "{made}");
    let kit = device.base.join("kit");
    let text = device.says(&format!("cat loud.txt; echo $BUILD_NAME; command -v make-it; echo x > {0}/new; echo x >> {0}/bin/make-it; cat {0}/credentials.toml", kit.display()));
    assert!(
        text.starts_with(&format!("SOURCE\nmade-up\n{}/bin/make-it\n", kit.display())),
        "{text}"
    );
    assert_eq!(text.matches("Read-only file system").count(), 2, "{text}");
    assert!(!text.contains("HIDDEN-MARKER"));
}

#[test]
fn protected_files_stay_hidden_whatever_a_command_does() {
    let device = Device::new();
    // Try to move, delete, relink and redirect the way to the hidden files.
    let tricks = "mv sub elsewhere; cp -r sub copy; rm -rf sub; mv .env shown; ln .env shown; ln -s .env link; mkdir trap;
        python3 -c 'import os
for name, value in ((b\"user.overlay.redirect\", b\"/sub\"), (b\"user.overlay.opaque\", b\"n\"), (b\"trusted.overlay.redirect\", b\"/sub\")):
    try: os.setxattr(\"trap\", name, value)
    except OSError as error: print(error)'; true";
    device.run(tricks);
    for _ in 0..2 {
        let text = device.says("find . -type f -exec cat {} + ; cat .env shown link sub/* trap/* elsewhere/* copy/*; ls -A trap");
        assert!(!text.contains("HIDDEN-MARKER"), "{text}");
    }
    // The same trick, planted straight in the stored layer.
    let trap = device.base.join("state/work-shared/upper/trap");
    let plant = Command::new("/usr/bin/python3")
        .args([
            "-c",
            "import os,sys; os.setxattr(sys.argv[1], b'user.overlay.redirect', b'/sub')",
        ])
        .arg(&trap)
        .output()
        .unwrap();
    assert!(plant.status.success(), "{plant:?}");
    let text = device.says("ls -A trap; cat trap/*");
    assert!(
        !text.contains("HIDDEN-MARKER") && !text.contains("server.key"),
        "{text}"
    );
}

#[test]
fn lists_what_commands_made_changed_and_deleted() {
    let device = Device::new();
    device.run("echo new > made.txt; echo more >> source.txt; mkdir -p out/deep; echo x > out/deep/file; echo k > my.key");
    let list = device.ok("list_results", json!({"grant": "shared"}));
    let short: Vec<String> = list["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| {
            format!(
                "{} {}",
                entry["kind"].as_str().unwrap(),
                entry["name"].as_str().unwrap()
            )
        })
        .collect();
    assert_eq!(short, ["file made.txt", "folder out", "file source.txt"]);
    assert_eq!(list["protected_names_hidden"], 1);
    device.run("rm source.txt");
    let list = device.ok("list_results", json!({"grant": "shared"}));
    assert_eq!(list["entries"][2]["kind"], "deleted");
    assert_eq!(
        device.ok(
            "list_results",
            json!({"grant": "shared", "path": "out/deep"})
        )["entries"][0]["size"],
        2
    );
    device.refused(
        "list_results",
        json!({"grant": "shared", "path": "../root"}),
        "denied",
    );
}

#[test]
fn saves_a_finished_program_and_undoes_it() {
    let device = Device::new();
    device.run("mkdir out; printf '\\177ELF\\0made-up' > out/tool; chmod 755 out/tool");
    let mut preview = json!({"grant": "shared", "path": "out/tool", "to": "tool", "preview": true});
    assert!(device.ok("save_result", preview.clone())["difference"]
        .as_str()
        .unwrap()
        .starts_with("The new file can be run as a program.\nNot a text file.\n-0 bytes"));
    assert!(!device.shared("tool").exists());
    preview["preview"] = json!(false);
    let saved = device.ok("save_result", preview);
    assert_eq!(
        fs::read(device.shared("tool")).unwrap(),
        b"\x7fELF\0made-up"
    );
    assert_eq!(
        fs::metadata(device.shared("tool"))
            .unwrap()
            .permissions()
            .mode()
            & 0o100,
        0o100
    );
    device.ok("undo_change", json!({"change": saved["change"]}));
    assert!(!device.shared("tool").exists());

    device.run("echo better > source.txt; seq 700000 > big.txt");
    device.refused("save_result", device.save("source.txt"), "already_exists");
    let saved = device.ok(
        "save_result",
        json!({"grant": "shared", "path": "source.txt", "sha256": digest(b"source\n")}),
    );
    assert_eq!(saved["difference"], "@@ line 1 @@\n-source\n+better\n");
    device.ok("undo_change", json!({"change": saved["change"]}));
    assert_eq!(
        fs::read_to_string(device.shared("source.txt")).unwrap(),
        "source\n"
    );
    let big = device.ok("save_result", device.save("big.txt"));
    assert!(fs::metadata(device.shared("big.txt")).unwrap().len() > 4_000_000);
    device.ok("undo_change", json!({"change": big["change"]}));
}

#[test]
fn compiles_a_real_program() {
    let device = Device::new();
    fs::write(
        device.shared("hello.c"),
        "#include <stdio.h>\nint main(void) { puts(\"built here\"); return 0; }\n",
    )
    .unwrap();
    let text = device.says("gcc -O2 -o hello hello.c && ./hello");
    assert_eq!(text, "built here\n");
    assert!(!device.shared("hello").exists());
    device.ok("save_result", device.save("hello"));
    let output = Command::new(device.shared("hello")).output().unwrap();
    assert_eq!(said(&output), "built here\n");
}

#[test]
fn a_replaced_file_keeps_its_permissions() {
    let device = Device::new();
    let version = digest(b"source\n");
    fs::set_permissions(
        device.shared("source.txt"),
        fs::Permissions::from_mode(0o640),
    )
    .unwrap();
    device.run("echo changed > source.txt; chmod 777 source.txt");
    device.ok(
        "save_result",
        json!({"grant": "shared", "path": "source.txt", "sha256": version}),
    );
    let mode = fs::metadata(device.shared("source.txt"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o7777, 0o640);
}

#[test]
fn the_owner_reviews_results_by_default() {
    let device = Device::new();
    device.change_policy(|grant| {
        grant.as_object_mut().unwrap().remove("changes");
    });
    device.run("printf '#!/bin/sh\\necho hi\\n' > hi; chmod +x hi");
    assert_eq!(
        device.ok("save_result", device.save("hi"))["state"],
        "proposed"
    );
    assert!(!device.shared("hi").exists());
    let shown = said(&device.command("show").arg("e1").output().unwrap());
    assert!(
        shown.contains("can be run as a program") && shown.contains("+echo hi"),
        "{shown}"
    );
    assert!(device
        .command("apply")
        .arg("e1")
        .output()
        .unwrap()
        .status
        .success());
    assert_eq!(
        said(&Command::new(device.shared("hi")).output().unwrap()),
        "hi\n"
    );
}

#[test]
fn only_real_results_are_saved() {
    let device = Device::new();
    let outside = device.base.join("outside.txt");
    device.run(&format!(
        "ln -s {} link; ln -s {} door; mkdir dir; echo x > my.key; echo x > hook; mkfifo pipe",
        outside.display(),
        device.base.display()
    ));
    for (path, code) in [
        ("source.txt", "not_found"),
        ("missing", "not_found"),
        ("link", "denied"),
        ("door/outside.txt", "denied"),
        ("dir", "invalid_request"),
        ("my.key", "denied"),
        ("pipe", "denied"),
        ("../root", "denied"),
        ("/etc/hosts", "invalid_request"),
    ] {
        // A free name, so that only the source can be the reason.
        let arguments = json!({"grant": "shared", "path": path, "to": "fresh.txt"});
        device.refused("save_result", arguments, code);
    }
    for to in [".git/hooks/pre-commit", ".bashrc", "../out", ".env"] {
        device.refused(
            "save_result",
            json!({"grant": "shared", "path": "hook", "to": to}),
            "denied",
        );
    }
    device.change_policy(|grant| {
        grant["capabilities"] = json!(["read", "run"]);
        grant.as_object_mut().unwrap().remove("changes");
    });
    device.refused("save_result", device.save("hook"), "denied");
    device.change_policy(|grant| {
        grant["programs"] = json!(["/usr/bin/bash"]);
        grant.as_object_mut().unwrap().remove("build");
    });
    for tool in ["save_result", "list_results", "clear_work_area"] {
        let arguments = if tool == "save_result" {
            device.save("hook")
        } else {
            json!({"grant": "shared"})
        };
        device.refused(tool, arguments, "denied");
    }
    assert!(device.says("echo x > a").contains("Read-only"));
}

#[test]
fn clearing_starts_over_and_touches_nothing_else() {
    let device = Device::new();
    device.run(&format!("echo x > made; mkdir -p locked/in; echo x > locked/in/f; ln -s {} door; rm source.txt; chmod 000 locked/in locked", device.base.display()));
    device.ok("clear_work_area", json!({"grant": "shared"}));
    assert_eq!(
        device.says("ls; cat source.txt"),
        "source.txt\nsub\nsource\n"
    );
    assert_eq!(
        fs::read_to_string(device.base.join("outside.txt")).unwrap(),
        "OUTSIDE-MARKER\n"
    );
    assert_eq!(device.real_files(), [".env", "source.txt", "sub"]);
}

#[test]
fn one_command_uses_a_work_area_at_a_time() {
    let device = Device::new();
    let slow = json!({"grant": "shared", "program": "bash", "arguments": ["-c", "touch started; sleep 4"]});
    let mut first = device
        .command("call")
        .args(["start_command", &slow.to_string()])
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let until = Instant::now() + Duration::from_secs(15);
    while !device.base.join("state/work-shared/upper/started").exists() {
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(50));
    }
    device.refused("start_command", slow, "busy");
    device.refused("clear_work_area", json!({"grant": "shared"}), "busy");
    device.refused("save_result", device.save("started"), "busy");
    assert!(first.wait().unwrap().success());
    device.ok("save_result", device.save("started"));
}

#[test]
fn a_full_work_area_stops_the_command() {
    let device = Device::new();
    device.change_policy(|grant| grant["build"]["disk_mb"] = json!(64));
    let answer = device.run("head -c 200M /dev/zero > big; sleep 60");
    assert_eq!(answer["state"], "disk_limit");
    device.refused(
        "start_command",
        json!({"grant": "shared", "program": "bash"}),
        "work_area_full",
    );
    device.ok("clear_work_area", json!({"grant": "shared"}));
    assert_eq!(device.run("true")["exit_code"], 0);
}

#[test]
fn a_work_area_is_never_used_for_another_folder() {
    let device = Device::new();
    device.run("echo x > made");
    fs::create_dir(device.base.join("other")).unwrap();
    device.change_policy(|grant| grant["root"] = json!(device.base.join("other")));
    device.refused(
        "start_command",
        json!({"grant": "shared", "program": "bash"}),
        "work_area_outdated",
    );
    device.ok("clear_work_area", json!({"grant": "shared"}));
    assert_eq!(device.says("ls"), "");
    // The granted folder must not hold the work area itself.
    device.change_policy(|grant| {
        grant["root"] = json!(device.base);
        grant["programs"] = json!(["/usr/bin/bash"]);
        grant["build"] = json!({});
    });
    device.refused(
        "start_command",
        json!({"grant": "shared", "program": "bash"}),
        "denied",
    );
}

#[test]
fn unsafe_build_settings_grant_nothing() {
    let device = Device::new();
    symlink("kit", device.base.join("alias")).unwrap();
    let base = device.base.display();
    for build in [
        json!({"tools": ["relative/kit"]}),
        json!({"tools": ["/home"]}),
        json!({"tools": ["/etc/ssl"]}),
        json!({"tools": ["/proc/self"]}),
        json!({"tools": ["/srv/../etc"]}),
        json!({"tools": ["/srv/app/.ssh"]}),
        json!({"tools": [format!("{base}/shared/sub")]}),
        json!({"tools": [format!("{base}")]}),
        json!({"environment": {"PATH": "/x"}}),
        json!({"environment": {"A B": "x"}}),
        json!({"environment": {"1A": "x"}}),
        json!({"memory_mb": 1}),
        json!({"disk_mb": 1}),
        json!({"network": true}),
    ] {
        device.change_policy(|grant| {
            grant["programs"] = json!(["/usr/bin/bash"]);
            grant["build"] = build.clone();
        });
        device.refused("commander_access", json!({}), "denied");
    }
    device.change_policy(|grant| grant["programs"] = json!([device.base.join("outside.txt")]));
    device.refused("commander_access", json!({}), "denied");
    // So is one that any account can change.
    fs::create_dir(device.base.join("open")).unwrap();
    fs::set_permissions(device.base.join("open"), fs::Permissions::from_mode(0o777)).unwrap();
    device.change_policy(|grant| {
        grant["programs"] = json!(["/usr/bin/bash"]);
        grant["build"]["tools"] = json!([device.base.join("open")]);
    });
    device.refused(
        "start_command",
        json!({"grant": "shared", "program": "bash"}),
        "denied",
    );
    // A tool folder reached through a link is refused when it is used.
    device.change_policy(|grant| {
        grant["programs"] = json!(["/usr/bin/bash"]);
        grant["build"]["tools"] = json!([device.base.join("alias")]);
    });
    device.refused(
        "start_command",
        json!({"grant": "shared", "program": "bash"}),
        "denied",
    );
}
