//! Sends requests to one host with one token. The connectors of GitHub, GitLab and Jira use it.
//!
//! A path is always put behind the root of the connector, so a token never goes to another host.
//! A read is sent again after a short failure. A write is sent once, and says when its result is not known.

use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use serde_json::Value;

use crate::accounts::credentials::{Connection, Secret};
use crate::ado_http::client::{AdoError, ErrorKind, HttpRequest, HttpResponse, Method, Transport};
use crate::connectors::provider::{Provider, org_name};

/// Marks a request as one of these connectors, see `HttpRequest::is_foreign`.
pub(crate) const AGENT: &str = "XTStack";
const ATTEMPTS: u32 = 3;
const LONGEST_PAUSE: u64 = 30;
const JSON_LIMIT: u64 = 32 * 1024 * 1024;
pub(crate) const PER_PAGE: usize = 100;
const PAGES: usize = 5;

/// How the token goes with a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Sign {
    Bearer,
    /// The user name and the token.
    Basic(String),
}

#[derive(Clone)]
pub(crate) struct RestClient<'a> {
    transport: &'a dyn Transport,
    token: &'a Secret,
    sign: Sign,
    /// `https://api.github.com`, without a slash at the end.
    root: String,
    org: String,
    account: String,
    headers: Vec<(&'static str, &'static str)>,
    /// Nothing waits or is sent again: the caller asks again soon.
    once: bool,
}

impl<'a> RestClient<'a> {
    pub(crate) fn new(transport: &'a dyn Transport, connection: &'a Connection, root: String, sign: Sign) -> Self {
        Self {
            transport,
            token: &connection.token,
            sign,
            root,
            org: connection.org.clone(),
            account: connection.account.clone().unwrap_or_default(),
            headers: vec![("Accept", "application/json"), ("User-Agent", AGENT)],
            once: false,
        }
    }

    pub(crate) fn with_header(mut self, name: &'static str, value: &'static str) -> Self {
        self.headers.retain(|h| !h.0.eq_ignore_ascii_case(name));
        self.headers.push((name, value));
        self
    }

    pub(crate) fn once(mut self) -> Self {
        self.once = true;
        self
    }

    fn service(&self) -> &'static str {
        Provider::of(&self.org).name()
    }

    pub(crate) fn error(&self, kind: ErrorKind, operation: &'static str, hint: impl Into<String>) -> AdoError {
        AdoError {
            kind,
            status: None,
            account: self.account.as_str().into(),
            org: org_name(&self.org).into(),
            key: "".into(),
            operation,
            target: "".into(),
            hint: hint.into(),
            retry_after: None,
            unsure: false,
        }
    }

    /// Something read a short time ago with this token, or else a new read.
    pub(crate) fn remembered<T: Clone + Send + Sync + 'static>(
        &self,
        topic: &'static str,
        about: &str,
        keep: Duration,
        read: impl FnOnce() -> Result<T, AdoError>,
    ) -> Result<T, AdoError> {
        if let Some(value) = self.recall::<T>(topic, about) {
            return Ok(value);
        }
        let value = read()?;
        self.remember(topic, about, keep, value.clone());
        Ok(value)
    }

    pub(crate) fn recall<T: Clone + Send + Sync + 'static>(&self, topic: &'static str, about: &str) -> Option<T> {
        self.transport.memo()?.get::<T>(topic, &self.about(about), self.token).map(|value| T::clone(&value))
    }

    pub(crate) fn remember<T: Send + Sync + 'static>(&self, topic: &'static str, about: &str, keep: Duration, value: T) {
        if let Some(memo) = self.transport.memo() {
            memo.put(topic, &self.about(about), self.token, keep, Arc::new(value));
        }
    }

    fn about(&self, about: &str) -> String {
        format!("{}|{about}", self.org).to_lowercase()
    }

    pub(crate) fn get(&self, path: &str, operation: &'static str) -> Result<Value, AdoError> {
        self.json(self.read(Method::Get, path, None, JSON_LIMIT, operation)?, operation)
    }

    /// All pages of a list that answers with an array. Stops after a few pages.
    pub(crate) fn list(&self, path: &str, operation: &'static str) -> Result<Vec<Value>, AdoError> {
        let mut out = Vec::new();
        let joint = if path.contains('?') { '&' } else { '?' };
        for page in 1..=PAGES {
            let reply = self.get(&format!("{path}{joint}per_page={PER_PAGE}&page={page}"), operation)?;
            let Value::Array(rows) = reply else {
                return Err(self.error(ErrorKind::Unexpected, operation, "the reply is not a list"));
            };
            let last = rows.len() < PER_PAGE;
            out.extend(rows);
            if last {
                break;
            }
        }
        Ok(out)
    }

    /// A question that needs a body, such as GraphQL. It changes nothing on the server.
    pub(crate) fn ask(&self, path: &str, body: &Value, operation: &'static str) -> Result<Value, AdoError> {
        self.json(self.read(Method::Post, path, Some(body), JSON_LIMIT, operation)?, operation)
    }

    /// The content of a file. `None`: it is larger than the limit.
    pub(crate) fn bytes(&self, path: &str, max_bytes: u64, operation: &'static str) -> Result<Option<Vec<u8>>, AdoError> {
        let reply = self.read(Method::Get, path, None, max_bytes, operation)?;
        Ok((!reply.too_large).then_some(reply.body))
    }

    /// Changes something. It is sent once.
    pub(crate) fn write(&self, method: Method, path: &str, body: Option<&Value>, operation: &'static str) -> Result<Value, AdoError> {
        self.sent(self.request(method, path, body, JSON_LIMIT, operation)?, operation)
    }

    /// Sends a file as a form with one field. It is sent once.
    pub(crate) fn upload(&self, path: &str, name: &str, bytes: &[u8], operation: &'static str) -> Result<Value, AdoError> {
        const EDGE: &str = "xtstack-3f9b1c7ad05e4826";
        let name: String = name.chars().map(|c| if c.is_control() || c == '"' || c == '\\' { '_' } else { c }).collect();
        let head = format!(
            "--{EDGE}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
        );
        let mut request = self.request(Method::Post, path, None, JSON_LIMIT, operation)?;
        request.headers.push(("Content-Type".to_owned(), format!("multipart/form-data; boundary={EDGE}")));
        request.body = Some([head.as_bytes(), bytes, format!("\r\n--{EDGE}--\r\n").as_bytes()].concat());
        self.sent(request, operation)
    }

    fn sent(&self, request: HttpRequest, operation: &'static str) -> Result<Value, AdoError> {
        let unsure = |kind, status, why: String| {
            let hint = format!("{why}. {} may have saved this change. Read it again before you send it again", self.service());
            AdoError { status, unsure: true, ..self.error(kind, operation, hint) }
        };
        let reply =
            self.transport.send(&request).map_err(|reason| unsure(ErrorKind::Network, None, format!("the connection broke ({reason})")))?;
        if reply.status >= 500 {
            return Err(unsure(ErrorKind::Http, Some(reply.status), format!("HTTP {}", reply.status)));
        }
        if !(200..300).contains(&reply.status) {
            let mut error = self.refused(&reply, operation);
            error.hint.push_str(". Nothing was written");
            return Err(error);
        }
        if reply.body.trim_ascii().is_empty() {
            return Ok(Value::Null);
        }
        let status = reply.status;
        self.json(reply, operation).map_err(|error| unsure(error.kind, Some(status), "the reply could not be read".into()))
    }

    fn request(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
        max_bytes: u64,
        operation: &'static str,
    ) -> Result<HttpRequest, AdoError> {
        // `https://host` and `@other.host/` would make another host, so a path starts with a slash.
        if !path.starts_with('/') || path.starts_with("//") {
            return Err(self.error(ErrorKind::Blocked, operation, "refused: this is not an address of the service"));
        }
        let token = self.token.expose();
        let signed = match &self.sign {
            Sign::Bearer => format!("Bearer {token}"),
            Sign::Basic(user) => format!("Basic {}", base64::engine::general_purpose::STANDARD.encode(format!("{user}:{token}"))),
        };
        let mut headers = vec![("Authorization".to_owned(), signed)];
        headers.extend(self.headers.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())));
        headers.extend(body.map(|_| ("Content-Type".to_owned(), "application/json".to_owned())));
        Ok(HttpRequest { method, url: format!("{}{path}", self.root), headers, body: body.map(|b| b.to_string().into_bytes()), max_bytes })
    }

    fn read(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
        max_bytes: u64,
        operation: &'static str,
    ) -> Result<HttpResponse, AdoError> {
        let request = self.request(method, path, body, max_bytes, operation)?;
        let mut attempt = 1;
        loop {
            let again = !self.once && attempt < ATTEMPTS;
            let reply = match self.transport.send(&request) {
                Ok(reply) => reply,
                Err(_) if again => {
                    self.transport.pause(Duration::from_secs(1 << attempt));
                    attempt += 1;
                    continue;
                }
                Err(reason) => return Err(self.error(ErrorKind::Network, operation, format!("network error: {reason}"))),
            };
            let busy = matches!(reply.status, 429 | 502 | 503 | 504);
            let wait = reply.retry_after.unwrap_or(1 << attempt);
            if busy && again && wait <= LONGEST_PAUSE {
                self.transport.pause(Duration::from_secs(wait));
                attempt += 1;
                continue;
            }
            if (200..300).contains(&reply.status) {
                return Ok(reply);
            }
            return Err(self.refused(&reply, operation));
        }
    }

    fn json(&self, reply: HttpResponse, operation: &'static str) -> Result<Value, AdoError> {
        if reply.too_large {
            return Err(self.error(ErrorKind::Unexpected, operation, "the reply is too large"));
        }
        serde_json::from_slice(&reply.body).map_err(|_| self.error(ErrorKind::Unexpected, operation, "the reply is not JSON"))
    }

    fn refused(&self, reply: &HttpResponse, operation: &'static str) -> AdoError {
        let said = serde_json::from_slice::<Value>(&reply.body).ok().and_then(|v| reason(&v)).unwrap_or_default();
        let limited =
            reply.status == 429 || reply.status == 403 && (reply.retry_after.is_some() || said.to_lowercase().contains("rate limit"));
        let (kind, hint) = match reply.status {
            _ if limited => (ErrorKind::Throttled, "too many requests; the app asks again later".to_owned()),
            // A redirect can point to another host, so it is not followed.
            300..=399 => (ErrorKind::NotFound, format!("HTTP {}: it moved. Check the address in Accounts", reply.status)),
            401 => (ErrorKind::Unauthorized, "HTTP 401: the token is wrong or expired. Replace it in Accounts".to_owned()),
            403 => (ErrorKind::Forbidden, "HTTP 403: the token or the account has no permission for this".to_owned()),
            404 => (ErrorKind::NotFound, "HTTP 404: it does not exist, or the token may not see it".to_owned()),
            409 | 412 => {
                (ErrorKind::Conflict, format!("HTTP {}: it changed on the server, or conflicts with something there", reply.status))
            }
            400 | 405 | 406 | 422 => (ErrorKind::Rejected, format!("HTTP {}: {} did not accept this", reply.status, self.service())),
            status => (ErrorKind::Http, format!("HTTP {status}")),
        };
        let token = self.token.expose();
        let clean: String = said.chars().map(|c| if c.is_control() { ' ' } else { c }).take(300).collect();
        let shown = reply.status != 401 && !clean.trim().is_empty() && (token.is_empty() || !said.contains(token));
        let hint = if shown { format!("{hint}. {} says: {}", self.service(), clean.trim().trim_end_matches('.')) } else { hint };
        let retry_after = reply.retry_after.map(|wait| u32::try_from(wait).unwrap_or(u32::MAX));
        AdoError { status: Some(reply.status), retry_after, ..self.error(kind, operation, hint) }
    }
}

/// The words of the service: `message` and `errors` of GitHub, `message` or `error` of GitLab,
/// `errorMessages` and `errors` of Jira.
fn reason(value: &Value) -> Option<String> {
    fn add(value: &Value, out: &mut Vec<String>) {
        match value {
            Value::String(text) => out.push(text.clone()),
            Value::Array(all) => all.iter().for_each(|v| add(v, out)),
            Value::Object(map) => match map.get("message") {
                Some(message) => add(message, out),
                None => map.iter().filter(|(_, v)| !v.is_number()).for_each(|(name, v)| {
                    let mut part = Vec::new();
                    add(v, &mut part);
                    if !part.is_empty() {
                        out.push(format!("{name}: {}", part.join(", ")));
                    }
                }),
            },
            _ => {}
        }
    }
    let mut out = Vec::new();
    for name in ["message", "error", "errorMessages", "errors"] {
        if let Some(part) = value.get(name) {
            add(part, &mut out);
        }
    }
    out.retain(|line| !line.trim().is_empty());
    (!out.is_empty()).then(|| out.join(". "))
}
