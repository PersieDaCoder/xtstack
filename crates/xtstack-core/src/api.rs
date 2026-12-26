use url::Url;

use crate::client::{Client, Method, Payload, RawReply, Transport};
use crate::credentials::Import;

#[derive(Clone, Debug)]
pub struct ApiRequest {
    pub method: Method,
    pub org: String,
    pub project: Option<String>,
    pub account: Option<String>,
    pub path: String,
    pub payload: Payload,
    pub content_type: Option<String>,
    pub api_version: Option<String>,
    pub max_bytes: u64,
}

#[derive(Clone, Debug)]
pub struct ApiReply {
    pub status: u16,
    pub content_type: String,
    pub body: Vec<u8>,
}

impl From<RawReply> for ApiReply {
    fn from(reply: RawReply) -> Self {
        Self { status: reply.status, content_type: reply.content_type, body: reply.body }
    }
}

/// Sends an arbitrary Azure DevOps REST request through the configured account.
/// Used by the generic `xtstack api` bridge and thin admin commands.
pub fn api_with(transport: &dyn Transport, found: &Import, request: &ApiRequest) -> Result<ApiReply, String> {
    let org = request.org.trim();
    if org.is_empty() {
        return Err("an organization is required (--org)".into());
    }
    let mut candidates: Vec<_> = found
        .connections
        .iter()
        .filter(|c| c.org.eq_ignore_ascii_case(org))
        .filter(|c| request.account.as_ref().is_none_or(|a| c.account.as_deref().is_some_and(|who| who.eq_ignore_ascii_case(a))))
        .collect();
    if candidates.is_empty() {
        return Err(match &request.account {
            Some(account) => format!("no PAT for {account} on {org}"),
            None => format!("no PAT for organization {org}"),
        });
    }
    candidates.sort_by_key(|c| {
        let project = request.project.as_ref().is_none_or(|p| c.project.eq_ignore_ascii_case(p));
        let writer = request.project.as_ref().is_none_or(|p| found.writer(&c.org, p, false).is_none_or(|w| c.account.as_deref().is_some_and(|a| a.eq_ignore_ascii_case(&w.account))));
        (!project, !writer)
    });
    let connection = candidates[0];
    let account = connection.account.clone().unwrap_or_else(|| connection.key.clone());
    let client = Client::new(transport, &connection.token, &connection.org, &account).with_key(&connection.key);
    let url = build_url(&connection.org, &request.path, request.api_version.as_deref())?;
    let operation = "api request";
    client.raw(request.method, &url, request.payload.clone(), request.content_type.as_deref(), operation, "Azure DevOps", request.max_bytes).map(ApiReply::from).map_err(|e| e.to_string())
}

pub fn build_url(org: &str, path: &str, api_version: Option<&str>) -> Result<String, String> {
    let path = path.trim();
    if path.is_empty() {
        return Err("a path is required".into());
    }
    let mut url = if path.starts_with("https://") || path.starts_with("http://") {
        Url::parse(path).map_err(|_| "the path is not a valid URL".to_string())?
    } else {
        let trimmed = path.trim_start_matches('/');
        let base = format!("https://dev.azure.com/{org}/");
        Url::parse(&format!("{base}{trimmed}")).map_err(|_| "the path is not a valid URL".to_string())?
    };
    if url.scheme() != "https" {
        return Err("only https Azure DevOps addresses are allowed".into());
    }
    if !url.query_pairs().any(|(name, _)| name.eq_ignore_ascii_case("api-version")) {
        if let Some(version) = api_version.filter(|v| !v.trim().is_empty()) {
            url.query_pairs_mut().append_pair("api-version", version.trim());
        }
    }
    Ok(url.to_string())
}
