use std::path::{Path, PathBuf};
use std::process::ExitCode;

use gc_commander::fault::Fault;
use gc_commander::policy::Policy;
use gc_commander::receipts::{self, Receipts};
use gc_commander::{clock, mcp};

const HELP: &str = "GoreeCloud Commander device core (development preview)

Usage:
  gc-commander serve --policy FILE --receipts FILE   Answer MCP requests on standard input
  gc-commander check-policy FILE                     Check a policy and list its grants
  gc-commander verify-receipts FILE                  Check that no receipt was changed
  gc-commander --version

It reads only what the policy names, runs only programs the policy approves, and
opens no network port.
";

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
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["serve", "--policy", policy, "--receipts", log] => serve(policy, log),
        ["check-policy", file] => check_policy(Path::new(file)),
        ["verify-receipts", file] => report(receipts::verify(Path::new(file)).map(|found| {
            format!(
                "{} receipts are intact. Last hash: {}",
                found.count, found.last_hash
            )
        })),
        ["--version"] => report(Ok(format!("gc-commander {}", env!("CARGO_PKG_VERSION")))),
        ["--help" | "-h"] => {
            print!("{HELP}");
            ExitCode::SUCCESS
        }
        _ => usage("That command is not recognized."),
    }
}

fn usage(problem: &str) -> ExitCode {
    eprintln!("{problem}\n\n{HELP}");
    ExitCode::from(64)
}

fn report(outcome: Result<String, Fault>) -> ExitCode {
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

fn check_policy(path: &Path) -> ExitCode {
    let now = clock::now();
    report(Policy::load(path, now).map(|policy| {
        let mut text = format!("Policy for {} is valid.", policy.device_label);
        if policy.disabled {
            text.push_str("\nAll access is stopped.");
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
            }
        }
        text
    }))
}

fn serve(policy: &str, log: &str) -> ExitCode {
    let mut server = mcp::Server::new(PathBuf::from(policy), Receipts::new(log));
    match mcp::serve(
        &mut server,
        std::io::stdin().lock(),
        std::io::stdout().lock(),
    ) {
        Ok(()) => ExitCode::SUCCESS,
        // The client closing its end is a normal way to finish.
        Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(_) => {
            eprintln!("The connection to the client failed.");
            ExitCode::FAILURE
        }
    }
}
