use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use gc_commander::fault::{Fault, Outcome};
use gc_commander::mcp::{self, Action, Server};
use gc_commander::policy::{Capability, ChangeMode, Policy};
use gc_commander::{changes, clock, receipts};
use serde_json::{json, Value};

const HELP: &str = "GoreeCloud Commander device core (development preview)

For an AI client:
  gc-commander serve FILES                       Answer MCP requests on standard input
  gc-commander call FILES [--client NAME] TOOL [JSON]
                                                 Use one tool and print its answer.
                                                 With - for JSON, read it from standard input

For the owner:
  gc-commander check-policy POLICY               Check a policy and list its grants
  gc-commander verify-receipts RECEIPTS          Check that no receipt was changed
  gc-commander changes FILES                     List file changes
  gc-commander show FILES CHANGE                 Show one change, before and after
  gc-commander apply FILES CHANGE                Approve a proposed change
  gc-commander discard FILES CHANGE              Turn down a proposed change
  gc-commander undo FILES CHANGE                 Put things back as they were before
  gc-commander --version

FILES means: --policy FILE --receipts FILE [--changes FOLDER]
With --as approver, serve and call answer your own phone instead of an AI client.
They then only list waiting changes and accept decisions signed on that phone.
The changes folder keeps undo copies, removed items and work areas. File changes and builds need it.

Commander reads and changes only what the policy names, runs only programs the
policy approves, and opens no network port.
";

const OPTIONS: [&str; 5] = ["--policy", "--receipts", "--changes", "--client", "--as"];

fn main() -> ExitCode {
    if gc_commander::inherited::close_inherited_files().is_err() {
        eprintln!("Commander cannot check which files are open, so it will not start.");
        return ExitCode::FAILURE;
    }
    let args: Vec<String> = match std::env::args_os()
        .skip(1)
        .map(|arg| arg.into_string())
        .collect()
    {
        Ok(args) => args,
        Err(_) => return usage("Arguments must be valid text."),
    };
    let Some((action, rest)) = args.split_first() else {
        return usage("Say what to do.");
    };
    let Some((options, words)) = split_options(rest) else {
        return usage("An option is unknown, repeated or has no value.");
    };
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    if options.is_empty() {
        match (action.as_str(), words.as_slice()) {
            ("check-policy", [file]) => return check_policy(Path::new(file)),
            ("verify-receipts", [file]) => {
                return report(receipts::verify(Path::new(file)).map(|found| {
                    format!(
                        "{} receipts are intact. Last hash: {}",
                        found.count, found.last_hash
                    )
                }));
            }
            ("--version", []) => {
                return report(Ok(format!("gc-commander {}", env!("CARGO_PKG_VERSION"))))
            }
            ("--help" | "-h", []) => {
                print!("{HELP}");
                return ExitCode::SUCCESS;
            }
            _ => {}
        }
    }
    let (Some(policy), Some(log)) = (options.get("--policy"), options.get("--receipts")) else {
        return usage("That command is not recognized, or lacks --policy and --receipts.");
    };
    let mut server = Server::new(policy, log, options.get("--changes").map(PathBuf::from));
    match (options.get("--as").map(String::as_str), action.as_str()) {
        (None, _) => {}
        (Some("approver"), "serve" | "call") => server = server.for_approver(),
        _ => return usage("--as approver only goes with serve and call."),
    }
    let client = options.get("--client").map(String::as_str);
    match (action.as_str(), words.as_slice(), client) {
        ("serve", [], None) => serve(&mut server),
        ("call", [tool], _) => call(&mut server, client.unwrap_or("command line"), tool, "{}"),
        ("call", [tool, arguments], _) => call(
            &mut server,
            client.unwrap_or("command line"),
            tool,
            arguments,
        ),
        ("changes", [], None) => report(list_changes(&server)),
        ("show", [id], None) => report(show_change(&server, id)),
        ("apply", [id], None) => report(change(&mut server, Action::Apply, id)),
        ("discard", [id], None) => report(change(&mut server, Action::Discard, id)),
        ("undo", [id], None) => report(change(&mut server, Action::Undo, id)),
        _ => usage("That command is not recognized."),
    }
}

/// Options come before the other words, so a word may itself start with --.
fn split_options(args: &[String]) -> Option<(BTreeMap<String, String>, &[String])> {
    let mut options = BTreeMap::new();
    let mut rest = args;
    while let [name, value, after @ ..] = rest {
        if !OPTIONS.contains(&name.as_str()) {
            break;
        }
        if options.insert(name.clone(), value.clone()).is_some() {
            return None;
        }
        rest = after;
    }
    if rest
        .first()
        .is_some_and(|word| OPTIONS.contains(&word.as_str()))
    {
        return None;
    }
    Some((options, rest))
}

fn usage(problem: &str) -> ExitCode {
    eprintln!("{problem}\n\n{HELP}");
    ExitCode::from(64)
}

fn report(outcome: Outcome<String>) -> ExitCode {
    match outcome {
        Ok(text) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        Err(fault) => {
            eprintln!("{}", fault.message);
            ExitCode::FAILURE
        }
    }
}

/// Text from a client or a file, safe to print in a terminal. Characters that
/// are invisible or reverse the text could hide what a change really does.
fn plain(text: &str) -> String {
    let hides = |c: char| {
        (c.is_control() && c != '\n' && c != '\t')
            || matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
                | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{e0000}'..='\u{e007f}')
    };
    text.chars()
        .map(|c| if hides(c) { '\u{fffd}' } else { c })
        .collect()
}

fn check_policy(path: &Path) -> ExitCode {
    let now = clock::now();
    report(Policy::load(path, now).map(|policy| {
        let mut text = format!("Policy for {} is valid.", policy.device_label);
        if policy.disabled {
            text.push_str("\nAll access is stopped.");
        }
        for approver in &policy.approvers {
            text.push_str(&format!(
                "\n{} may approve changes with its key.",
                approver.name
            ));
        }
        for grant in &policy.grants {
            let allows: Vec<_> = grant.capabilities.iter().map(|c| c.name()).collect();
            let state = if grant.expired(now) { "ended" } else { "ends" };
            text.push_str(&format!(
                "\n{}: {} in {} ({state} {})",
                grant.id,
                allows.join(", "),
                grant.root.display(),
                grant.expires_at
            ));
            if !grant.programs.is_empty() {
                text.push_str(&format!("\n  may run: {}", grant.programs.join(", ")));
                text.push_str(if grant.build.is_some() {
                    "\n  builds: may write in a private work area"
                } else {
                    "\n  builds: no, everything is read-only"
                });
            }
            if grant.capabilities.contains(&Capability::Write) {
                text.push_str(match grant.change_mode() {
                    ChangeMode::Review => "\n  file changes: wait for you to approve them",
                    ChangeMode::Apply => "\n  file changes: made at once, can be undone",
                });
                text.push_str(if grant.capabilities.contains(&Capability::Remove) {
                    "\n  removal: allowed, removed items are kept for undo"
                } else {
                    "\n  removal: no"
                });
            }
        }
        text
    }))
}

fn serve(server: &mut Server) -> ExitCode {
    match mcp::serve(server, std::io::stdin().lock(), std::io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        // The client closing its end is a normal way to finish.
        Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(_) => {
            eprintln!("The connection to the client failed.");
            ExitCode::FAILURE
        }
    }
}

/// One tool, one answer, then exit. A program is followed to its end.
fn call(server: &mut Server, client: &str, tool: &str, arguments: &str) -> ExitCode {
    if !server.knows(tool) {
        return usage("There is no such tool.");
    }
    let mut text = arguments.to_owned();
    if arguments == "-" {
        text.clear();
        let limit = mcp::MAX_LINE_BYTES as u64;
        if std::io::stdin()
            .lock()
            .take(limit)
            .read_to_string(&mut text)
            .is_err()
        {
            return usage("Standard input is not readable text.");
        }
    }
    let Ok(arguments) = serde_json::from_str::<Value>(&text) else {
        return usage("The arguments are not valid JSON.");
    };
    let answer = server
        .run_tool(tool, &arguments, client)
        .and_then(|answer| {
            match answer
                .get("command")
                .and_then(Value::as_str)
                .filter(|_| tool == "start_command")
            {
                Some(command) => server.commands().wait_for_end(command),
                None => Ok(answer),
            }
        });
    match answer {
        Ok(answer) => {
            println!("{answer}");
            ExitCode::SUCCESS
        }
        Err(Fault { code, message }) => {
            println!("{}", json!({"error": code, "message": message}));
            ExitCode::FAILURE
        }
    }
}

fn list_changes(server: &Server) -> Outcome<String> {
    let records = server.changes().records()?;
    if records.is_empty() {
        return Ok("There are no changes.".into());
    }
    let lines: Vec<String> = records
        .iter()
        .map(|record| {
            format!(
                "{}  {}  {}  {} {} in {}, asked by {}",
                record.name(),
                record.time,
                record.state.name(),
                record.kind_name(),
                record.target(),
                record.grant,
                record.client
            )
        })
        .collect();
    Ok(plain(&lines.join("\n")))
}

fn show_change(server: &Server, id: &str) -> Outcome<String> {
    let (record, diff) = server.changes().show(changes::parse_id(id)?)?;
    Ok(plain(&format!(
        "{} in {}: {}\n{}",
        record.target(),
        record.grant,
        record.state.name(),
        diff.text.trim_end_matches('\n')
    )))
}

fn change(server: &mut Server, action: Action, id: &str) -> Outcome<String> {
    let answer = server.owner_change(action, changes::parse_id(id)?)?;
    let field = |name: &str| {
        answer
            .get(name)
            .and_then(Value::as_str)
            .unwrap_or("-")
            .to_owned()
    };
    Ok(plain(&format!(
        "{}: {} is {}.",
        field("change"),
        field("path"),
        field("state")
    )))
}
