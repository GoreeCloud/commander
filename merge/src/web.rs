//! One request to a service on the internet.
//!
//! curl makes the connection, so no program here carries network code of its
//! own. Keys go to curl through a pipe and never appear in a list of running
//! programs, in an answer or in a receipt.

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};

use gc_commander::fault::{Fault, Outcome};
use rustix::fs::{fstat, open, FileType, Mode, OFlags};
use serde_json::Value;

const CURL: &str = "/usr/bin/curl";
const MAX_ANSWER: usize = 16 * 1024 * 1024;

/// Text inside quotation marks in a curl settings file.
fn quoted(text: &str) -> String {
    let mut safe = String::with_capacity(text.len() + 2);
    safe.push('"');
    for c in text.chars() {
        match c {
            '"' | '\\' => {
                safe.push('\\');
                safe.push(c);
            }
            '\n' => safe.push_str("\\n"),
            '\r' => safe.push_str("\\r"),
            '\t' => safe.push_str("\\t"),
            c => safe.push(c),
        }
    }
    safe.push('"');
    safe
}

/// A short file that only this account can open. `what` names it in a refusal.
pub fn private_text(path: &Path, what: &str) -> Outcome<String> {
    let refuse = |why: &str| Fault::unavailable(format!("{what} {why}."));
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let fd = open(path, flags, Mode::empty()).map_err(|_| refuse("is missing"))?;
    let stat = fstat(&fd).map_err(|_| refuse("cannot be checked"))?;
    if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile
        || stat.st_uid != rustix::process::geteuid().as_raw()
        || stat.st_mode & 0o077 != 0
    {
        return Err(refuse("is not in a private file of this account"));
    }
    let mut text = String::new();
    std::fs::File::from(fd)
        .take(1024)
        .read_to_string(&mut text)
        .map_err(|_| refuse("cannot be read"))?;
    Ok(text)
}

/// One request. Nothing is followed, repeated or remembered. `who` is named if nobody answers.
pub fn request(
    who: &str,
    method: &str,
    url: &str,
    headers: &[String],
    body: Option<&Value>,
) -> Outcome<(u16, Value)> {
    let lost = || Fault::unavailable(format!("{who} could not be reached."));
    let only = if url.starts_with("https://") {
        "=https"
    } else {
        "=http"
    };
    let mut settings = format!(
        "url = {}\nrequest = {}\nproto = {}\nnoproxy = \"*\"\nsilent\nconnect-timeout = 10\nmax-time = 30\nmax-filesize = {MAX_ANSWER}\nwrite-out = \"\\n%{{http_code}}\"\n",
        quoted(url), quoted(method), quoted(only));
    for header in headers {
        settings.push_str(&format!("header = {}\n", quoted(header)));
    }
    if let Some(body) = body {
        settings.push_str(&format!(
            "header = \"Content-Type: application/json\"\ndata-raw = {}\n",
            quoted(&body.to_string())
        ));
    }
    let mut child = Command::new(CURL)
        .args(["-q", "--config", "-"])
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| Fault::unavailable("curl is missing on this computer."))?;
    let written = child
        .stdin
        .take()
        .map(|mut pipe| pipe.write_all(settings.as_bytes()));
    let output = child.wait_with_output().map_err(|_| lost())?;
    if !matches!(written, Some(Ok(())))
        || !output.status.success()
        || output.stdout.len() > MAX_ANSWER
    {
        return Err(lost());
    }
    let text = String::from_utf8(output.stdout).map_err(|_| lost())?;
    let (body, status) = text.rsplit_once('\n').ok_or_else(lost)?;
    let status = status.parse().map_err(|_| lost())?;
    Ok((status, serde_json::from_str(body).unwrap_or(Value::Null)))
}
