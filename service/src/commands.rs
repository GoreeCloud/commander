//! Running owner-approved programs inside a sandbox.
//!
//! Bubblewrap gives each command its own empty world: the granted folder and
//! `/usr`, both read-only, a small temporary folder, and nothing else. There
//! is no network, no view of other processes and no way to gain privileges.
//! systemd caps memory and process count for everything the command starts.
//! If any part of that is missing or too old, nothing runs.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{json, Value};

use crate::access::Scope;
use crate::clock;
use crate::fault::{Fault, Outcome};
use crate::policy::{Build, Capability, Grant, Policy};
use crate::receipts::{Entry, Receipts};
use crate::work::Area;

const BWRAP: &str = "/usr/bin/bwrap";
const SYSTEMD_RUN: &str = "/usr/bin/systemd-run";
/// Older versions can be led outside the sandbox while it is being set up
/// (CVE-2026-87766).
const MIN_BWRAP: (u32, u32, u32) = (0, 12, 0);

pub const MAX_RUNNING: usize = 4;
const MAX_KEPT: usize = 32;
const MAX_OUTPUT: usize = 8 * 1024 * 1024;
const MAX_ARGUMENT_BYTES: usize = 64 * 1024;
const MAX_SECONDS: u64 = 3_600;
const MAX_WAIT: u64 = 5;
const POLICY_CHECK: Duration = Duration::from_millis(500);
const DISK_CHECK: Duration = Duration::from_secs(5);
const TICK: Duration = Duration::from_millis(40);

pub const NAMES: [&str; 3] = ["read_output", "start_command", "stop_command"];
const NEEDS: &[Capability] = &[Capability::Run, Capability::Read];

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StartArgs {
    grant: String,
    program: String,
    #[serde(default)]
    arguments: Vec<String>,
    folder: Option<String>,
    seconds: Option<u64>,
    wait_seconds: Option<u64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct OutputArgs {
    command: String,
    #[serde(default)]
    offset: usize,
    limit: Option<usize>,
    wait_seconds: Option<u64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StopArgs {
    command: String,
    /// Optional. If given, the command must belong to this grant.
    grant: Option<String>,
}

fn args<T: serde::de::DeserializeOwned>(value: &Value) -> Outcome<T> {
    T::deserialize(value).map_err(|_| Fault::invalid("The arguments do not match this tool."))
}

fn bounded(name: &str, value: u64, max: u64) -> Outcome<u64> {
    if value > max {
        return Err(Fault::invalid(format!("{name} must be at most {max}.")));
    }
    Ok(value)
}

/// A command that passed every check and may be started.
#[derive(Debug)]
pub struct Prepared {
    grant: String,
    program: String,
    launch: Vec<OsString>,
    seconds: u64,
    wait: Duration,
    area: Option<Area>,
    /// What the receipt shows.
    pub target: String,
}

#[derive(Debug, Default)]
struct Progress {
    output: Vec<u8>,
    output_cut: bool,
    ended: Option<Ending>,
}

#[derive(Debug, Clone, Copy)]
struct Ending {
    state: &'static str,
    exit_code: Option<i32>,
}

#[derive(Debug, Default)]
struct Shared {
    progress: Mutex<Progress>,
    changed: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Progress> {
        self.progress.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[derive(Debug)]
struct Job {
    grant: String,
    shared: Arc<Shared>,
    stop: Arc<AtomicBool>,
    supervisor: Option<JoinHandle<()>>,
}

impl Job {
    fn running(&self) -> bool {
        self.shared.lock().ended.is_none()
    }

    fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(supervisor) = self.supervisor.take() {
            let _ = supervisor.join();
        }
    }
}

#[derive(Debug)]
pub struct Commands {
    policy: PathBuf,
    receipts: Receipts,
    /// Where work areas are kept.
    state: Option<PathBuf>,
    jobs: BTreeMap<u64, Job>,
    next: u64,
    sandbox_checked: bool,
}

impl Drop for Commands {
    fn drop(&mut self) {
        for job in self.jobs.values() {
            job.stop.store(true, Ordering::Relaxed);
        }
        for job in self.jobs.values_mut() {
            job.stop();
        }
    }
}

impl Commands {
    pub fn new(policy: PathBuf, receipts: Receipts, state: Option<PathBuf>) -> Self {
        Self {
            policy,
            receipts,
            state,
            jobs: BTreeMap::new(),
            next: 1,
            sandbox_checked: false,
        }
    }

    /// Check a request without starting anything.
    pub fn prepare(&mut self, policy: &Policy, arguments: &Value, now: i64) -> Outcome<Prepared> {
        let a: StartArgs = args(arguments)?;
        let seconds = bounded("seconds", a.seconds.unwrap_or(60).max(1), MAX_SECONDS)?;
        let wait = bounded("wait_seconds", a.wait_seconds.unwrap_or(2), MAX_WAIT)?;
        let grant = policy.grant(&a.grant, NEEDS, now)?;
        let program = grant
            .programs
            .iter()
            .find(|listed| {
                **listed == a.program || listed.rsplit('/').next() == Some(a.program.as_str())
            })
            .ok_or_else(|| Fault::denied("The device owner has not approved that program."))?;
        let size: usize = a.arguments.iter().map(|argument| argument.len() + 1).sum();
        if size > MAX_ARGUMENT_BYTES || a.arguments.iter().any(|argument| argument.contains('\0')) {
            return Err(Fault::invalid(
                "Those arguments are too long or not usable.",
            ));
        }
        let scope = Scope::open(grant, &policy.deny_names)?;
        let folder = scope.clean(a.folder.as_deref().unwrap_or("."))?;
        drop(scope.open_dir(&folder)?);
        if self.jobs.values().filter(|job| job.running()).count() >= MAX_RUNNING {
            return Err(Fault::new(
                "busy",
                format!("{MAX_RUNNING} commands are already running."),
            ));
        }
        self.check_sandbox()?;

        let area = match &grant.build {
            Some(_) => {
                let area = Area::open(self.state.as_deref(), grant)?;
                if area.is_full() {
                    return Err(Fault::new(
                        "work_area_full",
                        "The work area or the disk is full. Clear the work area first.",
                    ));
                }
                Some(area)
            }
            None => None,
        };
        let mut launch = limits(seconds, grant.build.as_ref());
        launch.extend(sandbox(
            grant,
            &policy.deny_names,
            &scope,
            &folder,
            area.as_ref(),
        )?);
        launch.push("--".into());
        launch.push(program.into());
        launch.extend(a.arguments.iter().map(OsString::from));
        Ok(Prepared {
            grant: grant.id.clone(),
            program: program.clone(),
            launch,
            seconds,
            wait: Duration::from_secs(wait),
            area,
            target: format!("{folder}: {program} {}", a.arguments.join(" ")),
        })
    }

    /// Start a prepared command. Its receipt must already be written.
    pub fn launch(&mut self, prepared: Prepared, client: &str) -> Outcome<Value> {
        let failed = || Fault::unavailable("The command could not be started.");
        let (mut reader, writer) = std::io::pipe().map_err(|_| failed())?;
        let errors = writer.try_clone().map_err(|_| failed())?;
        // Spawned from the main thread on purpose: the sandbox dies with the
        // thread that started it, and this one lives as long as Commander.
        let child = launcher(&prepared.launch)
            .stdout(writer)
            .stderr(errors)
            .spawn()
            .map_err(|_| failed())?;

        let shared = Arc::new(Shared::default());
        let sink = Arc::clone(&shared);
        let collector = std::thread::spawn(move || {
            let mut buffer = [0_u8; 16 * 1024];
            while let Ok(count @ 1..) = reader.read(&mut buffer) {
                let mut progress = sink.lock();
                let room = MAX_OUTPUT.saturating_sub(progress.output.len());
                progress
                    .output
                    .extend_from_slice(buffer.get(..count.min(room)).unwrap_or_default());
                // Keep reading past the limit, so the command is not blocked.
                progress.output_cut |= count > room;
                sink.changed.notify_all();
            }
        });

        let id = self.next;
        self.next += 1;
        let stop = Arc::new(AtomicBool::new(false));
        let watch = Watch {
            child,
            collector,
            shared: Arc::clone(&shared),
            stop: Arc::clone(&stop),
            deadline: Instant::now() + Duration::from_secs(prepared.seconds),
            area: prepared.area,
            policy: self.policy.clone(),
            grant: prepared.grant.clone(),
            program: prepared.program,
            receipts: self.receipts.clone(),
            client: client.to_owned(),
            name: format!("c{id}"),
        };
        let supervisor = Some(std::thread::spawn(move || watch.run()));
        self.jobs.insert(
            id,
            Job {
                grant: prepared.grant,
                shared,
                stop,
                supervisor,
            },
        );
        self.forget_old();
        self.report(id, 0, 16 * 1024, prepared.wait)
    }

    pub fn read_output(&self, policy: &Policy, arguments: &Value, now: i64) -> Outcome<Value> {
        let a: OutputArgs = args(arguments)?;
        let limit = a.limit.unwrap_or(16 * 1024);
        if !(1..=64 * 1024).contains(&limit) {
            return Err(Fault::invalid("limit must be 1 to 65536."));
        }
        let wait = bounded("wait_seconds", a.wait_seconds.unwrap_or(0), MAX_WAIT)?;
        let (id, job) = self.find(&a.command)?;
        policy.grant(&job.grant, NEEDS, now)?;
        self.report(id, a.offset, limit, Duration::from_secs(wait))
    }

    pub fn stop_command(&mut self, arguments: &Value) -> Outcome<Value> {
        let a: StopArgs = args(arguments)?;
        let (id, job) = self.find(&a.command)?;
        if a.grant.is_some_and(|grant| grant != job.grant) {
            return Err(Fault::new("not_found", "There is no such command."));
        }
        if let Some(job) = self.jobs.get_mut(&id) {
            job.stop();
        }
        let mut answer = self.report(id, usize::MAX, 1, Duration::ZERO)?;
        if let Some(fields) = answer.as_object_mut() {
            fields.retain(|name, _| ["command", "state", "exit_code"].contains(&name.as_str()));
        }
        Ok(answer)
    }

    /// Wait until a command has ended and return all of its output.
    pub fn wait_for_end(&self, name: &str) -> Outcome<Value> {
        let (id, _) = self.find(name)?;
        loop {
            let answer = self.report(id, 0, MAX_OUTPUT, Duration::from_secs(MAX_WAIT))?;
            if answer.get("state").and_then(Value::as_str) != Some("running") {
                return Ok(answer);
            }
        }
    }

    fn find(&self, name: &str) -> Outcome<(u64, &Job)> {
        name.strip_prefix('c')
            .and_then(|number| number.parse().ok())
            .and_then(|id| Some((id, self.jobs.get(&id)?)))
            .ok_or_else(|| Fault::new("not_found", "There is no such command."))
    }

    fn forget_old(&mut self) {
        while self.jobs.len() > MAX_KEPT {
            let Some(id) = self
                .jobs
                .iter()
                .find(|(_, job)| !job.running())
                .map(|(id, _)| *id)
            else {
                return;
            };
            self.jobs.remove(&id);
        }
    }

    fn report(&self, id: u64, offset: usize, limit: usize, wait: Duration) -> Outcome<Value> {
        let shared = &self
            .jobs
            .get(&id)
            .ok_or_else(|| Fault::new("not_found", "There is no such command."))?
            .shared;
        let until = Instant::now() + wait;
        let mut progress = shared.lock();
        // A page is worth returning when it is full or the command has ended.
        while progress.ended.is_none() && progress.output.len() < offset.saturating_add(limit) {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            progress = shared
                .changed
                .wait_timeout(progress, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        let total = progress.output.len();
        let start = offset.min(total);
        let mut end = start.saturating_add(limit).min(total);
        if progress.ended.is_none() || end < total {
            end -= cut_character(progress.output.get(start..end).unwrap_or_default());
        }
        let text = String::from_utf8_lossy(progress.output.get(start..end).unwrap_or_default())
            .into_owned();
        Ok(json!({
            "command": format!("c{id}"),
            "state": progress.ended.map_or("running", |ending| ending.state),
            "exit_code": progress.ended.and_then(|ending| ending.exit_code),
            "text": text,
            "offset": start,
            "next_offset": end,
            "more_ready": end < total,
            "output_cut": progress.output_cut
        }))
    }

    fn check_sandbox(&mut self) -> Outcome<()> {
        if self.sandbox_checked {
            return Ok(());
        }
        let refuse = |why: &str| Fault::unavailable(format!("Commands are off: {why}"));
        for tool in [BWRAP, SYSTEMD_RUN] {
            let info = std::fs::symlink_metadata(tool)
                .map_err(|_| refuse("a sandbox tool is missing."))?;
            // Regular, owned by root, writable only by root and not setuid.
            if !info.is_file() || info.uid() != 0 || info.mode() & 0o6022 != 0 {
                return Err(refuse("a sandbox tool is not protected by the system."));
            }
        }
        let version = Command::new(BWRAP)
            .arg("--version")
            .env_clear()
            .stdin(Stdio::null())
            .output();
        let version = version.map_err(|_| refuse("Bubblewrap does not start."))?;
        if !recent_enough(&String::from_utf8_lossy(&version.stdout)) {
            return Err(refuse("Bubblewrap must be version 0.12.0 or newer."));
        }
        let mut launch = limits(10, None);
        launch.extend(base_sandbox());
        launch.extend(["--", "/usr/bin/true"].map(OsString::from));
        let probe = launcher(&launch)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if !probe.is_ok_and(|status| status.success()) {
            return Err(refuse("this system does not allow the full sandbox."));
        }
        self.sandbox_checked = true;
        Ok(())
    }
}

/// Bytes at the end that belong to a character not fully received yet.
fn cut_character(bytes: &[u8]) -> usize {
    for back in 1..=bytes.len().min(3) {
        let byte = bytes.get(bytes.len() - back).copied().unwrap_or_default();
        let length = match byte {
            0xC0..=0xDF => 2,
            0xE0..=0xEF => 3,
            0xF0..=0xF7 => 4,
            0x80..=0xBF => continue,
            _ => return 0,
        };
        return if length > back { back } else { 0 };
    }
    0
}

pub fn recent_enough(version: &str) -> bool {
    let Some(numbers) = version.trim().strip_prefix("bubblewrap ") else {
        return false;
    };
    let mut parts = numbers.split('.').map(|part| part.parse::<u32>().ok());
    match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some(Some(a)), Some(Some(b)), Some(Some(c)), None) => (a, b, c) >= MIN_BWRAP,
        _ => false,
    }
}

fn launcher(launch: &[OsString]) -> Command {
    let mut command = Command::new(SYSTEMD_RUN);
    command
        .args(launch)
        .env_clear()
        .current_dir("/")
        .stdin(Stdio::null());
    // Where the user's service manager listens. MCP clients often start
    // Commander without this setting, so it is worked out, not passed on.
    let user = rustix::process::geteuid().as_raw();
    command.env("XDG_RUNTIME_DIR", format!("/run/user/{user}"));
    command
}

/// Limits for everything the command starts, enforced by the kernel.
fn limits(seconds: u64, build: Option<&Build>) -> Vec<OsString> {
    let memory = format!("MemoryMax={}M", build.map_or(1_024, Build::memory_mb));
    let tasks = if build.is_some() {
        "TasksMax=512"
    } else {
        "TasksMax=128"
    };
    let mut list: Vec<OsString> = ["--user", "--scope", "--quiet", "--collect"]
        .map(OsString::from)
        .into();
    for limit in [memory.as_str(), "MemorySwapMax=0", tasks, "CPUWeight=20"] {
        list.extend(["-p".into(), limit.into()]);
    }
    // A second time limit that holds even if Commander itself is gone.
    list.extend(["-p".into(), format!("RuntimeMaxSec={}", seconds + 5).into()]);
    list.extend(["--".into(), BWRAP.into()]);
    list
}

fn base_sandbox() -> Vec<OsString> {
    [
        "--unshare-all",
        "--unshare-user",
        "--disable-userns",
        "--die-with-parent",
        "--new-session",
        "--clearenv",
        "--setenv",
        "PATH",
        "/usr/bin:/usr/sbin",
        "--setenv",
        "HOME",
        "/tmp",
        "--setenv",
        "LANG",
        "C.UTF-8",
        "--hostname",
        "sandbox",
        "--ro-bind",
        "/usr",
        "/usr",
        "--symlink",
        "usr/bin",
        "/bin",
        "--symlink",
        "usr/sbin",
        "/sbin",
        "--symlink",
        "usr/lib",
        "/lib",
        "--symlink",
        "usr/lib64",
        "/lib64",
        "--ro-bind-try",
        "/etc/ld.so.cache",
        "/etc/ld.so.cache",
        "--ro-bind-try",
        "/etc/alternatives",
        "/etc/alternatives",
        "--proc",
        "/proc",
        "--dev",
        "/dev",
        "--size",
        "268435456",
        "--tmpfs",
        "/tmp",
    ]
    .map(OsString::from)
    .into()
}

fn sandbox(
    grant: &Grant,
    hidden: &[String],
    scope: &Scope,
    folder: &str,
    area: Option<&Area>,
) -> Outcome<Vec<OsString>> {
    let mut list = base_sandbox();
    let root = grant.root.as_os_str();
    if let Some(build) = &grant.build {
        let mut path = OsString::from("/usr/bin:/usr/sbin");
        for tools in &build.tools {
            let opened = Scope::at(tools, hidden)?;
            let info = std::fs::symlink_metadata(tools)
                .map_err(|_| Fault::unavailable("A tool folder is missing."))?;
            let owners = [0, rustix::process::geteuid().as_raw()];
            if !owners.contains(&info.uid()) || info.mode() & 0o002 != 0 {
                return Err(Fault::denied("Another account could change a tool folder."));
            }
            list.extend(["--ro-bind".into(), tools.into(), tools.into()]);
            cover(&mut list, tools.as_os_str(), &opened)?;
            let mut longer = tools.join("bin").into_os_string();
            longer.push(":");
            longer.push(&path);
            path = longer;
        }
        list.extend(["--setenv".into(), "PATH".into(), path]);
        for (name, value) in &build.environment {
            list.extend(["--setenv".into(), name.into(), value.into()]);
        }
    }
    match area {
        Some(area) => {
            let (upper, scratch) = area.layers()?;
            list.extend(["--overlay-src".into(), root.into()]);
            list.extend([
                "--overlay".into(),
                upper.into(),
                scratch.into(),
                "/work".into(),
            ]);
        }
        None => list.extend(["--ro-bind".into(), root.into(), "/work".into()]),
    }
    cover(&mut list, OsStr::new("/work"), scope)?;
    let start = if folder == "." {
        "/work".to_owned()
    } else {
        format!("/work/{folder}")
    };
    list.extend([
        "--remount-ro".into(),
        "/".into(),
        "--chdir".into(),
        start.into(),
    ]);
    Ok(list)
}

/// Hide what `scope` must not show, where the sandbox shows it at `place`.
fn cover(list: &mut Vec<OsString>, place: &OsStr, scope: &Scope) -> Outcome<()> {
    for covered in scope.covered()? {
        let path = join(place, &covered.path);
        if covered.folder {
            list.extend(["--tmpfs".into(), path.clone(), "--remount-ro".into(), path]);
        } else {
            list.extend(["--ro-bind".into(), "/dev/null".into(), path]);
        }
    }
    Ok(())
}

struct Watch {
    /// Held until the command has ended, so no other one uses it.
    area: Option<Area>,
    child: Child,
    collector: JoinHandle<()>,
    shared: Arc<Shared>,
    stop: Arc<AtomicBool>,
    deadline: Instant,
    policy: PathBuf,
    grant: String,
    program: String,
    receipts: Receipts,
    client: String,
    name: String,
}

impl Watch {
    fn run(mut self) {
        let mut checked = Instant::now();
        let mut measured = Instant::now();
        let ending = loop {
            match self.child.try_wait() {
                Ok(Some(status)) => {
                    break Ending {
                        state: "finished",
                        exit_code: status.code(),
                    };
                }
                Ok(None) => {}
                Err(_) => break self.kill("failed"),
            }
            if self.stop.load(Ordering::Relaxed) {
                break self.kill("stopped");
            }
            if Instant::now() >= self.deadline {
                break self.kill("time_limit");
            }
            if checked.elapsed() >= POLICY_CHECK {
                if !self.still_allowed() {
                    break self.kill("access_ended");
                }
                checked = Instant::now();
            }
            if measured.elapsed() >= DISK_CHECK {
                if self.area.as_ref().is_some_and(Area::is_full) {
                    break self.kill("disk_limit");
                }
                measured = Instant::now();
            }
            std::thread::sleep(TICK);
        };
        // The pipe closes once every process in the sandbox is gone.
        let patience = Instant::now() + Duration::from_secs(5);
        while !self.collector.is_finished() && Instant::now() < patience {
            std::thread::sleep(Duration::from_millis(5));
        }
        let outcome = match ending.exit_code {
            Some(code) => format!("exit_{code}"),
            None => ending.state.to_owned(),
        };
        // The start is already on record. If this one fails, the next call
        // finds the same broken log and is refused.
        let _ = self.receipts.append(&Entry {
            client: &self.client,
            tool: "command_ended",
            grant: &self.grant,
            target: &self.name,
            outcome: &outcome,
        });
        // Free the work area first: a client may use it as soon as it hears.
        drop(self.area.take());
        self.shared.lock().ended = Some(ending);
        self.shared.changed.notify_all();
    }

    fn still_allowed(&self) -> bool {
        let now = clock::now();
        Policy::load(&self.policy, now).is_ok_and(|policy| {
            policy
                .grant(&self.grant, NEEDS, now)
                .is_ok_and(|grant| grant.programs.contains(&self.program))
        })
    }

    fn kill(&mut self, state: &'static str) -> Ending {
        let _ = self.child.kill();
        let _ = self.child.wait();
        Ending {
            state,
            exit_code: None,
        }
    }
}

/// Something in the folder that a command must not see.
#[derive(Debug)]
pub struct Covered {
    pub path: OsString,
    pub folder: bool,
}

pub fn join(parent: &OsStr, name: &OsStr) -> OsString {
    if parent == "." {
        return name.to_owned();
    }
    let mut path = parent.to_owned();
    path.push("/");
    path.push(name);
    path
}
