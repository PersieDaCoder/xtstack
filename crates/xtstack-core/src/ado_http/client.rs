use std::fmt;
use std::io::Read;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use base64::Engine;
use serde_json::Value;
use url::Url;

use crate::accounts::credentials::Secret;
use crate::ado_http::cache::Cache;
use crate::ado_http::memo::Memo;

const HOSTS: [&str; 4] = ["dev.azure.com", "vssps.dev.azure.com", "app.vssps.visualstudio.com", "almsearch.dev.azure.com"];
pub(crate) const READ_ONLY_POSTS: [&str; 2] = ["/_apis/wit/wiql", "/_apis/wit/workitemsbatch"];
const ATTEMPTS: u32 = 3;
const LONGEST_PAUSE: u64 = 60;
const JSON_LIMIT: u64 = 32 * 1024 * 1024;
const WRITE_QUERY: [&str; 3] = ["api-version", "fileName", "uploadType"];
const SLOWEST_UPLOAD: u64 = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Patch,
    Put,
    Delete,
}

#[derive(Clone, Debug)]
pub enum Payload {
    Nothing,
    Json(Value),
    Patch(Value),
    Bytes(Vec<u8>),
}

#[derive(Clone)]
pub struct HttpRequest {
    pub method: Method,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
    pub max_bytes: u64,
}

impl HttpRequest {
    /// A request to another service. What is kept for Azure DevOps says nothing about it.
    pub(crate) fn is_foreign(&self) -> bool {
        self.headers.iter().any(|(name, value)| name == "User-Agent" && value == crate::connectors::rest_client::AGENT)
    }
}

impl fmt::Debug for HttpRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let headers: Vec<(&str, &str)> = self
            .headers
            .iter()
            .map(|(name, value)| {
                let shown = if name.eq_ignore_ascii_case("authorization") { "***" } else { value };
                (name.as_str(), shown)
            })
            .collect();
        f.debug_struct("HttpRequest")
            .field("method", &self.method)
            .field("url", &self.url)
            .field("headers", &headers)
            .field("max_bytes", &self.max_bytes)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Debug)]
pub struct HttpResponse {
    pub status: u16,
    pub content_type: String,
    pub retry_after: Option<u64>,
    pub body: Vec<u8>,
    pub too_large: bool,
}

impl HttpResponse {
    fn wait(&self) -> Option<u32> {
        self.retry_after.map(|wait| u32::try_from(wait).unwrap_or(u32::MAX))
    }
}

#[derive(Clone, Debug)]
pub struct RawReply {
    pub status: u16,
    pub content_type: String,
    pub body: Vec<u8>,
}

pub trait Transport: Sync {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, String>;

    fn pause(&self, duration: Duration) {
        std::thread::sleep(duration);
    }

    fn memo(&self) -> Option<&Memo> {
        None
    }

    /// What this transport keeps between requests, if anything.
    fn cache(&self) -> Option<&Cache> {
        None
    }

    /// Drops everything kept, because an account or a PAT changed.
    fn forget(&self) {}

    /// Drops the data that was read, so that the next read asks the server. Who is signed in stays.
    fn stale(&self) {}
}

pub struct UreqTransport {
    agent: ureq::Agent,
    memo: Memo,
}

impl UreqTransport {
    pub fn new(https_only: bool) -> Self {
        let config = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0)
            .https_only(https_only)
            .timeout_global(Some(Duration::from_secs(60)))
            // Lists read `live::WIDTH` wide, two loads at a time. ureq keeps 3 per host by default and opens the others again.
            .max_idle_connections(64)
            .max_idle_connections_per_host(48)
            .build();
        Self { agent: config.into(), memo: Memo::default() }
    }
}

impl Transport for UreqTransport {
    fn memo(&self) -> Option<&Memo> {
        Some(&self.memo)
    }

    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, String> {
        let body = request.body.as_deref();
        let limit = Duration::from_secs(60 + body.map_or(0, |b| b.len() as u64 / SLOWEST_UPLOAD));
        let result = match request.method {
            Method::Get | Method::Delete => {
                let mut builder =
                    if request.method == Method::Get { self.agent.get(&request.url) } else { self.agent.delete(&request.url) };
                for (name, value) in &request.headers {
                    builder = builder.header(name, value);
                }
                match body.filter(|_| request.method == Method::Delete) {
                    Some(body) => builder.force_send_body().send(body),
                    None => builder.call(),
                }
            }
            Method::Post | Method::Patch | Method::Put => {
                let mut builder = match request.method {
                    Method::Post => self.agent.post(&request.url),
                    Method::Patch => self.agent.patch(&request.url),
                    _ => self.agent.put(&request.url),
                };
                for (name, value) in &request.headers {
                    builder = builder.header(name, value);
                }
                builder.config().timeout_global(Some(limit)).build().send(body.unwrap_or_default())
            }
        };
        let response = result.map_err(|error| error.to_string())?;
        let status = response.status().as_u16();
        let header = |name: &str| response.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_string);
        let content_type = header("content-type").unwrap_or_default();
        let retry_after = header("retry-after").and_then(|v| v.trim().parse().ok());
        let mut body = Vec::new();
        response
            .into_body()
            .into_reader()
            .take(request.max_bytes.saturating_add(1))
            .read_to_end(&mut body)
            .map_err(|error| error.kind().to_string())?;
        let too_large = body.len() as u64 > request.max_bytes;
        if too_large {
            body.truncate(request.max_bytes as usize);
        }
        Ok(HttpResponse { status, content_type, retry_after, body, too_large })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    NotSignedIn,
    Unauthorized,
    Forbidden,
    NotFound,
    Conflict,
    Rejected,
    NoAccount,
    Throttled,
    Http,
    Network,
    Blocked,
    Unexpected,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdoError {
    pub kind: ErrorKind,
    pub status: Option<u16>,
    pub account: Box<str>,
    pub org: Box<str>,
    pub key: Box<str>,
    pub operation: &'static str,
    pub target: Box<str>,
    pub hint: String,
    pub retry_after: Option<u32>,
    pub unsure: bool,
}

impl fmt::Display for AdoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Nobody is known yet when a new token is tested.
        if !self.account.is_empty() {
            write!(f, "{} on ", self.account)?;
        }
        f.write_str(&self.org)?;
        if !self.key.is_empty() {
            write!(f, " (PAT `{}`)", self.key)?;
        }
        write!(f, ": {}", self.operation)?;
        if !self.target.is_empty() {
            write!(f, " in {}", self.target)?;
        }
        write!(f, " failed: {}", self.hint)
    }
}

impl std::error::Error for AdoError {}

#[derive(Clone)]
pub struct Client<'a> {
    transport: &'a dyn Transport,
    token: &'a Secret,
    org: String,
    account: String,
    key: String,
    fresh: bool,
    /// Seconds that the server asked a [`fresh`](Self::ask_the_server) client to wait.
    slow: Arc<AtomicU64>,
}

struct Call {
    operation: &'static str,
    scope: &'static str,
}

impl<'a> Client<'a> {
    pub fn new(transport: &'a dyn Transport, token: &'a Secret, org: &str, account: &str) -> Self {
        Self {
            transport,
            token,
            org: org.to_string(),
            account: account.to_string(),
            key: String::new(),
            fresh: false,
            slow: Arc::default(),
        }
    }

    /// From now on no reply that is kept is used, and nothing waits or is sent again: the caller asks again soon.
    /// See [`Self::asked_to_wait`].
    pub(crate) fn ask_the_server(&mut self) {
        self.fresh = true;
    }

    pub(crate) fn asked_to_wait(&self) -> Option<u32> {
        Some(self.slow.load(Ordering::Relaxed)).filter(|wait| *wait > 0).map(|wait| u32::try_from(wait).unwrap_or(u32::MAX))
    }

    pub fn with_key(mut self, key: &str) -> Self {
        self.key = key.to_string();
        self
    }

    pub fn with_account(mut self, account: &str) -> Self {
        self.account = account.to_string();
        self
    }

    pub fn org(&self) -> &str {
        &self.org
    }

    pub fn account(&self) -> &str {
        &self.account
    }

    pub(crate) fn cache(&self) -> Option<&'a Cache> {
        self.transport.cache()
    }

    pub(crate) fn recall<T: Send + Sync + 'static>(&self, topic: &str, about: &str) -> Option<Arc<T>> {
        self.transport.memo()?.get(topic, &self.about(about), self.token)
    }

    pub(crate) fn remember<T: Send + Sync + 'static>(&self, topic: &'static str, about: &str, keep: Duration, value: T) {
        if let Some(memo) = self.transport.memo() {
            memo.put(topic, &self.about(about), self.token, keep, Arc::new(value));
        }
    }

    pub(crate) fn remembered<T: Clone + Send + Sync + 'static>(
        &self,
        topic: &'static str,
        about: &str,
        keep: Duration,
        read: impl FnOnce() -> Result<T, AdoError>,
    ) -> Result<T, AdoError> {
        if let Some(value) = self.recall::<T>(topic, about) {
            return Ok(T::clone(&value));
        }
        let value = read()?;
        self.remember(topic, about, keep, value.clone());
        Ok(value)
    }

    fn about(&self, about: &str) -> String {
        format!("{}/{about}", self.org).to_lowercase()
    }

    fn forget(&self) {
        if let Some(memo) = self.transport.memo() {
            memo.forget(self.token);
        }
    }

    pub fn get_json(&self, url: &str, operation: &'static str, scope: &'static str) -> Result<Value, AdoError> {
        let call = Call { operation, scope };
        let response = self.run(Method::Get, url, None, "application/json", JSON_LIMIT, &call)?;
        self.decode(response, &call)
    }

    pub fn post_read(&self, url: &str, body: &Value, operation: &'static str, scope: &'static str) -> Result<Value, AdoError> {
        let call = Call { operation, scope };
        let response = self.run(Method::Post, url, Some(body.to_string()), "application/json", JSON_LIMIT, &call)?;
        self.decode(response, &call)
    }

    pub fn get_bytes(&self, url: &str, operation: &'static str, scope: &'static str, max_bytes: u64) -> Result<Option<Vec<u8>>, AdoError> {
        let call = Call { operation, scope };
        let response = self.run(Method::Get, url, None, "application/octet-stream", max_bytes, &call)?;
        Ok((!response.too_large).then_some(response.body))
    }

    pub fn error(&self, kind: ErrorKind, operation: &'static str, hint: String) -> AdoError {
        AdoError {
            kind,
            status: None,
            account: self.account.as_str().into(),
            org: self.org.as_str().into(),
            key: self.key.as_str().into(),
            operation,
            target: "".into(),
            hint,
            retry_after: None,
            unsure: false,
        }
    }

    pub fn write(
        &self,
        method: Method,
        url: &str,
        payload: Payload,
        operation: &'static str,
        scope: &'static str,
    ) -> Result<Value, AdoError> {
        let call = Call { operation, scope };
        let Some(url) = self.check_write(method, url) else {
            let hint = "refused: not an allowed Azure DevOps write. Nothing was written".to_string();
            return Err(self.error(ErrorKind::Blocked, operation, hint));
        };
        let (kind, body) = match payload {
            Payload::Nothing => (None, None),
            Payload::Json(value) => (Some("application/json"), Some(value.to_string().into_bytes())),
            Payload::Patch(value) => (Some("application/json-patch+json"), Some(value.to_string().into_bytes())),
            Payload::Bytes(bytes) => (Some("application/octet-stream"), Some(bytes)),
        };
        let request =
            HttpRequest { method, url: url.to_string(), headers: self.headers("application/json", kind), body, max_bytes: JSON_LIMIT };
        let unsure = |kind: ErrorKind, status: Option<u16>, why: String| {
            let hint = format!("{why}. Azure DevOps may have saved this change. Read it again before you send it again");
            AdoError { status, unsure: true, ..self.error(kind, operation, hint) }
        };
        let response =
            self.transport.send(&request).map_err(|reason| unsure(ErrorKind::Network, None, format!("the connection broke ({reason})")))?;
        let status = response.status;
        if (300..400).contains(&status) || status == 203 || response.content_type.starts_with("text/html") && status < 400 {
            return Err(self.not_signed_in(status, &call));
        }
        if status >= 500 {
            let error = unsure(ErrorKind::Http, Some(status), format!("HTTP {status}"));
            return Err(AdoError { retry_after: response.wait(), ..error });
        }
        if !(200..300).contains(&status) {
            return Err(self.refusal(&response, &call));
        }
        let value = if response.body.trim_ascii().is_empty() { Ok(Value::Null) } else { self.decode(response.clone(), &call) };
        let value = value.map_err(|error| unsure(error.kind, Some(status), "the reply could not be read".into()))?;
        if let Some(wait) = response.retry_after {
            self.transport.pause(Duration::from_secs(wait.min(LONGEST_PAUSE)));
        }
        Ok(value)
    }

    /// Sends a request to any Azure DevOps REST endpoint under this organization.
    /// Safe reads retry and back off; writes are sent once and report `unsure` on ambiguity.
    #[allow(clippy::too_many_arguments)]
    pub fn raw(
        &self,
        method: Method,
        url: &str,
        payload: Payload,
        content_type: Option<&str>,
        operation: &'static str,
        scope: &'static str,
        max_bytes: u64,
    ) -> Result<RawReply, AdoError> {
        let call = Call { operation, scope };
        let Some(url) = self.check_api_url(url) else {
            return Err(self.error(ErrorKind::Blocked, operation, "refused: not an allowed Azure DevOps address".into()));
        };
        let kind = content_type.or(match &payload {
            Payload::Nothing => None,
            Payload::Json(_) => Some("application/json"),
            Payload::Patch(_) => Some("application/json-patch+json"),
            Payload::Bytes(_) => Some("application/octet-stream"),
        });
        let body: Option<Vec<u8>> = match payload {
            Payload::Nothing => None,
            Payload::Json(value) | Payload::Patch(value) => Some(value.to_string().into_bytes()),
            Payload::Bytes(bytes) => Some(bytes),
        };
        let request = HttpRequest { method, url: url.to_string(), headers: self.headers("application/json", kind), body, max_bytes };
        let safe_read = method == Method::Get || (method == Method::Post && url.path().contains("/_apis/search/"));
        let unsure = |kind: ErrorKind, status: Option<u16>, why: String| {
            let hint = format!("{why}. Azure DevOps may have saved this change. Read it again before you send it again");
            AdoError { status, unsure: true, ..self.error(kind, operation, hint) }
        };
        let mut attempt = 1;
        loop {
            let response = match self.transport.send(&request) {
                Ok(response) => response,
                Err(_) if safe_read && attempt < ATTEMPTS => {
                    self.transport.pause(Duration::from_secs(1 << attempt));
                    attempt += 1;
                    continue;
                }
                Err(reason) => {
                    let message = format!("network error: {reason}");
                    return Err(if safe_read {
                        self.error(ErrorKind::Network, operation, message)
                    } else {
                        unsure(ErrorKind::Network, None, message)
                    });
                }
            };
            let status = response.status;
            if status == 429 || status == 503 {
                let wait = response.retry_after.unwrap_or(1 << attempt);
                if safe_read && attempt < ATTEMPTS && wait <= LONGEST_PAUSE {
                    self.transport.pause(Duration::from_secs(wait));
                    attempt += 1;
                    continue;
                }
            }
            if (300..400).contains(&status) || status == 203 || response.content_type.starts_with("text/html") && status < 400 {
                return Err(self.not_signed_in(status, &call));
            }
            if status >= 500 && !safe_read {
                return Err(unsure(ErrorKind::Http, Some(status), format!("HTTP {status}")));
            }
            if !(200..300).contains(&status) {
                return Err(if safe_read { self.status_error(&response, &call) } else { self.refusal(&response, &call) });
            }
            if response.too_large {
                return Err(self.error(ErrorKind::Unexpected, operation, "reply is too large".into()));
            }
            if let Some(wait) = response.retry_after {
                self.transport.pause(Duration::from_secs(wait.min(LONGEST_PAUSE)));
            }
            return Ok(RawReply { status, content_type: response.content_type, body: response.body });
        }
    }

    fn check_api_url(&self, url: &str) -> Option<Url> {
        let parsed = Url::parse(url).ok()?;
        let host = parsed.host_str()?;
        if parsed.scheme() != "https"
            || !HOSTS.contains(&host)
            || !parsed.username().is_empty()
            || parsed.password().is_some()
            || parsed.port().is_some()
        {
            return None;
        }
        if host == "dev.azure.com" || host == "almsearch.dev.azure.com" {
            let first = parsed.path_segments()?.next()?;
            if !first.eq_ignore_ascii_case(&self.org) {
                return None;
            }
        }
        Some(parsed)
    }

    fn refusal(&self, response: &HttpResponse, call: &Call) -> AdoError {
        let mut error = self.status_error(response, call);
        match response.status {
            400 => (error.kind, error.hint) = (ErrorKind::Rejected, "HTTP 400: Azure DevOps did not accept the values".into()),
            409 => (error.kind, error.hint) = (ErrorKind::Conflict, "HTTP 409: it conflicts with something that exists or changed".into()),
            412 => (error.kind, error.hint) = (ErrorKind::Conflict, "HTTP 412: it changed on the server after you read it".into()),
            413 => (error.kind, error.hint) = (ErrorKind::Rejected, "HTTP 413: the file is too large for this organization".into()),
            _ => {}
        }
        let reason = serde_json::from_slice::<Value>(&response.body).ok().and_then(|v| v.get("message")?.as_str().map(str::to_string));
        if let Some(reason) = reason.filter(|r| response.status != 401 && !r.contains(self.token.expose())) {
            let clean: String = reason.chars().map(|c| if c.is_control() { ' ' } else { c }).take(300).collect();
            error.hint.push_str(&format!(". Azure DevOps says: {}", clean.trim().trim_end_matches('.')));
        }
        error.hint.push_str(". Nothing was written");
        error
    }

    fn check_write(&self, method: Method, url: &str) -> Option<Url> {
        let url = self.check_url(Method::Get, url)?;
        if url.host_str() != Some("dev.azure.com") || url.query_pairs().any(|(name, _)| !WRITE_QUERY.contains(&&*name)) {
            return None;
        }
        let path: Vec<String> = url.path_segments()?.map(str::to_lowercase).collect();
        let at = path.iter().position(|p| p == "_apis").filter(|at| (1..=2).contains(at))?;
        let route: Vec<&str> = path[at + 1..].iter().map(String::as_str).collect();
        let number = |id: &str| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit());
        let known = match (method, route.as_slice()) {
            (Method::Patch | Method::Delete, ["wit", "workitems", id]) => number(id),
            (Method::Post, ["wit", "workitems", kind]) => kind.starts_with('$') && kind.len() > 1,
            (Method::Post, ["wit", "workitems", id, "comments"]) => number(id),
            (Method::Patch | Method::Delete, ["wit", "workitems", id, "comments", comment]) => number(id) && number(comment),
            (Method::Post, ["wit", "attachments"]) => true,
            (Method::Patch, ["wit", "recyclebin", id]) => number(id),
            (Method::Post, ["git", "repositories", _, "pullrequests"]) => true,
            (Method::Patch, ["git", "repositories", _, "pullrequests", id]) => number(id),
            (Method::Put | Method::Delete, ["git", "repositories", _, "pullrequests", id, "reviewers", who]) => {
                number(id) && !who.is_empty()
            }
            (Method::Post, ["git", "repositories", _, "pullrequests", id, "threads"]) => number(id),
            (Method::Patch, ["git", "repositories", _, "pullrequests", id, "threads", thread]) => number(id) && number(thread),
            (Method::Post, ["git", "repositories", _, "pullrequests", id, "threads", thread, "comments"]) => number(id) && number(thread),
            (Method::Post, ["git", "repositories", _, "pullrequests", id, "attachments", name]) => number(id) && !name.is_empty(),
            _ => false,
        };
        known.then_some(url)
    }

    fn headers(&self, accept: &str, kind: Option<&str>) -> Vec<(String, String)> {
        let credential = base64::engine::general_purpose::STANDARD.encode(format!(":{}", self.token.expose()));
        let mut headers = vec![
            ("Authorization".to_string(), format!("Basic {credential}")),
            ("X-TFS-FedAuthRedirect".to_string(), "Suppress".to_string()),
            ("Accept".to_string(), accept.to_string()),
        ];
        headers.extend(kind.map(|kind| ("Content-Type".to_string(), kind.to_string())));
        headers.extend(self.fresh.then(|| ("Cache-Control".to_string(), "no-cache".to_string())));
        headers
    }

    fn decode(&self, response: HttpResponse, call: &Call) -> Result<Value, AdoError> {
        if response.body.trim_ascii_start().starts_with(b"<") {
            return Err(self.not_signed_in(response.status, call));
        }
        if response.too_large {
            return Err(self.error(ErrorKind::Unexpected, call.operation, "reply is too large".into()));
        }
        serde_json::from_slice(&response.body).map_err(|_| self.error(ErrorKind::Unexpected, call.operation, "reply is not JSON".into()))
    }

    fn not_signed_in(&self, status: u16, call: &Call) -> AdoError {
        self.forget();
        let hint = format!("not signed in (HTTP {status}: redirect, 203 or HTML reply); replace the PAT");
        AdoError { status: Some(status), ..self.error(ErrorKind::NotSignedIn, call.operation, hint) }
    }

    fn check_url(&self, method: Method, url: &str) -> Option<Url> {
        let parsed = Url::parse(url).ok()?;
        let host = parsed.host_str()?;
        if parsed.scheme() != "https"
            || !HOSTS.contains(&host)
            || !parsed.username().is_empty()
            || parsed.password().is_some()
            || parsed.port().is_some()
        {
            return None;
        }
        if host != "app.vssps.visualstudio.com" {
            let first = parsed.path_segments()?.next()?;
            if !first.eq_ignore_ascii_case(&self.org) {
                return None;
            }
        }
        if method == Method::Post && !READ_ONLY_POSTS.iter().any(|end| parsed.path().ends_with(end)) {
            return None;
        }
        Some(parsed)
    }

    fn run(
        &self,
        method: Method,
        url: &str,
        body: Option<String>,
        accept: &str,
        max_bytes: u64,
        call: &Call,
    ) -> Result<HttpResponse, AdoError> {
        let Some(url) = self.check_url(method, url) else {
            let hint = "refused: not an allowed read-only Azure DevOps address".to_string();
            return Err(self.error(ErrorKind::Blocked, call.operation, hint));
        };
        let headers = self.headers(accept, body.as_ref().map(|_| "application/json"));
        let request = HttpRequest { method, url: url.to_string(), headers, body: body.map(String::into_bytes), max_bytes };
        let mut attempt = 1;
        loop {
            let response = match self.transport.send(&request) {
                Ok(response) => response,
                Err(_) if !self.fresh && attempt < ATTEMPTS => {
                    self.transport.pause(Duration::from_secs(1 << attempt));
                    attempt += 1;
                    continue;
                }
                Err(reason) => {
                    let hint = format!("network error: {reason}");
                    return Err(self.error(ErrorKind::Network, call.operation, hint));
                }
            };
            let status = response.status;
            if status == 429 || status == 503 {
                let wait = response.retry_after.unwrap_or(1 << attempt);
                if !self.fresh && attempt < ATTEMPTS && wait <= LONGEST_PAUSE {
                    self.transport.pause(Duration::from_secs(wait));
                    attempt += 1;
                    continue;
                }
            }
            if (300..400).contains(&status) || status == 203 || response.content_type.starts_with("text/html") && status < 400 {
                return Err(self.not_signed_in(status, call));
            }
            if !(200..300).contains(&status) {
                return Err(self.status_error(&response, call));
            }
            if let Some(wait) = response.retry_after {
                if self.fresh {
                    self.slow.fetch_max(wait, Ordering::Relaxed);
                    return Ok(response);
                }
                self.transport.pause(Duration::from_secs(wait.min(LONGEST_PAUSE)));
            }
            return Ok(response);
        }
    }

    fn status_error(&self, response: &HttpResponse, call: &Call) -> AdoError {
        let status = response.status;
        let scope = call.scope;
        if status == 401 {
            self.forget();
        }
        let (kind, mut hint) = match status {
            401 if scope.is_empty() => {
                (ErrorKind::Unauthorized, "HTTP 401: the PAT is wrong or expired, or lacks the scope this command needs".to_string())
            }
            401 => (ErrorKind::Unauthorized, format!("HTTP 401: the PAT is wrong or expired, or lacks scope {scope}")),
            403 if scope.is_empty() => {
                (ErrorKind::Forbidden, "HTTP 403: no permission; check access rights and your PAT scope".to_string())
            }
            403 => (ErrorKind::Forbidden, format!("HTTP 403: no permission; check access rights and scope {scope}")),
            404 => (ErrorKind::NotFound, "HTTP 404: missing, or hidden from this account".to_string()),
            429 => (
                ErrorKind::Throttled,
                match response.retry_after {
                    Some(wait) => format!("HTTP 429: throttled, retry after {wait} s"),
                    None => "HTTP 429: throttled, retry later".to_string(),
                },
            ),
            _ => (ErrorKind::Http, format!("HTTP {status}")),
        };
        let reply = serde_json::from_slice::<Value>(&response.body).ok();
        if status == 400
            && call.operation == "run query"
            && let Some(message) = reply.as_ref().and_then(|v| v.get("message")?.as_str())
        {
            hint.push_str(&format!(": {}", message.chars().take(300).collect::<String>()));
        }
        let type_key = reply
            .and_then(|v| v.get("typeKey")?.as_str().map(str::to_string))
            .filter(|key| key.len() <= 80 && key.chars().all(|c| c.is_ascii_alphanumeric()));
        if let Some(type_key) = type_key {
            hint.push_str(&format!(" [{type_key}]"));
        }
        AdoError { status: Some(status), retry_after: response.wait(), ..self.error(kind, call.operation, hint) }
    }
}

pub fn segment(value: &str) -> String {
    value
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => char::from(b).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}
