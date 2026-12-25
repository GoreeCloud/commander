//! The few requests to GitHub that a merge needs.
//!
//! curl makes the connection, so this program carries no network code of its
//! own. The key goes to curl through a pipe and never appears in a list of
//! running programs, in an answer or in a receipt.

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};

use gc_commander::fault::{Fault, Outcome};
use rustix::fs::{fstat, open, FileType, Mode, OFlags};
use serde_json::Value;

const CURL: &str = "/usr/bin/curl";
/// GitHub supports this version until March 10, 2028.
const VERSION: &str = "2022-11-28";
const MAX_ANSWER: usize = 16 * 1024 * 1024;
const PER_PAGE: usize = 100;
const MAX_PAGES: usize = 10;

pub struct GitHub {
    api: String,
    key: String,
}

/// The key stays out of anything that is printed.
impl std::fmt::Debug for GitHub {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GitHub")
            .field("api", &self.api)
            .finish_non_exhaustive()
    }
}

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

fn read_key(path: &Path) -> Outcome<String> {
    let refuse = |why: &str| Fault::unavailable(format!("The key for GitHub {why}."));
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let fd = open(path, flags, Mode::empty()).map_err(|_| refuse("is missing"))?;
    let stat = fstat(&fd).map_err(|_| refuse("cannot be checked"))?;
    if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile
        || stat.st_uid != rustix::process::geteuid().as_raw()
        || stat.st_mode & 0o077 != 0
    {
        return Err(refuse("is not in a private file of this account"));
    }
    let mut key = String::new();
    std::fs::File::from(fd)
        .take(1024)
        .read_to_string(&mut key)
        .map_err(|_| refuse("cannot be read"))?;
    let key = key.trim();
    if !(20..=255).contains(&key.len())
        || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Err(refuse("does not look like one"));
    }
    Ok(key.to_owned())
}

impl GitHub {
    pub fn new(api: &str, token_file: &Path) -> Outcome<Self> {
        Ok(Self {
            api: api.to_owned(),
            key: read_key(token_file)?,
        })
    }

    /// One request. Nothing is followed, repeated or remembered.
    fn send(&self, method: &str, path: &str, body: Option<&Value>) -> Outcome<(u16, Value)> {
        let lost = || Fault::unavailable("GitHub could not be reached.");
        let only = if self.api.starts_with("https://") {
            "=https"
        } else {
            "=http"
        };
        let mut settings = format!(
            "url = {}\nrequest = {}\nproto = {}\nnoproxy = \"*\"\nsilent\nconnect-timeout = 10\nmax-time = 30\nmax-filesize = {MAX_ANSWER}\nwrite-out = \"\\n%{{http_code}}\"\n",
            quoted(&format!("{}{path}", self.api)), quoted(method), quoted(only));
        for header in [
            format!("Authorization: Bearer {}", self.key),
            "Accept: application/vnd.github+json".into(),
            format!("X-GitHub-Api-Version: {VERSION}"),
            "User-Agent: gc-merge".into(),
        ] {
            settings.push_str(&format!("header = {}\n", quoted(&header)));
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

    pub fn get(&self, path: &str) -> Outcome<Value> {
        match self.send("GET", path, None)? {
            (200, value) => Ok(value),
            (404, _) => Err(Fault::new(
                "not_found",
                "GitHub does not show that to this key.",
            )),
            (401 | 403, _) => Err(Fault::unavailable(
                "GitHub refused the key, or it was used too often.",
            )),
            (status, _) => Err(Fault::unavailable(format!(
                "GitHub answered with {status}."
            ))),
        }
    }

    /// Every entry of a list, or a refusal if it is too long to look through.
    pub fn list(&self, path: &str, key: Option<&str>) -> Outcome<Vec<Value>> {
        let mut all = Vec::new();
        for page in 1..=MAX_PAGES {
            let mut answer = self.get(&format!("{path}?per_page={PER_PAGE}&page={page}"))?;
            let part = match key {
                Some(key) => answer.get_mut(key).map(Value::take),
                None => Some(answer),
            };
            let Some(Value::Array(part)) = part else {
                return Err(Fault::unavailable(
                    "GitHub gave an answer that makes no sense.",
                ));
            };
            let more = part.len() >= PER_PAGE;
            all.extend(part);
            if !more {
                return Ok(all);
            }
        }
        Err(Fault::new(
            "too_large",
            "That pull request is too large to look through.",
        ))
    }

    /// The only request that changes something.
    pub fn merge(&self, repository: &str, pull: u64, body: &Value) -> Outcome<(u16, Value)> {
        self.send(
            "PUT",
            &format!("/repos/{repository}/pulls/{pull}/merge"),
            Some(body),
        )
    }
}
