use std::path::{Path, PathBuf};
use std::process::ExitCode;

use gc_commander::fault::Outcome;
use gc_commander::mcp::{self, Speaker};
use gc_commander::{clock, receipts};
use gc_run::carry::{carry, Files};
use gc_run::policy::Policy;
use gc_run::server::Server;
use serde_json::{json, Value};

const HELP: &str = "GoreeCloud commands (development preview)

Runs one exact command, only after the owner approved it on a phone.

  gc-run serve FILES [--as approver]          Answer MCP requests on standard input
  gc-run call FILES [--as approver] TOOL JSON Use one tool and print its answer
  gc-run check-policy POLICY                  Check a policy and list its commands
  gc-run verify-receipts RECEIPTS             Check that no receipt was changed
  gc-run --version

FILES means: --policy FILE --receipts FILE --changes FOLDER, in this order.
With --as approver it answers the owner's phone instead of an AI client.
";

fn main() -> ExitCode {
    if gc_commander::inherited::close_inherited_files().is_err() {
        eprintln!("The open files cannot be checked, so nothing starts.");
        return ExitCode::FAILURE;
    }
    let args: Result<Vec<String>, _> = std::env::args_os()
        .skip(1)
        .map(std::ffi::OsString::into_string)
        .collect();
    let Ok(args) = args else { return usage() };
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["--version"] => report(Ok(format!("gc-run {}", env!("CARGO_PKG_VERSION")))),
        ["--help" | "-h"] => {
            print!("{HELP}");
            ExitCode::SUCCESS
        }
        ["check-policy", file] => report(check_policy(Path::new(file))),
        ["verify-receipts", file] => report(receipts::verify(Path::new(file)).map(|found| {
            format!(
                "{} receipts are intact. Last hash: {}",
                found.count, found.last_hash
            )
        })),
        [action, "--policy", policy, "--receipts", log, "--changes", folder, rest @ ..] => {
            let files = Files {
                policy: PathBuf::from(policy),
                receipts: PathBuf::from(log),
                folder: PathBuf::from(folder),
            };
            // An approved command starts elsewhere, so every path has to be complete.
            if ![&files.policy, &files.receipts, &files.folder]
                .iter()
                .all(|path| path.is_absolute())
            {
                eprintln!("Give the full path of the policy, the receipts and the folder.");
                return ExitCode::from(64);
            }
            if let ("carry", [name]) = (*action, rest) {
                return report(carry(&files, name).map(|()| String::new()));
            }
            let mut server = Server::new(files);
            let mut rest = rest;
            if let ["--as", "approver", after @ ..] = rest {
                server = server.for_approver();
                rest = after;
            }
            match (*action, rest) {
                ("serve", []) => serve(&mut server),
                ("call", [tool, arguments]) => call(&mut server, tool, arguments),
                _ => usage(),
            }
        }
        _ => usage(),
    }
}

fn usage() -> ExitCode {
    eprintln!("That command is not recognized.\n\n{HELP}");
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

fn check_policy(path: &Path) -> Outcome<String> {
    let now = clock::now();
    let policy = Policy::load(path, now)?;
    let mut lines = vec![format!("Policy for {} is valid.", policy.device_label)];
    if policy.disabled {
        lines.push("All commands are stopped.".into());
    }
    for approver in &policy.approvers {
        lines.push(format!(
            "{} may approve commands with its key.",
            approver.name
        ));
    }
    for grant in &policy.grants {
        let ends = if grant.expired(now) { "ended" } else { "ends" };
        lines.push(format!(
            "{}: {} in {} ({ends} {})",
            grant.id,
            grant.place,
            grant.folder.display(),
            grant.expires_at
        ));
        for known in &grant.commands {
            let more = if known.more { " and more words" } else { "" };
            let care = if known.care {
                ", always asks twice"
            } else {
                ""
            };
            lines.push(format!(
                "  {}: {} {}{more}{care}",
                known.title,
                known.program,
                known.words.join(" ")
            ));
        }
        if grant.anything {
            lines.push("  any other program, always asks twice".into());
        }
    }
    Ok(lines.join("\n"))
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

fn call(server: &mut Server, tool: &str, arguments: &str) -> ExitCode {
    let Ok(arguments) = serde_json::from_str::<Value>(arguments) else {
        return usage();
    };
    match server.run_tool(tool, &arguments, "command line") {
        Ok(answer) => {
            println!("{answer}");
            ExitCode::SUCCESS
        }
        Err(fault) => {
            println!("{}", json!({"error": fault.code, "message": fault.message}));
            ExitCode::FAILURE
        }
    }
}
