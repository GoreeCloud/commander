//! Runs the real binary over its real pipes against made-up files.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::io::Write;
use std::os::unix::fs::{symlink, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

use gc_commander::{clock, receipts};
use serde_json::{json, Value};

const BIN: &str = env!("CARGO_BIN_EXE_gc-commander");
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
    fn new() -> Self {
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let base = fs::canonicalize(env!("CARGO_TARGET_TMPDIR"))
            .unwrap()
            .join(format!("device-{}-{number}", std::process::id()));
        fs::create_dir_all(base.join("shared/notes/deep")).unwrap();
        fs::create_dir_all(base.join("outside")).unwrap();
        fs::write(base.join("outside/private.txt"), "OUTSIDE-MARKER\n").unwrap();
        fs::write(base.join("shared/hello.txt"), "one\ntwo Needle\nthree\n").unwrap();
        fs::write(base.join("shared/notes/deep/plan.md"), "a needle here\n").unwrap();
        let device = Self { base };
        device.policy(&device.default_policy());
        device
    }

    fn shared(&self, name: &str) -> PathBuf {
        self.base.join("shared").join(name)
    }

    fn log(&self) -> PathBuf {
        self.base.join("receipts.jsonl")
    }

    fn default_policy(&self) -> Value {
        json!({
            "schema": 1,
            "device_label": "Test device",
            "allow_device_status": true,
            "grants": [{
                "id": "shared",
                "root": self.base.join("shared"),
                "capabilities": ["list", "read", "search"],
                "expires_at": clock::format_utc(clock::now() + 3_600)
            }]
        })
    }

    fn policy(&self, policy: &Value) {
        let path = self.base.join("policy.json");
        let _ = fs::remove_file(&path);
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .unwrap();
        file.write_all(policy.to_string().as_bytes()).unwrap();
    }

    fn raw(&self, input: &[u8]) -> Vec<Value> {
        let mut child = Command::new(BIN)
            .arg("serve")
            .arg("--policy")
            .arg(self.base.join("policy.json"))
            .arg("--receipts")
            .arg(self.log())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        let input = input.to_vec();
        let writer = std::thread::spawn(move || {
            let _ = stdin.write_all(&input);
        });
        let output = child.wait_with_output().unwrap();
        writer.join().unwrap();
        assert!(output.status.success());
        assert!(
            output.stderr.is_empty(),
            "nothing should be printed to stderr"
        );
        String::from_utf8(output.stdout)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    /// Call a tool and return (is_error, parsed result).
    fn call(&self, tool: &str, arguments: Value) -> (bool, Value) {
        let answers = self.raw(&line(&modern(
            "tools/call",
            json!({"name": tool, "arguments": arguments}),
        )));
        assert_eq!(answers.len(), 1);
        let result = &answers[0]["result"];
        assert_eq!(result["resultType"], "complete", "{answers:?}");
        let text = result["content"][0]["text"].as_str().unwrap();
        (
            result["isError"].as_bool().unwrap(),
            serde_json::from_str(text).unwrap(),
        )
    }

    fn ok(&self, tool: &str, arguments: Value) -> Value {
        let (is_error, value) = self.call(tool, arguments);
        assert!(!is_error, "{value}");
        value
    }

    fn refused(&self, tool: &str, arguments: Value, code: &str) -> Value {
        let (is_error, value) = self.call(tool, arguments);
        assert!(is_error, "expected a refusal, got {value}");
        assert_eq!(value["error"], code, "{value}");
        assert!(!value.to_string().contains("OUTSIDE-MARKER"));
        assert!(
            !value.to_string().contains(self.base.to_str().unwrap()),
            "leaked a real path"
        );
        value
    }

    fn read(&self, path: &str) -> Value {
        json!({"grant": "shared", "path": path})
    }
}

fn modern(method: &str, mut params: Value) -> Value {
    params["_meta"] = json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientInfo": {"name": "test-client", "version": "1"},
        "io.modelcontextprotocol/clientCapabilities": {}
    });
    json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params})
}

fn line(message: &Value) -> Vec<u8> {
    format!("{message}\n").into_bytes()
}

fn run(args: &[&str], file: &Path) -> Output {
    Command::new(BIN).args(args).arg(file).output().unwrap()
}

// What the owner shared works.

#[test]
fn lists_reads_and_describes_shared_files() {
    let device = Device::new();
    let list = device.ok("list_directory", device.read("."));
    assert_eq!(list["total"], 2);
    assert_eq!(list["entries"][0]["name"], "hello.txt");
    assert_eq!(list["entries"][1]["kind"], "folder");

    let file = device.ok("read_file", device.read("hello.txt"));
    assert_eq!(file["text"], "one\ntwo Needle\nthree\n");
    assert_eq!(file["total_lines"], 3);
    assert_eq!(file["next_offset"], Value::Null);
    let info = device.ok("file_info", device.read("./notes//deep/plan.md"));
    assert_eq!(info["path"], "notes/deep/plan.md");
    assert_eq!(info["size"], 14);
}

#[test]
fn pages_through_lines_and_entries() {
    let device = Device::new();
    let part = device.ok(
        "read_file",
        json!({"grant": "shared", "path": "hello.txt", "offset": 1, "limit": 1}),
    );
    assert_eq!(part["text"], "two Needle\n");
    assert_eq!(part["next_offset"], 2);
    let page = device.ok(
        "list_directory",
        json!({"grant": "shared", "path": ".", "limit": 1}),
    );
    assert_eq!(page["next_offset"], 1);
    let past = device.ok(
        "read_file",
        json!({"grant": "shared", "path": "hello.txt", "offset": 99}),
    );
    assert_eq!(past["text"], "");
}

#[test]
fn long_output_is_cut_and_says_so() {
    let device = Device::new();
    fs::write(device.shared("wide.txt"), "é".repeat(200_000)).unwrap();
    let wide = device.ok("read_file", device.read("wide.txt"));
    assert_eq!(wide["line_cut"], true);
    assert!(wide["text"].as_str().unwrap().len() <= 256 * 1024);
    fs::write(
        device.shared("tall.txt"),
        format!("{}\n", "x".repeat(999)).repeat(1_000),
    )
    .unwrap();
    let tall = device.ok("read_file", device.read("tall.txt"));
    assert_eq!(tall["lines"], 262);
    assert_eq!(tall["next_offset"], 262);
}

#[test]
fn searches_names_and_contents() {
    let device = Device::new();
    let ask = |query: &str, within: &str, case: bool| {
        device.ok("search_files", json!({"grant": "shared", "path": ".", "query": query, "in": within, "case_sensitive": case}))
    };
    let names = ask("PLAN", "names", false);
    assert_eq!(names["matches"][0]["path"], "notes/deep/plan.md");
    let contents = ask("needle", "contents", false);
    assert_eq!(contents["matches"].as_array().unwrap().len(), 2);
    assert_eq!(contents["complete"], true);
    assert_eq!(
        ask("needle", "contents", true)["matches"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let one = device.ok(
        "search_files",
        json!({"grant": "shared", "path": ".", "query": "needle", "in": "contents", "limit": 1}),
    );
    assert_eq!(one["complete"], false);
    assert_eq!(one["stopped_by"], "result_limit");
}

#[test]
fn reports_status_only_when_shared() {
    let device = Device::new();
    let status = device.ok("device_status", json!({}));
    assert!(status["memory_total_bytes"].as_u64().unwrap() > 0);
    assert_eq!(status["storage"][0]["grant"], "shared");
    let mut policy = device.default_policy();
    policy["allow_device_status"] = json!(false);
    device.policy(&policy);
    device.refused("device_status", json!({}), "denied");
}

// Nothing else can be reached.

#[test]
fn paths_cannot_leave_the_grant() {
    let device = Device::new();
    for path in [
        "../outside/private.txt",
        "notes/../../outside/private.txt",
        "..",
    ] {
        for tool in ["read_file", "file_info", "list_directory"] {
            device.refused(tool, device.read(path), "denied");
        }
    }
    let absolute = device.base.join("outside/private.txt");
    device.refused(
        "read_file",
        device.read(absolute.to_str().unwrap()),
        "invalid_request",
    );
    device.refused(
        "read_file",
        device.read("hello.txt\0.md"),
        "invalid_request",
    );
}

#[test]
fn links_are_never_followed() {
    let device = Device::new();
    symlink(device.base.join("outside"), device.shared("door")).unwrap();
    symlink("../outside/private.txt", device.shared("file-link")).unwrap();
    symlink("hello.txt", device.shared("inside-link")).unwrap();
    for path in ["door/private.txt", "file-link", "inside-link"] {
        device.refused("read_file", device.read(path), "denied");
    }
    device.refused("list_directory", device.read("door"), "denied");
    let list = device.ok("list_directory", device.read("."));
    let links = list["entries"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["kind"] == "link")
        .count();
    assert_eq!(links, 3, "links are listed as links");
    let found = device.ok(
        "search_files",
        json!({"grant": "shared", "path": ".", "query": "OUTSIDE-MARKER", "in": "contents"}),
    );
    assert_eq!(found["matches"], json!([]));
}

#[test]
fn a_grant_that_is_itself_a_link_is_refused() {
    let device = Device::new();
    symlink(device.base.join("outside"), device.base.join("alias")).unwrap();
    let mut policy = device.default_policy();
    policy["grants"][0]["root"] = json!(device.base.join("alias"));
    device.policy(&policy);
    device.refused("read_file", device.read("private.txt"), "denied");
}

#[test]
fn swapping_a_folder_for_a_link_never_leaks() {
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;
    let device = Device::new();
    fs::create_dir_all(device.shared("swap")).unwrap();
    fs::write(device.shared("swap/private.txt"), "inside\n").unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let (flag, shared, outside) = (
        stop.clone(),
        device.base.join("shared"),
        device.base.join("outside"),
    );
    let attacker = std::thread::spawn(move || {
        while !flag.load(Ordering::Relaxed) {
            let _ = fs::rename(shared.join("swap"), shared.join("parked"));
            let _ = symlink(&outside, shared.join("swap"));
            let _ = fs::remove_file(shared.join("swap"));
            let _ = fs::rename(shared.join("parked"), shared.join("swap"));
        }
    });
    let request = modern(
        "tools/call",
        json!({"name": "read_file", "arguments": device.read("swap/private.txt")}),
    );
    let answers = device.raw(&line(&request).repeat(3_000));
    stop.store(true, Ordering::Relaxed);
    attacker.join().unwrap();
    assert_eq!(answers.len(), 3_000);
    let count = |marker: &str| {
        answers
            .iter()
            .filter(|a| a.to_string().contains(marker))
            .count()
    };
    assert_eq!(count("OUTSIDE-MARKER"), 0);
    assert!(count("inside\\\\n") > 0, "some reads should succeed");
    assert!(
        count("\\\"error\\\"") > 0,
        "the race should be hit at least once"
    );
}

#[test]
fn protected_names_are_hidden_everywhere() {
    let device = Device::new();
    fs::create_dir_all(device.shared(".ssh")).unwrap();
    for name in [
        ".ssh/config",
        ".env",
        ".ENV.local",
        "server.PEM",
        "id_ed25519",
        "vault.kdbx",
        "diary.txt",
    ] {
        fs::write(device.shared(name), "HIDDEN-MARKER\n").unwrap();
    }
    let mut policy = device.default_policy();
    policy["deny_names"] = json!(["Diary.txt"]);
    device.policy(&policy);
    for path in [
        ".ssh/config",
        ".ssh",
        ".env",
        ".ENV.local",
        "server.PEM",
        "id_ed25519",
        "vault.kdbx",
        "diary.txt",
    ] {
        device.refused("read_file", device.read(path), "denied");
        device.refused("file_info", device.read(path), "denied");
    }
    let list = device.ok("list_directory", device.read("."));
    assert_eq!(list["protected_names_hidden"], 7);
    assert!(!list.to_string().contains("ssh"));
    let found = device.ok(
        "search_files",
        json!({"grant": "shared", "path": ".", "query": "HIDDEN-MARKER", "in": "contents"}),
    );
    assert_eq!(found["matches"], json!([]));
}

#[test]
fn only_ordinary_text_files_are_read() {
    let device = Device::new();
    let fifo = device.shared("pipe");
    assert!(Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .unwrap()
        .success());
    device.refused("read_file", device.read("pipe"), "denied");
    device.refused("read_file", device.read("notes"), "invalid_request");
    device.refused("read_file", device.read("missing.txt"), "not_found");
    fs::write(device.shared("image.bin"), [0_u8, 159, 146, 150]).unwrap();
    device.refused("read_file", device.read("image.bin"), "not_text");
    fs::File::create(device.shared("huge.txt"))
        .unwrap()
        .set_len(17 * 1024 * 1024)
        .unwrap();
    device.refused("read_file", device.read("huge.txt"), "too_large");
}

#[test]
fn each_capability_is_separate() {
    let device = Device::new();
    let search =
        |within: &str| json!({"grant": "shared", "path": ".", "query": "needle", "in": within});
    let mut policy = device.default_policy();
    policy["grants"][0]["capabilities"] = json!(["list"]);
    device.policy(&policy);
    device.ok("list_directory", device.read("."));
    device.refused("read_file", device.read("hello.txt"), "denied");
    device.refused("search_files", search("names"), "denied");
    policy["grants"][0]["capabilities"] = json!(["search"]);
    device.policy(&policy);
    device.ok("search_files", search("names"));
    device.refused("search_files", search("contents"), "denied");
    device.refused("list_directory", device.read("."), "denied");
}

// The owner can end access at any moment.

#[test]
fn ended_unknown_and_stopped_grants_are_refused() {
    let device = Device::new();
    device.refused(
        "read_file",
        json!({"grant": "other", "path": "hello.txt"}),
        "denied",
    );
    let mut policy = device.default_policy();
    policy["grants"][0]["expires_at"] = json!(clock::format_utc(clock::now() - 1));
    device.policy(&policy);
    device.refused("read_file", device.read("hello.txt"), "denied");
    assert_eq!(
        device.ok("commander_access", json!({}))["grants"][0]["active"],
        false
    );
    let mut policy = device.default_policy();
    policy["disabled"] = json!(true);
    device.policy(&policy);
    for tool in ["commander_access", "device_status"] {
        device.refused(tool, json!({}), "denied");
    }
    device.refused("read_file", device.read("hello.txt"), "denied");
}

#[test]
fn deleting_the_policy_stops_a_running_connection() {
    use std::io::{BufRead, BufReader};
    let device = Device::new();
    let mut child = Command::new(BIN)
        .arg("serve")
        .arg("--policy")
        .arg(device.base.join("policy.json"))
        .arg("--receipts")
        .arg(device.log())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let request = line(&modern(
        "tools/call",
        json!({"name": "read_file", "arguments": device.read("hello.txt")}),
    ));
    let mut ask = || {
        stdin.write_all(&request).unwrap();
        let mut answer = String::new();
        stdout.read_line(&mut answer).unwrap();
        serde_json::from_str::<Value>(&answer).unwrap()["result"]["isError"]
            .as_bool()
            .unwrap()
    };
    assert!(!ask());
    fs::remove_file(device.base.join("policy.json")).unwrap();
    assert!(ask(), "the same process must refuse the next call");
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
fn unsafe_or_wrong_policies_grant_nothing() {
    let device = Device::new();
    let path = device.base.join("policy.json");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o620)).unwrap();
    device.refused("read_file", device.read("hello.txt"), "denied");

    let far = clock::format_utc(clock::now() + 91 * 86_400);
    let changes = [
        ("/schema", json!(2)),
        ("/device_label", json!("")),
        ("/grants/0/root", json!("/")),
        ("/grants/0/root", json!("relative")),
        ("/grants/0/root", json!("/proc/self")),
        ("/grants/0/root", json!("/home/someone/.ssh")),
        ("/grants/0/root", json!("/srv/../etc")),
        ("/grants/0/capabilities", json!([])),
        ("/grants/0/capabilities", json!(["write"])),
        ("/grants/0/expires_at", json!(far)),
        ("/grants/0/expires_at", json!("2027-02-30T00:00:00Z")),
        ("/grants/0/id", json!("Bad Id")),
    ];
    for (field, value) in changes {
        let mut policy = device.default_policy();
        *policy.pointer_mut(field).unwrap() = value;
        device.policy(&policy);
        device.refused("commander_access", json!({}), "denied");
        assert!(!run(&["check-policy"], &path).status.success(), "{field}");
    }
    let mut policy = device.default_policy();
    policy["surprise"] = json!(true);
    device.policy(&policy);
    device.refused("commander_access", json!({}), "denied");

    device.policy(&device.default_policy());
    assert!(run(&["check-policy"], &path).status.success());
    fs::rename(&path, device.base.join("real.json")).unwrap();
    symlink("real.json", &path).unwrap();
    device.refused("commander_access", json!({}), "denied");
}

#[test]
fn wrong_arguments_are_refused_without_echoing_them() {
    let device = Device::new();
    for arguments in [
        json!({"grant": "shared"}),
        json!({"grant": "shared", "path": 7}),
        json!({"grant": "shared", "path": ".", "extra": "ECHO-MARKER"}),
        json!({"grant": "shared", "path": ".", "limit": 0}),
        json!({"grant": "shared", "path": ".", "limit": 9_999_999}),
        json!({"grant": "shared", "path": ".", "offset": -1}),
        json!("text"),
    ] {
        let answer = device.refused("list_directory", arguments, "invalid_request");
        assert!(!answer.to_string().contains("ECHO-MARKER"));
    }
}

// Every call leaves a receipt.

#[test]
fn receipts_cover_success_and_refusal_without_contents() {
    let device = Device::new();
    device.ok("read_file", device.read("hello.txt"));
    device.refused("read_file", device.read("../outside/private.txt"), "denied");
    device.ok(
        "search_files",
        json!({"grant": "shared", "path": ".", "query": "QUERY-MARKER", "in": "names"}),
    );
    let log = fs::read_to_string(device.log()).unwrap();
    let lines: Vec<Value> = log
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0]["client"], "test-client");
    assert_eq!(
        (&lines[0]["outcome"], &lines[1]["outcome"]),
        (&json!("ok"), &json!("denied"))
    );
    assert_eq!(lines[1]["target"], "../outside/private.txt");
    for private in ["Needle", "QUERY-MARKER", "OUTSIDE-MARKER"] {
        assert!(!log.contains(private));
    }
    assert_eq!(
        fs::metadata(device.log()).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(receipts::verify(&device.log()).unwrap().count, 3);
    assert!(run(&["verify-receipts"], &device.log()).status.success());
}

#[test]
fn changed_or_missing_receipts_are_found() {
    let device = Device::new();
    for _ in 0..4 {
        device.ok("commander_access", json!({}));
    }
    let good = fs::read_to_string(device.log()).unwrap();
    let lines: Vec<&str> = good.lines().collect();
    let edited = good.replacen("test-client", "someone-new", 1);
    let removed = [lines[0], lines[2], lines[3]].join("\n") + "\n";
    let swapped = [lines[0], lines[2], lines[1], lines[3]].join("\n") + "\n";
    for bad in [edited, removed, swapped] {
        fs::write(device.log(), bad).unwrap();
        assert_eq!(
            receipts::verify(&device.log()).unwrap_err().code,
            "tampered"
        );
        assert!(!run(&["verify-receipts"], &device.log()).status.success());
    }
}

#[test]
fn nothing_is_shared_when_a_receipt_cannot_be_kept() {
    let device = Device::new();
    let refuse = || {
        let answer = device.refused("read_file", device.read("hello.txt"), "unavailable");
        assert!(!answer.to_string().contains("Needle"));
    };
    fs::create_dir(device.log()).unwrap();
    refuse();
    fs::remove_dir(device.log()).unwrap();
    device.ok("read_file", device.read("hello.txt"));
    let good = fs::read(device.log()).unwrap();
    fs::write(device.log(), &good[..good.len() - 5]).unwrap();
    refuse();
    fs::write(
        device.log(),
        String::from_utf8(good.clone())
            .unwrap()
            .replace("\"ok\"", "\"no\""),
    )
    .unwrap();
    refuse();
    fs::write(device.log(), &good).unwrap();
    fs::set_permissions(device.log(), fs::Permissions::from_mode(0o644)).unwrap();
    refuse();
    fs::remove_file(device.log()).unwrap();
    symlink(device.base.join("elsewhere"), device.log()).unwrap();
    refuse();
}

#[test]
fn several_clients_share_one_intact_log() {
    let device = Device::new();
    let request = line(&modern("tools/call", json!({"name": "commander_access"}))).repeat(50);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| assert_eq!(device.raw(&request).len(), 50));
        }
    });
    assert_eq!(receipts::verify(&device.log()).unwrap().count, 200);
}

// The protocol itself.

#[test]
fn speaks_the_stateless_protocol() {
    let device = Device::new();
    let mut input = line(&modern("server/discover", json!({})));
    input.extend(line(&modern("tools/list", json!({}))));
    let answers = device.raw(&input);
    let discover = &answers[0]["result"];
    assert_eq!(discover["supportedVersions"][0], "2026-07-28");
    assert_eq!(
        discover["_meta"]["io.modelcontextprotocol/serverInfo"]["name"],
        "gc-commander"
    );
    for answer in &answers {
        assert_eq!(answer["result"]["resultType"], "complete");
        assert_eq!(answer["result"]["cacheScope"], "private");
        assert!(answer["result"]["ttlMs"].is_u64());
    }
    let tools = answers[1]["result"]["tools"].as_array().unwrap();
    let names: Vec<_> = tools
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    let mut expected = gc_commander::tools::NAMES.to_vec();
    expected.extend(gc_commander::commands::NAMES);
    expected.extend(gc_commander::changes::NAMES);
    expected.extend(gc_commander::work::NAMES);
    expected.extend(gc_commander::changes::FOLDER_NAMES);
    assert_eq!(names, expected);
    let writes: Vec<_> = tools
        .iter()
        .filter(|tool| tool["annotations"]["readOnlyHint"] != true)
        .map(|tool| &tool["name"])
        .collect();
    let expected = [
        "start_command",
        "stop_command",
        "edit_file",
        "undo_change",
        "write_file",
        "clear_work_area",
        "save_result",
        "create_folder",
        "move_item",
        "remove_item",
    ];
    assert_eq!(writes, expected);
}

#[test]
fn speaks_the_older_handshake() {
    let device = Device::new();
    let start = |version: &str| {
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "protocolVersion": version, "capabilities": {}, "clientInfo": {"name": "older", "version": "1"}}})
    };
    let mut input = line(&start("2025-06-18"));
    input.extend(line(
        &json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
    ));
    input.extend(line(&json!({"jsonrpc": "2.0", "id": 2, "method": "ping"})));
    input.extend(line(
        &json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
        "name": "read_file", "arguments": device.read("hello.txt")}}),
    ));
    let answers = device.raw(&input);
    assert_eq!(answers.len(), 3, "a notification gets no answer");
    assert_eq!(answers[0]["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(answers[1]["result"], json!({}));
    assert_eq!(answers[2]["result"]["isError"], false);
    assert!(answers[2]["result"].get("resultType").is_none());
    let unknown = device.raw(&line(&start("1999-01-01")));
    assert_eq!(unknown[0]["result"]["protocolVersion"], "2025-11-25");
}

#[test]
fn malformed_messages_get_the_right_error() {
    let device = Device::new();
    let code = |input: &[u8]| device.raw(input)[0]["error"]["code"].as_i64().unwrap();
    assert_eq!(code(b"{not json\n"), -32700);
    assert_eq!(code(b"\xff\xfe\n"), -32700);
    assert_eq!(code(b"[]\n"), -32600);
    assert_eq!(code(&line(&json!({"id": 1, "method": "ping"}))), -32600);
    assert_eq!(
        code(&line(
            &json!({"jsonrpc": "2.0", "id": null, "method": "ping"})
        )),
        -32600
    );
    assert_eq!(
        code(&line(
            &json!({"jsonrpc": "2.0", "id": 1, "method": "ping", "params": []})
        )),
        -32602
    );
    assert_eq!(
        code(&line(
            &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"})
        )),
        -32602
    );
    assert_eq!(code(&line(&modern("no/such", json!({})))), -32601);
    assert_eq!(
        code(&line(&modern("ping", json!({})))),
        -32601,
        "removed in 2026-07-28"
    );
    assert_eq!(
        code(&line(&modern("tools/call", json!({"name": "run_command"})))),
        -32602
    );
    let mut bare = modern("tools/list", json!({}));
    bare["params"]["_meta"]
        .as_object_mut()
        .unwrap()
        .remove("io.modelcontextprotocol/clientCapabilities");
    assert_eq!(code(&line(&bare)), -32602);

    let mut future = modern("tools/list", json!({}));
    future["params"]["_meta"]["io.modelcontextprotocol/protocolVersion"] = json!("2099-01-01");
    let answer = &device.raw(&line(&future))[0]["error"];
    assert_eq!(answer["code"], -32022);
    assert_eq!(answer["data"]["requested"], "2099-01-01");
    assert_eq!(answer["data"]["supported"][0], "2026-07-28");
}

#[test]
fn an_oversized_message_is_dropped_and_the_next_one_works() {
    let device = Device::new();
    let mut input = vec![b'x'; 3 * 1024 * 1024];
    input.push(b'\n');
    input.extend(line(&modern("tools/list", json!({}))));
    input.extend(b"{\"jsonrpc\":\"2.0\",\"id\":9,\"method\":\"cut off");
    let answers = device.raw(&input);
    assert_eq!(answers.len(), 2);
    assert_eq!(answers[0]["error"]["code"], -32600);
    assert!(answers[1]["result"]["tools"].is_array());
}

#[test]
fn dates_are_strict_and_exact() {
    assert_eq!(clock::parse_utc("1970-01-01T00:00:00Z"), Some(0));
    assert_eq!(clock::parse_utc("2000-02-29T12:34:56Z"), Some(951_827_696));
    for bad in [
        "2026-02-29T00:00:00Z",
        "2026-12-23",
        "2026-12-23T00:00:00+00:00",
        "2026-13-01T00:00:00Z",
        "2026-12-23T24:00:00Z",
        "+026-12-23T00:00:00Z",
    ] {
        assert_eq!(clock::parse_utc(bad), None, "{bad}");
    }
    for seconds in (0..4_102_444_800_i64).step_by(8_640_013) {
        assert_eq!(clock::parse_utc(&clock::format_utc(seconds)), Some(seconds));
    }
}
