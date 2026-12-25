use std::path::{Path, PathBuf};
use std::process::ExitCode;

use gc_commander::fault::Outcome;
use gc_commander::mcp::{self, Speaker};
use gc_commander::{clock, receipts};
use gc_merge::policy::Policy;
use gc_merge::server::Server;
use serde_json::{json, Value};

const HELP: &str = "GoreeCloud merges (development preview)

Merges a pull request only after the owner approved exactly that version on a phone.

  gc-merge serve FILES [--as approver]          Answer MCP requests on standard input
  gc-merge call FILES [--as approver] TOOL JSON Use one tool and print its answer
  gc-merge check-policy POLICY                  Check a policy and list its projects
  gc-merge verify-receipts RECEIPTS             Check that no receipt was changed
  gc-merge --version

FILES means: --policy FILE --receipts FILE --changes FOLDER, in this order.
With --as approver it answers the owner's phone instead of an AI client.
";

fn main() -> ExitCode {
    if gc_commander::inherited::close_inherited_files().is_err() {
        eprintln!("The open files cannot be checked, so nothing starts.");
        return ExitCode::FAILURE;
    }
    let args: Vec<String> = match std::env::args_os()
        .skip(1)
        .map(std::ffi::OsString::into_string)
        .collect()
    {
        Ok(args) => args,
        Err(_) => return usage(),
    };
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["--version"] => report(Ok(format!("gc-merge {}", env!("CARGO_PKG_VERSION")))),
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
            let mut server = Server::new(policy, *log, Some(PathBuf::from(folder)));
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
        lines.push("All merges are stopped.".into());
    }
    if policy.api() != gc_merge::policy::GITHUB {
        lines.push("It talks to a stand-in for GitHub on this computer.".into());
    }
    for approver in &policy.approvers {
        lines.push(format!(
            "{} may approve merges with its key.",
            approver.name
        ));
    }
    for grant in &policy.grants {
        let ends = if grant.expired(now) { "ended" } else { "ends" };
        lines.push(format!(
            "{}: into {} of {}, by {} ({ends} {})",
            grant.id,
            grant.branch,
            grant.repository,
            grant.method.name(),
            grant.expires_at
        ));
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
