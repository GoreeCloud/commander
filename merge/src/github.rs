//! The few requests to GitHub that a merge needs.

use std::path::Path;

use gc_commander::fault::{Fault, Outcome};
use serde_json::Value;

use crate::web;

/// GitHub supports this version until March 10, 2028.
const VERSION: &str = "2022-11-28";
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

fn read_key(path: &Path) -> Outcome<String> {
    let text = web::private_text(path, "The key for GitHub")?;
    let key = text.trim();
    if !(20..=255).contains(&key.len())
        || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Err(Fault::unavailable(
            "The key for GitHub does not look like one.",
        ));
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

    fn send(&self, method: &str, path: &str, body: Option<&Value>) -> Outcome<(u16, Value)> {
        let headers = [
            format!("Authorization: Bearer {}", self.key),
            "Accept: application/vnd.github+json".into(),
            format!("X-GitHub-Api-Version: {VERSION}"),
            "User-Agent: gc-merge".into(),
        ];
        web::request(
            "GitHub",
            method,
            &format!("{}{path}", self.api),
            &headers,
            body,
        )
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
