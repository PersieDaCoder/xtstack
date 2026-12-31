use std::cmp::Ordering;
use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::ado_http::client::{HttpRequest, Method, Transport};

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const RELEASES_API: &str = "https://api.github.com/repos/PersieDaCoder/xtstack/releases/latest";
pub const RELEASES_PAGE: &str = "https://github.com/PersieDaCoder/xtstack/releases";
const RELEASE_HTTP_PREFIX: &str = "https://github.com/PersieDaCoder/xtstack/releases/";
const RELEASE_DOWNLOAD_PREFIX: &str = "https://github.com/PersieDaCoder/xtstack/releases/download/";
pub const CHECKSUMS_ASSET: &str = "SHA256SUMS";
const UPDATE_LIMIT: u64 = 512 * 1024;
const SUMS_LIMIT: u64 = 128 * 1024;
pub const MAX_DOWNLOAD_BYTES: u64 = 300 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
}

/// The release package a running copy of the app needs for an in-app update.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Package {
    MacApp,
    WindowsInstaller,
    LinuxAppImage(&'static str),
}

impl Package {
    pub fn asset_name(self, version: &str) -> String {
        match self {
            Package::MacApp => format!("xtstack-{version}-macos-universal.zip"),
            Package::WindowsInstaller => format!("xtstack-{version}-windows-x86_64-setup.exe"),
            Package::LinuxAppImage(arch) => format!("xtstack-{version}-linux-{arch}.AppImage"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Latest {
    pub tag: String,
    pub version: String,
    pub name: String,
    pub url: String,
    pub assets: Vec<Asset>,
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

fn release_assets(value: &Value) -> Vec<Asset> {
    value
        .get("assets")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|item| {
                    let name = item.get("name").and_then(Value::as_str)?.trim();
                    if name.is_empty() || name.contains('/') || name.contains('\\') || name.contains("..") {
                        return None;
                    }
                    let url = item.get("browser_download_url").and_then(Value::as_str)?;
                    if !url.starts_with(RELEASE_DOWNLOAD_PREFIX) {
                        return None;
                    }
                    let size = item.get("size").and_then(Value::as_u64).unwrap_or(0);
                    Some(Asset { name: name.to_owned(), url: url.to_owned(), size })
                })
                .collect()
        })
        .unwrap_or_default()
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
            assets: release_assets(&value),
        },
    })
}

pub fn find_asset<'a>(assets: &'a [Asset], name: &str) -> Option<&'a Asset> {
    assets.iter().find(|asset| asset.name == name)
}

/// Reads the matching SHA-256 from the release's `SHA256SUMS` file.
pub fn checksum_for(sums: &str, name: &str) -> Option<String> {
    for line in sums.lines() {
        let mut parts = line.split_whitespace();
        let (Some(hash), Some(file)) = (parts.next(), parts.next()) else { continue };
        let file = file.strip_prefix('*').unwrap_or(file);
        if file == name && hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()) {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

pub fn sha256_hex(data: &[u8]) -> String {
    hex(&Sha256::digest(data))
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// Reads the small `SHA256SUMS` text from the release. GitHub redirects release
/// asset links to its download host, so this follows redirects itself.
pub fn fetch_checksums(asset: &Asset) -> Result<String, String> {
    if !asset.url.starts_with(RELEASE_DOWNLOAD_PREFIX) {
        return Err("the release checksums link is not from this project".into());
    }
    let config = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(10)
        .https_only(true)
        .timeout_global(Some(Duration::from_secs(60)))
        .build();
    let agent: ureq::Agent = config.into();
    let user_agent = format!("xtstack/{CURRENT_VERSION}");
    let response = agent
        .get(&asset.url)
        .header("User-Agent", user_agent.as_str())
        .header("Accept", "application/octet-stream")
        .call()
        .map_err(|error| format!("could not read the release checksums ({error})"))?;
    let status = response.status().as_u16();
    if !(200..=299).contains(&status) {
        return Err(format!("GitHub answered HTTP {status} for the release checksums"));
    }
    let mut body = Vec::new();
    response
        .into_body()
        .into_reader()
        .take(SUMS_LIMIT + 1)
        .read_to_end(&mut body)
        .map_err(|error| format!("could not read the release checksums ({error})"))?;
    if body.len() as u64 > SUMS_LIMIT {
        return Err("the release checksums were too large".into());
    }
    String::from_utf8(body).map_err(|_| "the release checksums were not text".into())
}

/// Downloads a release package to `dest` and verifies its SHA-256 before returning.
/// A failed or mismatched download removes the partial file.
pub fn download_asset(url: &str, expected: &str, dest: &Path, max_bytes: u64) -> Result<(), String> {
    if !url.starts_with(RELEASE_DOWNLOAD_PREFIX) {
        return Err("the update download link is not from this project".into());
    }
    if expected.len() != 64 || !expected.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("the update checksum is not valid".into());
    }
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|error| format!("could not make the update folder ({error})"))?;
    }
    let config = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(10)
        .https_only(true)
        .timeout_global(Some(Duration::from_secs(600)))
        .build();
    let agent: ureq::Agent = config.into();
    let user_agent = format!("xtstack/{CURRENT_VERSION}");
    let result = (|| -> Result<(), String> {
        let response =
            agent.get(url).header("User-Agent", user_agent.as_str()).call().map_err(|error| format!("could not reach GitHub ({error})"))?;
        let status = response.status().as_u16();
        if !(200..=299).contains(&status) {
            return Err(format!("GitHub answered HTTP {status} for the update"));
        }
        let mut file = std::fs::File::create(dest).map_err(|error| format!("could not save the update ({error})"))?;
        let mut reader = response.into_body().into_reader();
        let mut hasher = Sha256::new();
        let mut total = 0_u64;
        let mut buf = [0_u8; 64 * 1024];
        loop {
            let read = reader.read(&mut buf).map_err(|error| format!("the update download stopped ({error})"))?;
            if read == 0 {
                break;
            }
            total += read as u64;
            if total > max_bytes {
                return Err("the update download was larger than expected".into());
            }
            file.write_all(&buf[..read]).map_err(|error| format!("could not save the update ({error})"))?;
            hasher.update(&buf[..read]);
        }
        let _ = file.flush();
        let _ = file.sync_all();
        drop(file);
        let digest = hex(&hasher.finalize());
        if !digest.eq_ignore_ascii_case(expected) {
            return Err("the downloaded update did not match its checksum".into());
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(dest);
    }
    result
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
