use url::Url;

use crate::accounts::credentials::Import;
use crate::ado_http::client::{Client, Method, Payload, RawReply, Transport};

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

/// Picks the PAT scope and the area named in errors for an arbitrary REST path.
fn scope_and_operation(path: &str) -> (&'static str, &'static str) {
    let lower = path.to_ascii_lowercase();
    let has = |part: &str| lower.contains(part);
    if has("/_apis/connectiondata") {
        ("Identity (read)", "call the identity API")
    } else if has("/_apis/git/") || has("/_apis/policy/") {
        ("Code (read)", "call the Git API")
    } else if has("/_apis/build/") || has("/_apis/release/") {
        ("Build (read)", "call the Build API")
    } else if has("/_apis/wiki/") {
        ("Wiki (read)", "call the Wiki API")
    } else if has("/_apis/test/") {
        ("Test Management (read)", "call the Test API")
    } else if has("/_apis/hooks/") {
        ("Service Hooks (read)", "call the Service Hooks API")
    } else if has("/_apis/graph/") || has("vssps.dev.azure.com") || has("/_apis/identities") {
        ("Graph (read)", "call the identity API")
    } else if has("/_apis/search/workitem") {
        ("Work Items (read)", "call the work item search API")
    } else if has("/_apis/search/code") {
        ("Code (read)", "call the code search API")
    } else if has("/_apis/search/") {
        ("Work Items (read)", "call the search API")
    } else if has("/_apis/wit/") || has("/_apis/work/") || has("/_apis/process/") {
        ("Work Items (read)", "call the work item API")
    } else if has("/_apis/projects") || has("/_apis/securitynamespaces") || has("/_apis/accesscontrol") || has("/teams") {
        ("Project and Team (read)", "call the project API")
    } else {
        ("", "call the Azure DevOps API")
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
        let writer = request.project.as_ref().is_none_or(|p| {
            found.writer(&c.org, p, false).is_none_or(|w| c.account.as_deref().is_some_and(|a| a.eq_ignore_ascii_case(&w.account)))
        });
        (!project, !writer)
    });
    let connection = candidates[0];
    let account = connection.account.clone().unwrap_or_else(|| connection.key.clone());
    let client = Client::new(transport, &connection.token, &connection.org, &account).with_key(&connection.key);
    let url = build_url(&connection.org, &request.path, request.api_version.as_deref())?;
    let (scope, operation) = scope_and_operation(&request.path);
    client
        .raw(request.method, &url, request.payload.clone(), request.content_type.as_deref(), operation, scope, request.max_bytes)
        .map(ApiReply::from)
        .map_err(|e| e.to_string())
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
