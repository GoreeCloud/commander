//! Versions of a website at Cloudflare Pages, and making an earlier one live.

use gc_commander::clock;
use gc_commander::fault::{Fault, Outcome};
use gc_merge::web;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::policy::{Policy, Site};

const CLOUDFLARE: &str = "https://api.cloudflare.com/client/v4";
const PER_PAGE: usize = 25;
const MAX_PAGES: usize = 8;

/// One version, as the owner knows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Version {
    pub id: String,
    pub made: String,
    pub title: String,
    pub commit: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteChange {
    pub site: String,
    pub addresses: Vec<String>,
    pub live: Version,
    pub back: Version,
    /// Where the older version can be seen before it is live.
    pub look: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteArgs {
    pub site: String,
    version: String,
}

fn odd() -> Fault {
    Fault::unavailable("Cloudflare gave an answer that makes no sense.")
}

fn text<'a>(value: &'a Value, at: &str) -> Option<&'a str> {
    value.pointer(at).and_then(Value::as_str)
}

fn good_number(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(place, b)| {
            if matches!(place, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                matches!(b, b'0'..=b'9' | b'a'..=b'f')
            }
        })
}

fn good_look(url: &str) -> bool {
    url.len() <= 200
        && url
            .strip_prefix("https://")
            .and_then(|host| host.strip_suffix(".pages.dev"))
            .is_some_and(|host| {
                !host.is_empty()
                    && host.split('.').all(|label| {
                        !label.is_empty()
                            && label
                                .bytes()
                                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
                    })
            })
}

fn version(value: &Value) -> Outcome<Version> {
    let id = text(value, "/id")
        .filter(|id| good_number(id))
        .ok_or_else(odd)?;
    let made = text(value, "/created_on")
        .and_then(|made| made.get(..19))
        .map(|made| format!("{made}Z"))
        .filter(|made| clock::parse_utc(made).is_some())
        .ok_or_else(odd)?;
    let about = "/deployment_trigger/metadata";
    let title: String = text(value, &format!("{about}/commit_message"))
        .unwrap_or_default()
        .lines()
        .next()
        .unwrap_or_default()
        .chars()
        .take(200)
        .collect();
    let commit = text(value, &format!("{about}/commit_hash"))
        .filter(|id| id.len() == 40 && id.bytes().all(|b| b.is_ascii_hexdigit()))
        .unwrap_or_default();
    Ok(Version {
        id: id.to_owned(),
        made,
        title,
        commit: commit.to_owned(),
    })
}

/// Why a version cannot be made live, if it cannot.
fn unfit(value: &Value) -> Option<&'static str> {
    if text(value, "/environment") != Some("production") {
        return Some("That version was only a preview, so it cannot be made live.");
    }
    if text(value, "/latest_stage/name") != Some("deploy")
        || text(value, "/latest_stage/status") != Some("success")
    {
        return Some("That version was never finished, so it cannot be made live.");
    }
    None
}

pub struct Pages {
    base: String,
    headers: Vec<String>,
}

/// The key stays out of anything that is printed.
impl std::fmt::Debug for Pages {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pages").finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Keys {
    account_id: String,
    api_token: String,
}

impl Pages {
    pub fn new(policy: &Policy, grant: &Site) -> Outcome<Self> {
        let what = "The key for Cloudflare";
        let keys: Keys = serde_json::from_str(&web::private_text(&grant.keys_file, what)?)
            .map_err(|_| Fault::unavailable(format!("{what} does not look like one.")))?;
        let account = &keys.account_id;
        let token = &keys.api_token;
        if account.len() != 32
            || !account
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
            || !(20..=256).contains(&token.len())
            || !token
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
        {
            return Err(Fault::unavailable(format!(
                "{what} does not look like one."
            )));
        }
        let api = policy
            .test_api
            .as_ref()
            .map_or_else(|| CLOUDFLARE.to_owned(), |api| format!("{api}/cloudflare"));
        Ok(Self {
            base: format!("{api}/accounts/{account}/pages/projects/{}", grant.site),
            headers: vec![
                format!("Authorization: Bearer {token}"),
                "Accept: application/json".into(),
                "User-Agent: gc-web".into(),
            ],
        })
    }

    fn send(&self, method: &str, path: &str) -> Outcome<Value> {
        let body = (method == "POST").then(|| json!({}));
        let (status, mut answer) = web::request(
            "Cloudflare",
            method,
            &format!("{}{path}", self.base),
            &self.headers,
            body.as_ref(),
        )?;
        if status == 200 && answer.get("success").and_then(Value::as_bool) == Some(true) {
            return answer.get_mut("result").map(Value::take).ok_or_else(odd);
        }
        Err(match status {
            401 | 403 => Fault::new("refused", "The key for Cloudflare may not do that."),
            404 => Fault::new("not_found", "Cloudflare does not show that to this key."),
            400..=499 => Fault::new("refused", "Cloudflare refused it."),
            _ => Fault::unavailable("Cloudflare did not answer as expected."),
        })
    }

    /// The version that visitors see, and the website's own addresses.
    pub fn live(&self) -> Outcome<(Version, Vec<String>)> {
        let project = self.send("GET", "")?;
        let live = project
            .get("canonical_deployment")
            .filter(|live| !live.is_null())
            .ok_or_else(|| {
                Fault::new(
                    "not_ready",
                    "The website has no live version to go back from.",
                )
            })?;
        let addresses = project
            .get("domains")
            .and_then(Value::as_array)
            .ok_or_else(odd)?
            .iter()
            .filter_map(Value::as_str)
            .filter(|name| {
                name.len() <= 253
                    && name.bytes().all(|b| {
                        b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'.')
                    })
            })
            .map(str::to_owned)
            .take(20)
            .collect();
        Ok((version(live)?, addresses))
    }

    /// Find one version by its number, or by the first 8 characters of it.
    fn find(&self, wanted: &str) -> Outcome<Value> {
        let whole = good_number(wanted);
        if !whole
            && (wanted.len() != 8
                || !wanted
                    .bytes()
                    .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
        {
            return Err(Fault::invalid(
                "version must be the 8 characters that site_versions shows.",
            ));
        }
        if whole {
            return self.send("GET", &format!("/deployments/{wanted}"));
        }
        for page in 1..=MAX_PAGES {
            let list = self.send(
                "GET",
                &format!("/deployments?page={page}&per_page={PER_PAGE}"),
            )?;
            let list = list.as_array().ok_or_else(odd)?;
            let mut found = list
                .iter()
                .filter(|v| text(v, "/id").is_some_and(|id| id.starts_with(wanted)));
            match (found.next(), found.next()) {
                (Some(one), None) => return Ok(one.clone()),
                (Some(_), Some(_)) => return Err(odd()),
                _ => {}
            }
            if list.len() < PER_PAGE {
                break;
            }
        }
        Err(Fault::new(
            "not_found",
            "The website has no such version, or it is too old.",
        ))
    }

    pub fn plan(&self, a: &SiteArgs) -> Outcome<SiteChange> {
        let (live, addresses) = self.live()?;
        let found = self.find(&a.version)?;
        if let Some(why) = unfit(&found) {
            return Err(Fault::new("not_ready", why));
        }
        let back = version(&found)?;
        if back.id == live.id {
            return Err(Fault::invalid("That version is live already."));
        }
        let look = text(&found, "/url")
            .map(|url| url.trim_end_matches('/'))
            .filter(|url| good_look(url))
            .ok_or_else(odd)?
            .to_owned();
        Ok(SiteChange {
            site: a.site.clone(),
            addresses,
            live,
            back,
            look,
        })
    }

    /// Whether the version can still be made live.
    pub fn fit(&self, change: &SiteChange) -> Outcome<Option<&'static str>> {
        let found = self.find(&change.back.id)?;
        if version(&found)? != change.back {
            return Ok(Some("Cloudflare describes that version differently now."));
        }
        Ok(unfit(&found))
    }

    /// The only request that changes something.
    pub fn go_back(&self, change: &SiteChange) -> Outcome<()> {
        self.send("POST", &format!("/deployments/{}/rollback", change.back.id))
            .map(|_| ())
    }
}
