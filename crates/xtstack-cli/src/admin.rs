use std::path::PathBuf;

use clap::{Args, Subcommand};
use serde_json::{Value, json};
use xtstack_core::api::{ApiRequest, api_with};
use xtstack_core::client::{Method, Payload, segment};

use crate::context::{Context, normalise_org};

#[derive(Args, Debug)]
pub struct ApiCmd {
    /// HTTP method: GET, POST, PATCH, PUT, or DELETE
    pub method: String,
    /// Path relative to https://dev.azure.com/{org}/ or a full Azure DevOps URL
    pub path: String,
    /// JSON request body
    #[arg(long)]
    pub body: Option<String>,
    /// JSON or binary request body file
    #[arg(long)]
    pub body_file: Option<PathBuf>,
    /// Request content type (for example application/json or application/octet-stream)
    #[arg(long)]
    pub content_type: Option<String>,
    /// API version added when the URL has no api-version parameter (empty disables)
    #[arg(long, default_value = "7.1")]
    pub api_version: String,
    /// Print the raw response body instead of parsing JSON
    #[arg(long)]
    pub raw: bool,
}

#[derive(Subcommand, Debug)]
pub enum ProjectCmd {
    /// List projects
    List,
    /// Show a project
    Show { name: Option<String> },
    /// Create a project
    Create {
        #[arg(long)]
        name: String,
        #[arg(long, default_value = "")]
        description: String,
        #[arg(long, default_value = "private")]
        visibility: String,
        /// Process template ID (GUID) from `xtstack api GET /_apis/process/processes`
        #[arg(long)]
        process_id: Option<String>,
        #[arg(long, default_value = "git")]
        source_control: String,
    },
    /// Update a project
    Update {
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        description: Option<String>,
        #[arg(long)]
        body: Option<String>,
        #[arg(long)]
        body_file: Option<PathBuf>,
    },
    /// Delete a project
    Delete {
        #[arg(long)]
        name: Option<String>,
        /// Must match the project name
        #[arg(long)]
        confirm: Option<String>,
    },
}

#[derive(Subcommand, Debug)]
pub enum TeamCmd {
    List,
    Show { team: String },
    Create { name: String, #[arg(long)] description: Option<String> },
    Delete { team: String, #[arg(long)] confirm: Option<String> },
    Members { team: String },
}

#[derive(Subcommand, Debug)]
pub enum UserCmd {
    List,
    Show { id: String },
}

#[derive(Subcommand, Debug)]
pub enum PermissionCmd {
    /// List security namespaces
    Namespaces,
    /// List access control entries for a namespace and security token
    List {
        #[arg(long)]
        namespace_id: String,
        #[arg(long)]
        token: String,
    },
    /// List access control entries across all namespaces for a token
    Token {
        #[arg(long)]
        token: String,
    },
}

#[derive(Subcommand, Debug)]
pub enum RepoCmd {
    List,
    Show { repo: String },
    Branches { repo: String, #[arg(long, default_value = "")] wanted: String },
    Policies { repo: String },
}

#[derive(Subcommand, Debug)]
pub enum PipelineCmd {
    List,
    Show { id: u32 },
    Builds {
        #[arg(long)]
        definition: Option<u32>,
        #[arg(long, default_value_t = 20)]
        top: usize,
    },
    Run {
        id: u32,
        #[arg(long)]
        branch: String,
    },
}

#[derive(Subcommand, Debug)]
pub enum ReleaseCmd {
    Definitions,
    Deployments {
        #[arg(long, default_value_t = 20)]
        top: usize,
    },
}

#[derive(Subcommand, Debug)]
pub enum TestCmd {
    Plans,
    Runs {
        #[arg(long, default_value_t = 20)]
        top: usize,
    },
}

#[derive(Subcommand, Debug)]
pub enum WikiCmd {
    List,
    Page { wiki: String, path: String },
}

#[derive(Subcommand, Debug)]
pub enum HookCmd {
    List,
    Show { id: String },
    Delete { id: String, #[arg(long)] confirm: Option<String> },
    Create {
        #[arg(long)]
        body_file: PathBuf,
    },
}

#[derive(Subcommand, Debug)]
pub enum SearchCmd {
    Work {
        #[arg(long)]
        words: String,
        #[arg(long, default_value_t = 20)]
        top: usize,
    },
    Code {
        #[arg(long)]
        words: String,
        #[arg(long, default_value_t = 20)]
        top: usize,
    },
}

fn json_from_file(path: &PathBuf) -> Result<Value, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{} is not valid JSON: {e}", path.display()))
}

fn emit_value(ctx: &Context, value: &Value) -> Result<(), String> {
    if ctx.format.json {
        ctx.format.value(value);
    } else if !ctx.format.quiet {
        println!("{}", serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string()));
    }
    Ok(())
}

fn project_of(ctx: &Context) -> Result<String, String> {
    let org = ctx.org()?;
    ctx.project(&org)
}

fn expand(ctx: &Context, path: &str) -> Result<String, String> {
    let org = normalise_org(&ctx.org()?)?;
    let mut out = path.replace("{org}", &segment(&org));
    if out.contains("{project}") {
        let project = match ctx.options.project.clone().or_else(|| ctx.project(&org).ok()) {
            Some(project) if !project.is_empty() => project,
            _ => return Err("--project is required".into()),
        };
        out = out.replace("{project}", &segment(&project));
    }
    if out.contains("{team}") {
        let team = ctx.options.team.clone().ok_or("--team is required")?;
        out = out.replace("{team}", &segment(&team));
    }
    Ok(out)
}

fn send(ctx: &Context, method: Method, path: String, body: Option<Value>) -> Result<Value, String> {
    let org = normalise_org(&ctx.org()?)?;
    let found = ctx.found()?;
    let payload = match body {
        Some(value) => Payload::Json(value),
        None => Payload::Nothing,
    };
    let request = ApiRequest {
        method,
        org,
        project: ctx.options.project.clone(),
        account: ctx.options.account.clone(),
        path,
        payload,
        content_type: None,
        api_version: Some("7.1".into()),
        max_bytes: 32 * 1024 * 1024,
    };
    let result = api_with(ctx.transport(), &found, &request);
    let writes = method != Method::Get && !request.path.contains("/_apis/search/");
    if writes {
        match &result {
            Ok(reply) => ctx.audit_api(&format!("{method:?}"), &request.path, &format!("HTTP {}", reply.status)),
            Err(error) => ctx.audit_api(&format!("{method:?}"), &request.path, &format!("failed: {error}")),
        }
    }
    let reply = result?;
    if reply.body.trim_ascii().is_empty() {
        return Ok(Value::Null);
    }
    match serde_json::from_slice::<Value>(&reply.body) {
        Ok(value) => Ok(value),
        Err(_) => Ok(Value::String(String::from_utf8_lossy(&reply.body).into_owned())),
    }
}

pub fn call(ctx: &Context, method: Method, path: &str, body: Option<Value>) -> Result<Value, String> {
    let expanded = expand(ctx, path)?;
    send(ctx, method, expanded, body)
}

fn call_write(ctx: &Context, method: Method, path: &str, body: Option<Value>, what: &str) -> Result<Option<Value>, String> {
    let path = expand(ctx, path)?;
    if !ctx.confirm(&format!("{what} ({method:?} {path})."))? {
        return Ok(None);
    }
    send(ctx, method, path, body).map(Some)
}

pub fn run_api(command: ApiCmd, ctx: &Context) -> Result<(), String> {
    let method = match command.method.trim().to_ascii_uppercase().as_str() {
        "GET" => Method::Get,
        "POST" => Method::Post,
        "PATCH" => Method::Patch,
        "PUT" => Method::Put,
        "DELETE" => Method::Delete,
        other => return Err(format!("unsupported method {other}")),
    };
    let org = normalise_org(&ctx.org()?)?;
    let path = expand(ctx, &command.path)?;
    let bytes = if let Some(text) = command.body.clone() {
        Some(text.into_bytes())
    } else if let Some(file) = command.body_file.clone() {
        Some(std::fs::read(&file).map_err(|e| format!("cannot read {}: {e}", file.display()))?)
    } else {
        None
    };
    let content_type = command.content_type.clone();
    let payload = match bytes {
        None => Payload::Nothing,
        Some(bytes) => {
            let looks_json = content_type.as_deref().is_none_or(|t| t.to_ascii_lowercase().contains("json"));
            if looks_json || content_type.is_some() {
                match serde_json::from_slice::<Value>(&bytes) {
                    Ok(value) => {
                        if method == Method::Patch && content_type.as_deref().is_none_or(|t| t.to_ascii_lowercase().contains("json-patch")) {
                            Payload::Patch(value)
                        } else {
                            Payload::Json(value)
                        }
                    }
                    Err(error) => {
                        if content_type.as_deref().is_some_and(|t| !t.to_ascii_lowercase().contains("json")) {
                            Payload::Bytes(bytes)
                        } else {
                            return Err(format!("body is not valid JSON: {error}"));
                        }
                    }
                }
            } else {
                Payload::Bytes(bytes)
            }
        }
    };
    if method != Method::Get {
        if !ctx.confirm(&format!("Send {method:?} {path}."))? {
            return Ok(());
        }
    }
    let found = ctx.found()?;
    let request = ApiRequest {
        method,
        org,
        project: ctx.options.project.clone(),
        account: ctx.options.account.clone(),
        path,
        payload,
        content_type,
        api_version: (!command.api_version.is_empty()).then_some(command.api_version),
        max_bytes: 64 * 1024 * 1024,
    };
    let result = api_with(ctx.transport(), &found, &request);
    if method != Method::Get {
        match &result {
            Ok(reply) => ctx.audit_api(&format!("{method:?}"), &request.path, &format!("HTTP {}", reply.status)),
            Err(error) => ctx.audit_api(&format!("{method:?}"), &request.path, &format!("failed: {error}")),
        }
    }
    let reply = result?;
    if command.raw || !reply.content_type.to_ascii_lowercase().contains("json") {
        let text = String::from_utf8_lossy(&reply.body).into_owned();
        if ctx.format.json {
            ctx.format.value(&json!({"status": reply.status, "content_type": reply.content_type, "body": text}));
        } else {
            print!("{text}");
            if !text.ends_with('\n') {
                println!();
            }
        }
        return Ok(());
    }
    let value: Value = serde_json::from_slice(&reply.body).map_err(|e| format!("response is not JSON: {e}"))?;
    if ctx.format.json {
        ctx.format.value(&json!({"status": reply.status, "content_type": reply.content_type, "data": value}));
    } else {
        println!("{}", serde_json::to_string_pretty(&value).unwrap_or_else(|_| value.to_string()));
    }
    Ok(())
}

pub fn run_project(command: ProjectCmd, ctx: &Context) -> Result<(), String> {
    let org = normalise_org(&ctx.org()?)?;
    match command {
        ProjectCmd::List => emit_value(ctx, &call(ctx, Method::Get, "/_apis/projects?$top=1000", None)?),
        ProjectCmd::Show { name } => {
            let name = name.or_else(|| ctx.options.project.clone()).ok_or("--project is required")?;
            emit_value(ctx, &call(ctx, Method::Get, &format!("/_apis/projects/{}?includeCapabilities=true", segment(&name)), None)?)
        }
        ProjectCmd::Create { name, description, visibility, process_id, source_control } => {
            let vc = if source_control.eq_ignore_ascii_case("tfvc") {
                json!({"tfvc": {"enabled": true}})
            } else {
                json!({"git": {"enabled": true}})
            };
            let mut body = json!({"name": name, "description": description, "visibility": visibility, "capabilities": {"versioncontrol": vc}});
            if let Some(id) = process_id {
                body["capabilities"]["processTemplate"] = json!({"templateTypeId": id});
            }
            if let Some(result) = call_write(ctx, Method::Post, "/_apis/projects", Some(body), "Create project")? {
                emit_value(ctx, &result)?;
            }
            Ok(())
        }
        ProjectCmd::Update { name, description, body, body_file } => {
            let mut value = match (body, body_file) {
                (_, Some(path)) => json_from_file(&path)?,
                (Some(text), None) => serde_json::from_str(&text).map_err(|e| format!("body is not valid JSON: {e}"))?,
                (None, None) => json!({}),
            };
            if let Some(name) = name {
                value["name"] = json!(name);
            }
            if let Some(description) = description {
                value["description"] = json!(description);
            }
            let project = project_of(ctx)?;
            if let Some(result) = call_write(ctx, Method::Patch, &format!("/_apis/projects/{}", segment(&project)), Some(value), "Update project")? {
                emit_value(ctx, &result)?;
            }
            Ok(())
        }
        ProjectCmd::Delete { name, confirm } => {
            let project = name.or_else(|| ctx.options.project.clone()).unwrap_or_else(|| ctx.project(&org).unwrap_or_default());
            if project.is_empty() {
                return Err("--project is required".into());
            }
            if !ctx.options.dry_run && confirm.as_deref() != Some(project.as_str()) {
                return Err(format!("deletion needs --confirm {project}"));
            }
            if let Some(result) = call_write(ctx, Method::Delete, &format!("/_apis/projects/{}", segment(&project)), None, "Delete project")? {
                emit_value(ctx, &result)?;
            }
            Ok(())
        }
    }
}

pub fn run_team(command: TeamCmd, ctx: &Context) -> Result<(), String> {
    match command {
        TeamCmd::List => emit_value(ctx, &call(ctx, Method::Get, "/_apis/projects/{project}/teams", None)?),
        TeamCmd::Show { team } => emit_value(ctx, &call(ctx, Method::Get, &format!("/_apis/projects/{{project}}/teams/{}", segment(&team)), None)?),
        TeamCmd::Create { name, description } => {
            let body = json!({"name": name, "description": description.unwrap_or_default()});
            if let Some(result) = call_write(ctx, Method::Post, "/_apis/projects/{project}/teams", Some(body), "Create team")? {
                emit_value(ctx, &result)?;
            }
            Ok(())
        }
        TeamCmd::Delete { team, confirm } => {
            if !ctx.options.dry_run && confirm.as_deref() != Some(team.as_str()) {
                return Err(format!("deletion needs --confirm {team}"));
            }
            if let Some(result) = call_write(ctx, Method::Delete, &format!("/_apis/projects/{{project}}/teams/{}", segment(&team)), None, "Delete team")? {
                emit_value(ctx, &result)?;
            }
            Ok(())
        }
        TeamCmd::Members { team } => emit_value(ctx, &call(ctx, Method::Get, &format!("/_apis/projects/{{project}}/teams/{}/members", segment(&team)), None)?),
    }
}

pub fn run_user(command: UserCmd, ctx: &Context) -> Result<(), String> {
    let org = normalise_org(&ctx.org()?)?;
    let base = format!("https://vssps.dev.azure.com/{}/_apis/graph", segment(&org));
    match command {
        UserCmd::List => emit_value(ctx, &call(ctx, Method::Get, &format!("{base}/users?api-version=7.1-preview.1"), None)?),
        UserCmd::Show { id } => emit_value(ctx, &call(ctx, Method::Get, &format!("{base}/users/{}?api-version=7.1-preview.1", segment(&id)), None)?),
    }
}

pub fn run_permission(command: PermissionCmd, ctx: &Context) -> Result<(), String> {
    match command {
        PermissionCmd::Namespaces => emit_value(ctx, &call(ctx, Method::Get, "/_apis/securitynamespaces", None)?),
        PermissionCmd::List { namespace_id, token } => emit_value(ctx, &call(ctx, Method::Get, &format!("/_apis/accesscontrolentries/{}?token={}", segment(&namespace_id), segment(&token)), None)?),
        PermissionCmd::Token { token } => emit_value(ctx, &call(ctx, Method::Get, &format!("/_apis/accesscontrollists?token={}", segment(&token)), None)?),
    }
}

pub fn run_repo(command: RepoCmd, ctx: &Context) -> Result<(), String> {
    match command {
        RepoCmd::List => emit_value(ctx, &call(ctx, Method::Get, "/{project}/_apis/git/repositories", None)?),
        RepoCmd::Show { repo } => emit_value(ctx, &call(ctx, Method::Get, &format!("/{{project}}/_apis/git/repositories/{}", segment(&repo)), None)?),
        RepoCmd::Branches { repo, wanted } => {
            let place = xtstack_core::model::Project { org: ctx.org()?, project: project_of(ctx)?, account: ctx.place(true)?.account };
            let found = ctx.found()?;
            let branches = xtstack_core::live::load_branches_with(ctx.transport(), found, &place, &repo, &wanted)?;
            if ctx.format.json {
                ctx.format.data(&branches)?;
            } else {
                for branch in branches {
                    println!("{} {}", branch.name, branch.commit);
                }
            }
            Ok(())
        }
        RepoCmd::Policies { repo } => emit_value(ctx, &call(ctx, Method::Get, &format!("/{{project}}/_apis/git/repositories/{}/policyConfigurations", segment(&repo)), None)?),
    }
}

pub fn run_pipeline(command: PipelineCmd, ctx: &Context) -> Result<(), String> {
    match command {
        PipelineCmd::List => emit_value(ctx, &call(ctx, Method::Get, "/{project}/_apis/build/definitions", None)?),
        PipelineCmd::Show { id } => emit_value(ctx, &call(ctx, Method::Get, &format!("/{{project}}/_apis/build/definitions/{id}"), None)?),
        PipelineCmd::Builds { definition, top } => {
            let filter = definition.map(|id| format!("&definitions={id}")).unwrap_or_default();
            emit_value(ctx, &call(ctx, Method::Get, &format!("/{{project}}/_apis/build/builds?$top={top}{filter}"), None)?)
        }
        PipelineCmd::Run { id, branch } => {
            let branch = if branch.starts_with("refs/") { branch } else { format!("refs/heads/{branch}") };
            let body = json!({"definition": {"id": id}, "sourceBranch": branch});
            if let Some(result) = call_write(ctx, Method::Post, "/{project}/_apis/build/builds", Some(body), "Queue build")? {
                emit_value(ctx, &result)?;
            }
            Ok(())
        }
    }
}

pub fn run_release(command: ReleaseCmd, ctx: &Context) -> Result<(), String> {
    match command {
        ReleaseCmd::Definitions => emit_value(ctx, &call(ctx, Method::Get, "/{project}/_apis/release/definitions", None)?),
        ReleaseCmd::Deployments { top } => emit_value(ctx, &call(ctx, Method::Get, &format!("/{{project}}/_apis/release/deployments?$top={top}"), None)?),
    }
}

pub fn run_test(command: TestCmd, ctx: &Context) -> Result<(), String> {
    match command {
        TestCmd::Plans => emit_value(ctx, &call(ctx, Method::Get, "/{project}/_apis/test/plans", None)?),
        TestCmd::Runs { top } => emit_value(ctx, &call(ctx, Method::Get, &format!("/{{project}}/_apis/test/runs?$top={top}"), None)?),
    }
}

pub fn run_wiki(command: WikiCmd, ctx: &Context) -> Result<(), String> {
    match command {
        WikiCmd::List => emit_value(ctx, &call(ctx, Method::Get, "/{project}/_apis/wiki/wikis", None)?),
        WikiCmd::Page { wiki, path } => {
            let path: Vec<String> = path.trim_start_matches('/').split('/').filter(|p| !p.is_empty()).map(segment).collect();
            emit_value(ctx, &call(ctx, Method::Get, &format!("/{{project}}/_apis/wiki/wikis/{}/pages/{}?includeContent=true", segment(&wiki), path.join("/")), None)?)
        }
    }
}

pub fn run_hook(command: HookCmd, ctx: &Context) -> Result<(), String> {
    match command {
        HookCmd::List => emit_value(ctx, &call(ctx, Method::Get, "/_apis/hooks/subscriptions", None)?),
        HookCmd::Show { id } => emit_value(ctx, &call(ctx, Method::Get, &format!("/_apis/hooks/subscriptions/{}", segment(&id)), None)?),
        HookCmd::Delete { id, confirm } => {
            if !ctx.options.dry_run && confirm.as_deref() != Some(id.as_str()) {
                return Err(format!("deletion needs --confirm {id}"));
            }
            if let Some(result) = call_write(ctx, Method::Delete, &format!("/_apis/hooks/subscriptions/{}", segment(&id)), None, "Delete service hook")? {
                emit_value(ctx, &result)?;
            }
            Ok(())
        }
        HookCmd::Create { body_file } => {
            let body = json_from_file(&body_file)?;
            if let Some(result) = call_write(ctx, Method::Post, "/_apis/hooks/subscriptions", Some(body), "Create service hook")? {
                emit_value(ctx, &result)?;
            }
            Ok(())
        }
    }
}

pub fn run_search(command: SearchCmd, ctx: &Context) -> Result<(), String> {
    let org = normalise_org(&ctx.org()?)?;
    let project = project_of(ctx)?;
    let (path, body) = match command {
        SearchCmd::Work { words, top } => (
            format!("https://almsearch.dev.azure.com/{}/{}/_apis/search/workitemsearchresults?api-version=7.1", segment(&org), segment(&project)),
            json!({"searchText": words, "$top": top}),
        ),
        SearchCmd::Code { words, top } => (
            format!("https://almsearch.dev.azure.com/{}/{}/_apis/search/codesearchresults?api-version=7.1", segment(&org), segment(&project)),
            json!({"searchText": words, "$top": top}),
        ),
    };
    // Search is a POST but read-only; call without a write confirmation.
    emit_value(ctx, &call(ctx, Method::Post, &path, Some(body))?)
}
