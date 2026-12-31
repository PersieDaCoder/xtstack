use std::fmt;
use std::path::Path;

use serde_json::Value;
use zeroize::Zeroizing;

use crate::accounts::account_book::Place;

pub const STORE: &str = if cfg!(target_os = "macos") {
    "credential file"
} else if cfg!(windows) {
    "Windows Credential Manager"
} else {
    "system keyring"
};

#[derive(Clone, PartialEq, Eq)]
pub struct Secret(Zeroizing<String>);

impl Secret {
    pub fn new(value: String) -> Self {
        Self(Zeroizing::new(value))
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(***)")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Connection {
    pub key: String,
    pub org: String,
    pub project: String,
    pub token: Secret,
    pub account: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Import {
    pub connections: Vec<Connection>,
    pub problems: Vec<String>,
    pub routes: Vec<Place>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Acting {
    pub account: String,
    pub confirmed: bool,
}

pub(crate) fn acting(routes: &[Place], org: &str, project: &str, code: bool) -> Option<Acting> {
    let place = routes.iter().find(|p| p.is(org, project))?;
    let account = if code { &place.code } else { &place.work };
    account.clone().map(|account| Acting { account, confirmed: place.confirmed })
}

impl Import {
    pub fn writer(&self, org: &str, project: &str, code: bool) -> Option<Acting> {
        acting(&self.routes, org, project, code)
    }
}

pub fn import(path: &Path) -> Result<Import, String> {
    let text =
        std::fs::read_to_string(path).map_err(|error| format!("cannot read credentials file {}: {}", path.display(), error.kind()))?;
    parse(&text)
}

pub fn parse(text: &str) -> Result<Import, String> {
    let root: Value = serde_json::from_str(text)
        .map_err(|error| format!("credentials file is not valid JSON (line {}, column {})", error.line(), error.column()))?;
    let entries: Vec<(String, &Value)> = match root.get("tenants") {
        Some(Value::Object(map)) => map.iter().map(|(key, entry)| (key.clone(), entry)).collect(),
        Some(Value::Array(list)) => list
            .iter()
            .enumerate()
            .map(|(index, entry)| {
                let name = entry.get("name").or_else(|| entry.get("key")).and_then(Value::as_str);
                (name.map_or_else(|| format!("tenant-{}", index + 1), str::to_string), entry)
            })
            .collect(),
        _ => return Err("credentials file has no `tenants` map".into()),
    };
    let mut import = Import::default();
    for (key, entry) in entries {
        match connection(&key, entry) {
            Ok(found) => {
                let known = import
                    .connections
                    .iter()
                    .any(|c| c.org.eq_ignore_ascii_case(&found.org) && c.project == found.project && c.token == found.token);
                if !known {
                    import.connections.push(found);
                }
            }
            Err(reason) => import.problems.push(format!("PAT `{key}` skipped: {reason}")),
        }
    }
    Ok(import)
}

fn connection(key: &str, entry: &Value) -> Result<Connection, &'static str> {
    let field = |name: &str| entry.get(name).and_then(Value::as_str).unwrap_or_default().trim();
    match field("auth") {
        "" | "pat" => {}
        "bearer" => return Err("auth `bearer` is not supported, only PAT"),
        _ => return Err("unsupported auth type, only PAT"),
    }
    let token = field("token").replace('\r', "");
    if token.is_empty() {
        return Err("empty token");
    }
    let org = normalise_org(field("org")).ok_or("org is missing or not an Azure DevOps organization name")?;
    let project = field("project");
    if !project_name(project) {
        return Err("project is missing or not a project name");
    }
    Ok(Connection { key: key.to_string(), org, project: project.to_string(), token: Secret::new(token), account: None })
}

pub(crate) fn project_name(name: &str) -> bool {
    !name.is_empty() && !name.contains(['/', '\\', '?', '#']) && name != "." && name != ".."
}

fn normalise_org(raw: &str) -> Option<String> {
    let raw = raw.strip_prefix("https://dev.azure.com/").unwrap_or(raw).trim_end_matches('/');
    let valid = !raw.is_empty() && raw.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    valid.then(|| raw.to_string())
}
