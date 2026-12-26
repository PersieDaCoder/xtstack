use std::cmp::Ordering;

use serde_json::Value;

use crate::client::{HttpRequest, Method, Transport};

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const RELEASES_API: &str = "https://api.github.com/repos/PersieDaCoder/xtstack/releases/latest";
pub const RELEASES_PAGE: &str = "https://github.com/PersieDaCoder/xtstack/releases";
const RELEASE_HTTP_PREFIX: &str = "https://github.com/PersieDaCoder/xtstack/releases/";
const UPDATE_LIMIT: u64 = 512 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Latest {
    pub tag: String,
    pub version: String,
    pub name: String,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub current: String,
    pub latest: Latest,
    pub newer: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Pre {
    Num(u64),
    Word(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Version {
    nums: [u64; 3],
    pre: Vec<Pre>,
}

impl Version {
    fn parse(text: &str) -> Option<Version> {
        let text = text.trim();
        let text = text.strip_prefix('v').or_else(|| text.strip_prefix('V')).unwrap_or(text);
        let main = text.split('+').next()?;
        let (core, pre) = match main.split_once('-') {
            Some((core, pre)) => (core, Some(pre)),
            None => (main, None),
        };
        let parts: Vec<&str> = core.split('.').collect();
        if parts.is_empty() || parts.len() > 3 || parts.iter().any(|part| part.is_empty() || !part.chars().all(|c| c.is_ascii_digit())) {
            return None;
        }
        let mut nums = [0_u64; 3];
        for (slot, part) in nums.iter_mut().zip(parts) {
            *slot = part.parse().ok()?;
        }
        let pre = match pre {
            None => Vec::new(),
            Some("") => return None,
            Some(text) => {
                let mut out = Vec::new();
                for id in text.split('.') {
                    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
                        return None;
                    }
                    out.push(if id.chars().all(|c| c.is_ascii_digit()) {
                        Pre::Num(id.parse().unwrap_or(u64::MAX))
                    } else {
                        Pre::Word(id.to_owned())
                    });
                }
                out
            }
        };
        Some(Version { nums, pre })
    }

    fn order(&self, other: &Version) -> Ordering {
        self.nums.cmp(&other.nums).then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
            (true, true) => Ordering::Equal,
            (true, false) => Ordering::Greater,
            (false, true) => Ordering::Less,
            (false, false) => {
                for (a, b) in self.pre.iter().zip(&other.pre) {
                    let ordering = match (a, b) {
                        (Pre::Num(a), Pre::Num(b)) => a.cmp(b),
                        (Pre::Num(_), Pre::Word(_)) => Ordering::Less,
                        (Pre::Word(_), Pre::Num(_)) => Ordering::Greater,
                        (Pre::Word(a), Pre::Word(b)) => a.cmp(b),
                    };
                    if ordering != Ordering::Equal {
                        return ordering;
                    }
                }
                self.pre.len().cmp(&other.pre.len())
            }
        })
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.nums[0], self.nums[1], self.nums[2])?;
        if !self.pre.is_empty() {
            write!(f, "-")?;
            for (i, id) in self.pre.iter().enumerate() {
                if i > 0 {
                    write!(f, ".")?;
                }
                match id {
                    Pre::Num(n) => write!(f, "{n}")?,
                    Pre::Word(w) => write!(f, "{w}")?,
                }
            }
        }
        Ok(())
    }
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    match (Version::parse(latest), Version::parse(current)) {
        (Some(latest), Some(current)) => latest.order(&current) == Ordering::Greater,
        _ => false,
    }
}

fn release_url(value: &Value) -> String {
    value
        .get("html_url")
        .and_then(Value::as_str)
        .filter(|url| url.starts_with(RELEASE_HTTP_PREFIX))
        .map(str::to_owned)
        .unwrap_or_else(|| RELEASES_PAGE.to_owned())
}

pub fn parse_release(body: &[u8], current: &str) -> Result<Report, String> {
    let value: Value = serde_json::from_slice(body).map_err(|_| "GitHub sent a release that could not be read".to_string())?;
    let tag = value
        .get("tag_name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|tag| !tag.is_empty())
        .ok_or_else(|| "the latest release has no tag".to_string())?;
    let latest = Version::parse(tag).ok_or_else(|| format!("the latest release tag {tag} is not a version"))?;
    let current_version = Version::parse(current).ok_or_else(|| format!("the current version {current} is not a version"))?;
    let name = value.get("name").and_then(Value::as_str).map(str::trim).filter(|name| !name.is_empty()).unwrap_or(tag);
    Ok(Report {
        current: current_version.to_string(),
        newer: latest.order(&current_version) == Ordering::Greater,
        latest: Latest {
            tag: tag.to_owned(),
            version: latest.to_string(),
            name: name.to_owned(),
            url: release_url(&value),
        },
    })
}

pub fn check_with(transport: &dyn Transport, current: &str) -> Result<Report, String> {
    let request = HttpRequest {
        method: Method::Get,
        url: RELEASES_API.to_owned(),
        headers: vec![
            ("Accept".into(), "application/vnd.github+json".into()),
            ("User-Agent".into(), format!("xtstack/{CURRENT_VERSION}")),
            ("X-GitHub-Api-Version".into(), "2022-11-28".into()),
        ],
        body: None,
        max_bytes: UPDATE_LIMIT,
    };
    let response = transport.send(&request).map_err(|error| format!("could not reach GitHub ({error})"))?;
    match response.status {
        404 => return Err("no release has been published yet".into()),
        403 | 429 => return Err(format!("GitHub refused the update check (HTTP {}). Try again later", response.status)),
        status if !(200..300).contains(&status) => return Err(format!("GitHub answered HTTP {status}")),
        _ => {}
    }
    if response.too_large {
        return Err("the GitHub reply was too large".into());
    }
    parse_release(&response.body, current)
}

pub fn check(transport: &dyn Transport) -> Result<Report, String> {
    check_with(transport, CURRENT_VERSION)
}
