//! Carrying out one approved command, in a unit of its own.
//!
//! The unit is not part of the connection that delivered the approval, so a
//! lost connection does not cut a command off in the middle. This program
//! stays with the command, keeps what it writes, and ends it when the owner
//! says so, when the permission ends, or when its time is up.

use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use gc_commander::clock;
use gc_commander::fault::{Fault, Outcome};
use gc_commander::receipts::{Entry, Receipts};
use rustix::process::{kill_process_group, Pid, Signal};

use crate::desk::{Desk, Record, State};
use crate::policy::Policy;

const SYSTEMD_RUN: &str = "/usr/bin/systemd-run";
const MAX_OUTPUT: u64 = 4 * 1024 * 1024;
/// How much of the end is kept when there is more than that.
const KEPT_END: usize = 64 * 1024;
const POLICY_CHECK: Duration = Duration::from_millis(500);
const TICK: Duration = Duration::from_millis(50);
const PATIENCE: Duration = Duration::from_secs(5);

/// The files that every part of this program works with.
#[derive(Debug, Clone)]
pub struct Files {
    pub policy: PathBuf,
    pub receipts: PathBuf,
    pub folder: PathBuf,
}

/// Start a unit that carries out `record`. Its approval is used up already.
pub fn launch(files: &Files, record: &Record) -> Outcome<()> {
    let failed = || Fault::unavailable("The command could not be started.");
    let me = std::env::current_exe().map_err(|_| failed())?;
    let user = rustix::process::geteuid().as_raw();
    let nonce: String = record.nonce.chars().take(12).collect();
    let status = Command::new(SYSTEMD_RUN)
        .args(["--user", "--quiet", "--collect", "--service-type=exec"])
        .arg(format!("--unit=gc-run-{}-{nonce}", record.name()))
        .arg("--description=A command the owner approved on a phone")
        .args([
            "-p",
            "NoNewPrivileges=yes",
            "-p",
            "MemoryMax=4G",
            "-p",
            "TasksMax=1024",
            "-p",
            "KillMode=control-group",
            "-p",
            "TimeoutStopSec=5",
        ])
        .args(["-p", &format!("RuntimeMaxSec={}", record.seconds + 30)])
        .arg("--")
        .arg(me)
        .arg("carry")
        .arg("--policy")
        .arg(&files.policy)
        .arg("--receipts")
        .arg(&files.receipts)
        .arg("--changes")
        .arg(&files.folder)
        .arg(record.name())
        .env_clear()
        .env("XDG_RUNTIME_DIR", format!("/run/user/{user}"))
        .current_dir("/")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    if status.is_ok_and(|status| status.success()) {
        Ok(())
    } else {
        Err(failed())
    }
}

/// A calm, known environment. Nothing from the connection gets into it.
fn environment(record: &Record, policy: &Policy) -> Vec<(String, String)> {
    let user = rustix::process::geteuid().as_raw();
    let known = |name: &str| std::env::var(name).unwrap_or_default();
    let home = known("HOME");
    let mut list = vec![
        (
            "PATH".to_owned(),
            format!("/usr/local/bin:/usr/bin:/bin:{home}/.local/bin"),
        ),
        ("HOME".to_owned(), home),
        ("USER".to_owned(), known("USER")),
        ("LOGNAME".to_owned(), known("USER")),
        ("LANG".to_owned(), "C.UTF-8".to_owned()),
        ("TERM".to_owned(), "dumb".to_owned()),
        ("GIT_TERMINAL_PROMPT".to_owned(), "0".to_owned()),
        ("XDG_RUNTIME_DIR".to_owned(), format!("/run/user/{user}")),
        (
            "DBUS_SESSION_BUS_ADDRESS".to_owned(),
            format!("unix:path=/run/user/{user}/bus"),
        ),
    ];
    if let Some(grant) = policy.grants.iter().find(|grant| grant.id == record.grant) {
        list.extend(grant.environment.clone());
    }
    list
}

/// Keep the start and the very end of what a command writes.
fn collect(mut from: impl Read, mut file: std::fs::File) {
    let (mut buffer, mut kept) = ([0_u8; 16 * 1024], 0_u64);
    let mut end: Vec<u8> = Vec::new();
    // Reading goes on past the limit, so the command is never blocked.
    while let Ok(count @ 1..) = from.read(&mut buffer) {
        let part = buffer.get(..count).unwrap_or_default();
        let room = usize::try_from(MAX_OUTPUT.saturating_sub(kept))
            .unwrap_or(usize::MAX)
            .min(count);
        let (now, later) = part.split_at(room);
        if file.write_all(now).is_ok() {
            kept += now.len() as u64;
        }
        end.extend_from_slice(later);
        if end.len() > KEPT_END * 2 {
            end.drain(..end.len() - KEPT_END);
        }
    }
    if !end.is_empty() {
        end.drain(..end.len().saturating_sub(KEPT_END));
        let _ = file
            .seek(SeekFrom::End(0))
            .and_then(|_| file.write_all("\n[Some of the output is left out here.]\n".as_bytes()))
            .and_then(|()| file.write_all(&end));
    }
}

fn end_group(child: &mut Child) {
    let group = i32::try_from(child.id()).ok().and_then(Pid::from_raw);
    let send = |signal| {
        if let Some(group) = group {
            let _ = kill_process_group(group, signal);
        }
    };
    send(Signal::TERM);
    let until = Instant::now() + PATIENCE;
    while Instant::now() < until {
        if matches!(child.try_wait(), Ok(Some(_))) {
            break;
        }
        std::thread::sleep(TICK);
    }
    send(Signal::KILL);
    let _ = child.kill();
    let _ = child.wait();
}

/// Run the command to its end and write down how it went.
pub fn carry(files: &Files, name: &str) -> Outcome<()> {
    let desk = Desk::new(&files.folder);
    let id = crate::desk::parse_id(name)?;
    let _held = desk
        .hold(id)?
        .ok_or_else(|| Fault::invalid("Another program carries out that command."))?;
    let allowed = |record: &Record| {
        let now = clock::now();
        Policy::load(&files.policy, now)
            .and_then(|policy| Desk::unchanged(record, &policy, now).map(|()| policy))
    };
    // The lock above and this step make sure that one approval runs once.
    let record = desk.step(id, &[State::Starting], |record| {
        record.state = State::Running;
        record.started = Some(clock::format_utc(clock::now()));
    })?;
    let (state, exit_code, note) = match allowed(&record) {
        Err(fault) => (
            State::AccessEnded,
            None,
            Some(format!("It was not started. {}", fault.message)),
        ),
        Ok(_) if desk.told_to_stop(id) => (
            State::Stopped,
            None,
            Some("It was stopped before it started.".into()),
        ),
        Ok(policy) => run(&desk, &record, &policy, |record| {
            still_open(&files.policy, record)
        }),
    };
    let done = desk.step(id, &[State::Running], |record| {
        record.state = state;
        record.exit_code = exit_code;
        record.note = note;
        record.ended = Some(clock::format_utc(clock::now()));
    })?;
    let outcome = done.exit_code.map_or_else(
        || done.state.name().to_owned(),
        |code| format!("exit_{code}"),
    );
    let by = done.decided.unwrap_or_default();
    Receipts::new(&files.receipts)
        .append(&Entry {
            client: &format!("approver {by}"),
            tool: "command_ended",
            grant: &done.grant,
            target: name,
            outcome: &outcome,
        })
        .map(|_| ())
}

fn still_open(policy: &Path, record: &Record) -> bool {
    let now = clock::now();
    Policy::load(policy, now).is_ok_and(|policy| policy.grant(&record.grant, now).is_ok())
}

fn run(
    desk: &Desk,
    record: &Record,
    policy: &Policy,
    open: impl Fn(&Record) -> bool,
) -> (State, Option<i32>, Option<String>) {
    let not_started = || {
        (
            State::Failed,
            None,
            Some("It could not be started.".to_owned()),
        )
    };
    let Some((program, words)) = record.command.split_first() else {
        return not_started();
    };
    let Ok(file) = desk.output_file(record.id, true) else {
        return not_started();
    };
    let Ok((reader, writer)) = std::io::pipe() else {
        return not_started();
    };
    let Ok(errors) = writer.try_clone() else {
        return not_started();
    };
    let child = Command::new(program)
        .args(words)
        .env_clear()
        .envs(environment(record, policy))
        .current_dir(&record.folder)
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(writer)
        .stderr(errors)
        .spawn();
    let Ok(mut child) = child else {
        return not_started();
    };
    let collector = std::thread::spawn(move || collect(reader, file));
    let deadline = Instant::now() + Duration::from_secs(record.seconds);
    let mut checked = Instant::now();
    let (state, code, note) = loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let note = status
                    .code()
                    .is_none()
                    .then(|| "Something else ended it.".to_owned());
                break (State::Finished, status.code(), note);
            }
            Ok(None) => {}
            Err(_) => {
                break (
                    State::Failed,
                    None,
                    Some("Nobody knows how it ended.".to_owned()),
                )
            }
        }
        let why = if desk.told_to_stop(record.id) {
            Some(State::Stopped)
        } else if Instant::now() >= deadline {
            Some(State::TimeLimit)
        } else if checked.elapsed() >= POLICY_CHECK {
            checked = Instant::now();
            (!open(record)).then_some(State::AccessEnded)
        } else {
            None
        };
        if let Some(why) = why {
            end_group(&mut child);
            break (why, None, None);
        }
        std::thread::sleep(TICK);
    };
    // Whatever it left running ends with this unit. Do not wait for that long.
    let until = Instant::now() + PATIENCE;
    while !collector.is_finished() && Instant::now() < until {
        std::thread::sleep(TICK);
    }
    (state, code, note)
}
