//! Runs real programs in the real sandbox against made-up files.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use gc_commander::{clock, commands, receipts};
use serde_json::{json, Value};

static NEXT: AtomicU32 = AtomicU32::new(0);

struct Device {
    base: PathBuf,
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: BufReader<ChildStdout>,
}

impl Drop for Device {
    fn drop(&mut self) {
        drop(self.stdin.take());
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.base);
    }
}

impl Device {
    fn new() -> Self {
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        // Kept short: a socket path has a limit of about 100 bytes.
        let base = fs::canonicalize(std::env::temp_dir())
            .unwrap()
            .join(format!("gcc-{}-{number}", std::process::id()));
        fs::create_dir_all(base.join("shared/notes")).unwrap();
        fs::write(base.join("outside.txt"), "OUTSIDE-MARKER\n").unwrap();
        fs::write(base.join("shared/hello.txt"), "hello\n").unwrap();
        fs::write(base.join("shared/notes/plan.md"), "plan\n").unwrap();
        write_policy(&base, &default_policy(&base));
        // The launcher leaves a private file and a folder open, as a careless
        // client might. Neither may reach a command.
        let mut child = Command::new("/usr/bin/bash")
            .args([
                "-c",
                "exec 8<\"$1\" 9<\"$2\"; shift 2; exec \"$@\"",
                "launcher",
            ])
            .arg(base.join("outside.txt"))
            .arg(&base)
            .arg(env!("CARGO_BIN_EXE_gc-commander"))
            .arg("serve")
            .arg("--policy")
            .arg(base.join("policy.json"))
            .arg("--receipts")
            .arg(base.join("receipts.jsonl"))
            // MCP clients commonly pass on very little.
            .env_clear()
            .env("SECRET_MARKER", "ENVIRONMENT-MARKER")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        Self {
            base,
            child,
            stdin,
            stdout,
        }
    }

    fn ask(&mut self, tool: &str, arguments: Value) -> (bool, Value) {
        let request = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {
            "name": tool, "arguments": arguments, "_meta": {
                "io.modelcontextprotocol/protocolVersion": "2026-07-28",
                "io.modelcontextprotocol/clientCapabilities": {}}}});
        writeln!(self.stdin.as_mut().unwrap(), "{request}").unwrap();
        let mut answer = String::new();
        self.stdout.read_line(&mut answer).unwrap();
        let answer: Value = serde_json::from_str(&answer).unwrap();
        let result = &answer["result"];
        let text = result["content"][0]["text"]
            .as_str()
            .unwrap_or_else(|| panic!("{answer}"));
        (
            result["isError"].as_bool().unwrap(),
            serde_json::from_str(text).unwrap(),
        )
    }

    fn ok(&mut self, tool: &str, arguments: Value) -> Value {
        let (is_error, value) = self.ask(tool, arguments);
        assert!(!is_error, "{value}");
        value
    }

    fn refused(&mut self, tool: &str, arguments: Value, code: &str) {
        let (is_error, value) = self.ask(tool, arguments);
        assert!(is_error, "expected a refusal, got {value}");
        assert_eq!(value["error"], code, "{value}");
    }

    fn start(&mut self, script: &str, more: Value) -> Value {
        let mut arguments = json!({"grant": "shared", "program": "bash", "arguments": ["-c", script], "wait_seconds": 5});
        for (name, value) in more.as_object().unwrap() {
            arguments[name] = value.clone();
        }
        self.ok("start_command", arguments)
    }

    /// Run a short script to its end.
    fn run(&mut self, script: &str) -> Value {
        let mut answer = self.start(script, json!({}));
        let until = Instant::now() + Duration::from_secs(30);
        while answer["state"] == "running" && Instant::now() < until {
            answer = self.ok(
                "read_output",
                json!({"command": answer["command"], "wait_seconds": 5}),
            );
        }
        answer
    }

    fn wait_for_end(&mut self, command: &Value, seconds: u64) -> Value {
        let until = Instant::now() + Duration::from_secs(seconds);
        loop {
            let answer = self.ok(
                "read_output",
                json!({"command": command, "wait_seconds": 1}),
            );
            if answer["state"] != "running" {
                return answer;
            }
            assert!(Instant::now() < until, "still running: {answer}");
        }
    }
}

fn default_policy(base: &std::path::Path) -> Value {
    json!({
        "schema": 1,
        "device_label": "Test device",
        "grants": [{
            "id": "shared",
            "root": base.join("shared"),
            "capabilities": ["list", "read", "run"],
            "programs": ["/usr/bin/bash", "/usr/bin/cat"],
            "expires_at": clock::format_utc(clock::now() + 3_600)
        }]
    })
}

fn write_policy(base: &std::path::Path, policy: &Value) {
    let path = base.join("policy.json");
    let fresh = base.join("policy.new");
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&fresh)
        .unwrap();
    file.write_all(policy.to_string().as_bytes()).unwrap();
    fs::rename(fresh, path).unwrap();
}

/// A sleep time that no other test run on this computer uses.
fn mark(seconds: u32) -> String {
    format!("{seconds}.{}", std::process::id())
}

/// Processes on the whole computer whose command line holds the marker.
fn processes(marker: &str) -> usize {
    fs::read_dir("/proc")
        .unwrap()
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .bytes()
                .all(|b| b.is_ascii_digit())
        })
        .filter(|entry| {
            let line = fs::read(entry.path().join("cmdline")).unwrap_or_default();
            // Only the sleeping programs, not the launchers that name them.
            line.starts_with(b"sleep\0") && String::from_utf8_lossy(&line).contains(marker)
        })
        .count()
}

fn wait_until(what: &str, seconds: u64, check: impl Fn() -> bool) {
    let until = Instant::now() + Duration::from_secs(seconds);
    while !check() {
        assert!(Instant::now() < until, "timed out: {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

// Approved programs work.

#[test]
fn runs_an_approved_program_and_returns_its_output() {
    let mut device = Device::new();
    let answer = device.ok("start_command", json!({"grant": "shared", "program": "/usr/bin/cat", "arguments": ["hello.txt"], "wait_seconds": 5}));
    assert_eq!(
        (&answer["state"], &answer["exit_code"]),
        (&json!("finished"), &json!(0))
    );
    assert_eq!(answer["text"], "hello\n");
    let answer = device.run("echo out; echo err >&2; exit 7");
    assert_eq!(answer["exit_code"], 7);
    assert_eq!(answer["text"], "out\nerr\n");
    let answer = device.start("pwd; ls", json!({"folder": "notes"}));
    assert_eq!(answer["text"], "/work/notes\nplan.md\n");
}

#[test]
fn output_comes_in_pages_without_splitting_characters() {
    let mut device = Device::new();
    let first = device.run("for i in 1 2 3 4 5; do printf 'é€😀'; done");
    let whole = "é€😀".repeat(5);
    assert_eq!(first["text"], whole);
    let (mut offset, mut text) = (json!(0), String::new());
    loop {
        let page = device.ok(
            "read_output",
            json!({"command": first["command"], "offset": offset, "limit": 5}),
        );
        text.push_str(page["text"].as_str().unwrap());
        offset = page["next_offset"].clone();
        if page["more_ready"] == false {
            break;
        }
    }
    assert_eq!(text, whole);
}

#[test]
fn a_flood_of_output_is_cut_and_never_blocks() {
    let mut device = Device::new();
    let answer = device.start(
        "head -c 20000000 /dev/zero | tr '\\0' x; echo done >&2",
        json!({}),
    );
    let ended = device.wait_for_end(&answer["command"], 30);
    assert_eq!(ended["exit_code"], 0);
    assert_eq!(ended["output_cut"], true);
    let last = device.ok(
        "read_output",
        json!({"command": answer["command"], "offset": 8 * 1024 * 1024}),
    );
    assert_eq!(last["text"], "");
}

// Commands cannot reach anything else.

#[test]
fn sees_only_the_grant_and_system_programs() {
    let mut device = Device::new();
    let outside = device.base.join("outside.txt");
    let script = format!(
        "cat {} ../outside.txt /etc/passwd /etc/shadow; ls /; ls /home /root /run /var /sys",
        outside.display()
    );
    let text = device.run(&script)["text"].as_str().unwrap().to_owned();
    assert!(
        !text.contains("OUTSIDE-MARKER") && !text.contains("root:"),
        "{text}"
    );
    let listed: Vec<&str> = text.lines().filter(|line| !line.contains(' ')).collect();
    assert_eq!(
        listed,
        ["bin", "dev", "etc", "lib", "lib64", "proc", "sbin", "tmp", "usr", "work"],
        "{text}"
    );
}

#[test]
fn starts_clean_without_secrets_privileges_or_open_files() {
    let mut device = Device::new();
    let text = device.run("env; ls /proc/self/fd | wc -l; grep -E 'NoNewPrivs|CapEff' /proc/self/status; ls -d /proc/[0-9]* | wc -l; unshare -U true && echo NESTED; cat <&8; cat /proc/self/fd/9/outside.txt")
        ["text"].as_str().unwrap().to_owned();
    for private in [
        "ENVIRONMENT-MARKER",
        "OUTSIDE-MARKER",
        "DBUS",
        "XDG",
        "NESTED",
    ] {
        assert!(!text.contains(private), "{text}");
    }
    assert!(
        text.contains("CapEff:\t0000000000000000") && text.contains("NoNewPrivs:\t1"),
        "{text}"
    );
    let numbers: Vec<u32> = text.lines().filter_map(|line| line.parse().ok()).collect();
    assert_eq!(
        numbers[0], 4,
        "stdin, stdout, stderr and the listing itself: {text}"
    );
    assert!(numbers[1] <= 6, "only its own processes: {text}");
}

#[test]
fn cannot_change_the_owners_files() {
    let mut device = Device::new();
    let text = device.run("echo x > hello.txt; echo x > new.txt; rm hello.txt; mkdir made; touch /usr/x /x; chmod 777 hello.txt; echo fine > /tmp/a && cat /tmp/a")
        ["text"].as_str().unwrap().to_owned();
    assert!(text.ends_with("fine\n"), "{text}");
    assert_eq!(
        fs::read_to_string(device.base.join("shared/hello.txt")).unwrap(),
        "hello\n"
    );
    assert_eq!(fs::read_dir(device.base.join("shared")).unwrap().count(), 2);
    assert_eq!(
        device.run("ls /tmp")["text"],
        "",
        "each command starts with an empty /tmp"
    );
}

#[test]
fn has_no_network() {
    let mut device = Device::new();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    assert!(
        std::net::TcpStream::connect(("127.0.0.1", port)).is_ok(),
        "the test server must be reachable"
    );
    let script = format!("(exec 3<>/dev/tcp/127.0.0.1/{port}) && echo REACHED; tail -n +3 /proc/net/dev | cut -d: -f1 | tr -d ' '");
    let text = device.run(&script)["text"].as_str().unwrap().to_owned();
    assert!(!text.contains("REACHED"), "{text}");
    assert_eq!(text.lines().last(), Some("lo"), "{text}");
}

#[test]
fn protected_names_and_sockets_are_covered() {
    let mut device = Device::new();
    let shared = device.base.join("shared");
    fs::create_dir_all(shared.join("notes/.ssh")).unwrap();
    for name in [".env", "notes/.ssh/config", "notes/server.key", "Diary.txt"] {
        fs::write(shared.join(name), "HIDDEN-MARKER\n").unwrap();
    }
    std::os::unix::fs::symlink(".env", shared.join("innocent")).unwrap();
    let mut policy = default_policy(&device.base);
    policy["deny_names"] = json!(["diary.txt"]);
    write_policy(&device.base, &policy);
    let socket = shared.join("control.sock");
    let _listener = UnixListener::bind(&socket).unwrap();
    let connect =
        "import socket,sys; socket.socket(socket.AF_UNIX).connect(sys.argv[1]); print('REACHED')";
    let outside = Command::new("/usr/bin/python3")
        .args(["-c", connect])
        .arg(&socket)
        .output()
        .unwrap();
    assert_eq!(
        outside.stdout, b"REACHED\n",
        "the socket must work outside the sandbox"
    );

    let script = format!("cat .env innocent Diary.txt notes/server.key notes/.ssh/config; ls -A notes/.ssh; grep -r HIDDEN . ; python3 -c \"{connect}\" control.sock; cat hello.txt");
    let text = device.run(&script)["text"].as_str().unwrap().to_owned();
    assert!(
        !text.contains("HIDDEN-MARKER") && !text.contains("REACHED"),
        "{text}"
    );
    assert!(
        text.ends_with("hello\n"),
        "ordinary files still work: {text}"
    );
}

#[test]
fn memory_and_process_count_are_limited() {
    let mut device = Device::new();
    let answer =
        device.run("python3 -c 'x = bytearray(1500 * 1024 * 1024); print(\"ALLOCATED\")'; true");
    assert!(
        !answer["text"].as_str().unwrap().contains("ALLOCATED"),
        "{answer}"
    );
    let text = device.run("for i in $(seq 400); do sleep 3 & done 2>&1 | head -3; echo end")
        ["text"]
        .to_string();
    assert!(text.contains("fork"), "{text}");
}

// Only what the owner approved, for as long as they approve it.

#[test]
fn only_approved_programs_and_grants_run() {
    let mut device = Device::new();
    let ask = |program: &str| json!({"grant": "shared", "program": program});
    for program in [
        "python3",
        "/usr/bin/python3",
        "/bin/bash",
        "../bin/bash",
        "bash -c id",
        "",
    ] {
        device.refused("start_command", ask(program), "denied");
    }
    device.refused(
        "start_command",
        json!({"grant": "other", "program": "bash"}),
        "denied",
    );
    device.refused(
        "start_command",
        json!({"grant": "shared", "program": "bash", "folder": "../.."}),
        "denied",
    );
    device.refused(
        "start_command",
        json!({"grant": "shared", "program": "bash", "folder": "missing"}),
        "not_found",
    );
    device.refused(
        "start_command",
        json!({"grant": "shared", "program": "bash", "seconds": 9_999}),
        "invalid_request",
    );
    device.refused(
        "start_command",
        json!({"grant": "shared", "program": "bash", "arguments": ["a\0b"]}),
        "invalid_request",
    );
    device.refused("read_output", json!({"command": "c99"}), "not_found");
    let mut policy = default_policy(&device.base);
    policy["grants"][0]["capabilities"] = json!(["list", "read"]);
    policy["grants"][0]["programs"] = json!([]);
    write_policy(&device.base, &policy);
    device.refused("start_command", ask("bash"), "denied");
}

#[test]
fn unsafe_command_policies_grant_nothing() {
    let mut device = Device::new();
    for (capabilities, programs) in [
        (json!(["run"]), json!(["/usr/bin/cat"])),
        (json!(["read", "run"]), json!([])),
        (json!(["read"]), json!(["/usr/bin/cat"])),
        (json!(["read", "run"]), json!(["cat"])),
        (json!(["read", "run"]), json!(["/home/someone/tool"])),
        (json!(["read", "run"]), json!(["/usr/../home/someone/tool"])),
        (json!(["read", "run"]), json!(["/usr/"])),
    ] {
        let mut policy = default_policy(&device.base);
        policy["grants"][0]["capabilities"] = capabilities;
        policy["grants"][0]["programs"] = programs;
        write_policy(&device.base, &policy);
        device.refused("commander_access", json!({}), "denied");
    }
}

#[test]
fn stopping_ends_everything_the_command_started() {
    let mut device = Device::new();
    let answer = device.start(
        &"sleep N & (sleep N &) ; setsid sleep N & wait".replace('N', &mark(7101)),
        json!({"wait_seconds": 0, "seconds": 600}),
    );
    wait_until("three sleepers", 15, || processes(&mark(7101)) == 3);
    let stopped = device.ok("stop_command", json!({"command": answer["command"]}));
    assert_eq!(stopped["state"], "stopped");
    wait_until("no sleepers", 5, || processes(&mark(7101)) == 0);
    let again = device.ok("stop_command", json!({"command": answer["command"]}));
    assert_eq!(again["state"], "stopped");
}

#[test]
fn stopping_can_be_tied_to_one_grant() {
    let mut device = Device::new();
    let answer = device.start("sleep 60", json!({"wait_seconds": 0, "seconds": 600}));
    let stop = |grant: &str| json!({"command": answer["command"], "grant": grant});
    device.refused("stop_command", stop("other"), "not_found");
    let still = device.ok("read_output", json!({"command": answer["command"]}));
    assert_eq!(still["state"], "running");
    assert_eq!(
        device.ok("stop_command", stop("shared"))["state"],
        "stopped"
    );
}

#[test]
fn the_time_limit_ends_a_command() {
    let mut device = Device::new();
    let answer = device.start(
        &format!("echo before; sleep {}", mark(7202)),
        json!({"wait_seconds": 0, "seconds": 2}),
    );
    let ended = device.wait_for_end(&answer["command"], 15);
    assert_eq!(
        (&ended["state"], &ended["exit_code"]),
        (&json!("time_limit"), &Value::Null)
    );
    assert_eq!(processes(&mark(7202)), 0);
}

#[test]
fn ending_access_stops_running_commands() {
    let mut device = Device::new();
    let answer = device.start(
        &format!("sleep {}", mark(7303)),
        json!({"wait_seconds": 0, "seconds": 600}),
    );
    wait_until("the sleeper", 15, || processes(&mark(7303)) == 1);
    let mut policy = default_policy(&device.base);
    policy["disabled"] = json!(true);
    write_policy(&device.base, &policy);
    wait_until("no sleeper", 10, || processes(&mark(7303)) == 0);
    device.refused(
        "read_output",
        json!({"command": answer["command"]}),
        "denied",
    );
    write_policy(&device.base, &default_policy(&device.base));
    let ended = device.ok(
        "read_output",
        json!({"command": answer["command"], "wait_seconds": 2}),
    );
    assert_eq!(ended["state"], "access_ended");
}

#[test]
fn commands_end_when_commander_does() {
    for kill in [false, true] {
        let mut device = Device::new();
        device.start(
            &format!("sleep {}", mark(7404)),
            json!({"wait_seconds": 0, "seconds": 600}),
        );
        wait_until("the sleeper", 15, || processes(&mark(7404)) == 1);
        if kill {
            device.child.kill().unwrap();
        }
        drop(device);
        wait_until("no sleeper", 10, || processes(&mark(7404)) == 0);
    }
}

#[test]
fn too_many_commands_at_once_are_refused() {
    let mut device = Device::new();
    for _ in 0..commands::MAX_RUNNING {
        device.start("sleep 60", json!({"wait_seconds": 0}));
    }
    device.refused(
        "start_command",
        json!({"grant": "shared", "program": "bash"}),
        "busy",
    );
    device.ok("stop_command", json!({"command": "c1"}));
    device.start("true", json!({}));
}

// Records.

#[test]
fn receipts_show_what_ran_and_how_it_ended() {
    let mut device = Device::new();
    device.run("echo OUTPUT-MARKER; exit 3");
    device.refused(
        "start_command",
        json!({"grant": "shared", "program": "python3"}),
        "denied",
    );
    let log = fs::read_to_string(device.base.join("receipts.jsonl")).unwrap();
    let lines: Vec<Value> = log
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let short = |line: &Value| {
        format!(
            "{} {} {}",
            line["tool"].as_str().unwrap(),
            line["target"].as_str().unwrap(),
            line["outcome"].as_str().unwrap()
        )
    };
    assert_eq!(
        short(&lines[0]),
        "start_command .: /usr/bin/bash -c echo OUTPUT-MARKER; exit 3 ok"
    );
    assert_eq!(short(&lines[1]), "command_ended c1 exit_3");
    assert_eq!(short(lines.last().unwrap()), "start_command python3 denied");
    receipts::verify(&device.base.join("receipts.jsonl")).unwrap();
}

#[test]
fn nothing_starts_when_the_receipt_cannot_be_kept() {
    let mut device = Device::new();
    fs::create_dir(device.base.join("receipts.jsonl")).unwrap();
    device.refused("start_command", json!({"grant": "shared", "program": "bash", "arguments": ["-c", format!("sleep {}", mark(7505))], "wait_seconds": 0}), "unavailable");
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(processes(&mark(7505)), 0);
}

#[test]
fn old_or_unknown_sandbox_versions_are_refused() {
    for good in [
        "bubblewrap 0.12.0\n",
        "bubblewrap 0.12.3",
        "bubblewrap 1.0.0",
    ] {
        assert!(commands::recent_enough(good), "{good}");
    }
    for bad in [
        "bubblewrap 0.11.9",
        "bubblewrap 0.9.0",
        "bubblewrap 0.12",
        "bubblewrap 0.12.0-dirty",
        "0.12.0",
        "",
        "bwrap 0.12.0",
        "bubblewrap 0.12.0.1",
    ] {
        assert!(!commands::recent_enough(bad), "{bad}");
    }
}
