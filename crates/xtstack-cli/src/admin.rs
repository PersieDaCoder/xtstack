use std::path::PathBuf;

use clap::{Args, Subcommand};
use serde_json::{Value, json};
use xtstack_core::api::{ApiRequest, api_with};
use xtstack_core::client::{Method, Payload, segment};

use crate::context::{Context, normalise_org};
use crate::output::text_columns;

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
        /// Project name
        #[arg(long)]
        name: String,
        /// Project description
        #[arg(long, default_value = "")]
        description: String,
        /// Project visibility: private or public
        #[arg(long, default_value = "private")]
        visibility: String,
        /// Process template ID (GUID) from `xtstack api GET /_apis/process/processes`
        #[arg(long)]
        process_id: Option<String>,
        /// Source control type: git or tfvc
        #[arg(long, default_value = "git")]
        source_control: String,
    },
    /// Update a project
    Update {
        /// New project name
        #[arg(long)]
        name: Option<String>,
        /// New project description
        #[arg(long)]
        description: Option<String>,
        /// JSON request body
        #[arg(long)]
        body: Option<String>,
        /// Read the JSON request body from a file
        #[arg(long)]
        body_file: Option<PathBuf>,
    },
    /// Delete a project
    Delete {
        /// Project name
        #[arg(long)]
        name: Option<String>,
        /// Must match the project name
        #[arg(long)]
        confirm: Option<String>,
    },
}

#[derive(Subcommand, Debug)]
pub enum TeamCmd {
    /// List teams
    List,
    /// Show a team
    Show { team: String },
    /// Create a team
    Create {
        name: String,
        /// Team description
        #[arg(long)]
        description: Option<String>,
    },
    /// Delete a team
    Delete {
        team: String,
        /// Must match the team name
        #[arg(long)]
        confirm: Option<String>,
    },
    /// List the members of a team
    Members { team: String },
}

#[derive(Subcommand, Debug)]
pub enum UserCmd {
    /// List users in the organization
    List,
    /// Show one user
    Show { id: String },
}

#[derive(Subcommand, Debug)]
pub enum PermissionCmd {
    /// List security namespaces
    Namespaces,
    /// List access control entries for a namespace and security token
    List {
        /// Security namespace ID
        #[arg(long)]
        namespace_id: String,
        /// Security token
        #[arg(long)]
        token: String,
    },
    /// List access control entries across all namespaces for a token
    Token {
        /// Security token
        #[arg(long)]
        token: String,
    },
}

#[derive(Subcommand, Debug)]
pub enum RepoCmd {
    /// List repositories
    List,
    /// Show a repository
    Show { repo: String },
    /// List branches of a repository
    Branches {
        repo: String,
        /// Only branches whose name contains this text
        #[arg(long, default_value = "")]
        wanted: String,
    },
    /// List branch policies of a repository
    Policies { repo: String },
}

#[derive(Subcommand, Debug)]
pub enum PipelineCmd {
    /// List build pipelines
    List,
    /// Show a build pipeline
    Show { id: u32 },
    /// List builds
    Builds {
        /// Only builds of this pipeline ID
        #[arg(long)]
        definition: Option<u32>,
        /// Show at most this many builds
        #[arg(long, default_value_t = 20)]
        top: usize,
    },
    /// Queue a build
    Run {
        id: u32,
        /// Branch to build
        #[arg(long)]
        branch: String,
    },
}

#[derive(Subcommand, Debug)]
pub enum ReleaseCmd {
    /// List release definitions
    Definitions,
    /// List recent deployments
    Deployments {
        /// Show at most this many deployments
        #[arg(long, default_value_t = 20)]
        top: usize,
    },
}

#[derive(Subcommand, Debug)]
pub enum TestCmd {
    /// List test plans
    Plans,
    /// List test runs
    Runs {
        /// Show at most this many test runs
        #[arg(long, default_value_t = 20)]
        top: usize,
    },
}

#[derive(Subcommand, Debug)]
pub enum WikiCmd {
    /// List wikis
    List,
    /// Show a wiki page
    Page { wiki: String, path: String },
}

#[derive(Subcommand, Debug)]
pub enum HookCmd {
    /// List service hooks
    List,
    /// Show a service hook
    Show { id: String },
    /// Delete a service hook
    Delete {
        id: String,
        /// Must match the service hook ID
        #[arg(long)]
        confirm: Option<String>,
    },
    /// Create a service hook
    Create {
        /// JSON request body file
        #[arg(long)]
        body_file: PathBuf,
    },
}

#[derive(Subcommand, Debug)]
pub enum SearchCmd {
    /// Search work items
    Work {
        /// Search words
        #[arg(long)]
        words: String,
        /// Show at most this many results
        #[arg(long, default_value_t = 20)]
        top: usize,
    },
    /// Search code
    Code {
        /// Search words
        #[arg(long)]
        words: String,
        /// Show at most this many results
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

fn plain_cell(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        Value::Bool(flag) => flag.to_string(),
        Value::Array(items) => items.iter().map(plain_cell).collect::<Vec<_>>().join(", "),
        Value::Object(map) => ["displayName", "name", "uniqueName", "id"].iter().find_map(|key| map.get(*key).map(plain_cell)).unwrap_or_default(),
        Value::Null => String::new(),
    }
}

fn at(value: &Value, path: &[&str]) -> String {
    let mut cur = value;
    for key in path {
        let Some(next) = cur.get(*key) else { return String::new() };
        cur = next;
    }
    plain_cell(cur)
}

fn at_any(value: &Value, paths: &[&[&str]]) -> String {
    paths.iter().map(|path| at(value, path)).find(|text| !text.is_empty()).unwrap_or_default()
}

fn flag(value: &Value, path: &[&str]) -> String {
    let mut cur = value;
    for key in path {
        let Some(next) = cur.get(*key) else { return String::new() };
        cur = next;
    }
    match cur {
        Value::Bool(flag) => if *flag { "yes" } else { "no" }.into(),
        other => plain_cell(other),
    }
}

fn rows_of(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).or_else(|| value.get("value").and_then(Value::as_array).map(Vec::as_slice)).unwrap_or(&[])
}

fn emit_list(ctx: &Context, value: &Value, headers: &[&str], empty: &str, cells: impl Fn(&Value) -> Vec<String>) -> Result<(), String> {
    if ctx.format.json {
        ctx.format.value(value);
        return Ok(());
    }
    let rows: Vec<Vec<String>> = rows_of(value).iter().map(cells).collect();
    if rows.is_empty() {
        ctx.format.line(empty);
    } else {
        ctx.format.line_always(&text_columns(&rows, headers));
    }
    Ok(())
}

fn emit_fields(ctx: &Context, value: &Value, fields: &[(&str, &[&str])]) -> Result<(), String> {
    if ctx.format.json {
        ctx.format.value(value);
        return Ok(());
    }
    for (label, path) in fields {
        let text = at(value, path);
        if !text.is_empty() {
            ctx.format.line(&format!("{label}: {text}"));
        }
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
        ProjectCmd::List => {
            let value = call(ctx, Method::Get, "/_apis/projects?$top=1000", None)?;
            emit_list(ctx, &value, &["NAME", "STATE", "VISIBILITY", "ID"], "No projects found.", |v| {
                vec![at(v, &["name"]), at(v, &["state"]), at(v, &["visibility"]), at(v, &["id"])]
            })
        }
        ProjectCmd::Show { name } => {
            let name = name.or_else(|| ctx.options.project.clone()).ok_or("--project is required")?;
            let value = call(ctx, Method::Get, &format!("/_apis/projects/{}?includeCapabilities=true", segment(&name)), None)?;
            emit_fields(ctx, &value, &[
                ("Name", &["name"]),
                ("ID", &["id"]),
                ("State", &["state"]),
                ("Visibility", &["visibility"]),
                ("Description", &["description"]),
                ("Process", &["capabilities", "processTemplate", "templateTypeId"]),
            ])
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
        TeamCmd::List => {
            let value = call(ctx, Method::Get, "/_apis/projects/{project}/teams", None)?;
            emit_list(ctx, &value, &["NAME", "ID", "DESCRIPTION"], "No teams found.", |v| {
                vec![at(v, &["name"]), at(v, &["id"]), at(v, &["description"])]
            })
        }
        TeamCmd::Show { team } => {
            let value = call(ctx, Method::Get, &format!("/_apis/projects/{{project}}/teams/{}", segment(&team)), None)?;
            emit_fields(ctx, &value, &[
                ("Name", &["name"]),
                ("ID", &["id"]),
                ("Description", &["description"]),
                ("Project", &["projectName"]),
            ])
        }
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
        TeamCmd::Members { team } => {
            let value = call(ctx, Method::Get, &format!("/_apis/projects/{{project}}/teams/{}/members", segment(&team)), None)?;
            emit_list(ctx, &value, &["NAME", "UNIQUE", "ID"], "No team members found.", |v| {
                vec![
                    at_any(v, &[&["identity", "displayName"], &["displayName"]]),
                    at_any(v, &[&["identity", "uniqueName"], &["uniqueName"]]),
                    at_any(v, &[&["identity", "id"], &["id"]]),
                ]
            })
        }
    }
}

pub fn run_user(command: UserCmd, ctx: &Context) -> Result<(), String> {
    let org = normalise_org(&ctx.org()?)?;
    let base = format!("https://vssps.dev.azure.com/{}/_apis/graph", segment(&org));
    match command {
        UserCmd::List => {
            let value = call(ctx, Method::Get, &format!("{base}/users?api-version=7.1-preview.1"), None)?;
            emit_list(ctx, &value, &["DISPLAY NAME", "PRINCIPAL NAME", "EMAIL", "ID"], "No users found.", |v| {
                vec![
                    at(v, &["displayName"]),
                    at(v, &["principalName"]),
                    at(v, &["mailAddress"]),
                    at_any(v, &[&["id"], &["originId"]]),
                ]
            })
        }
        UserCmd::Show { id } => {
            let value = call(ctx, Method::Get, &format!("{base}/users/{}?api-version=7.1-preview.1", segment(&id)), None)?;
            emit_fields(ctx, &value, &[
                ("Display name", &["displayName"]),
                ("Principal name", &["principalName"]),
                ("Email", &["mailAddress"]),
                ("ID", &["id"]),
                ("Origin ID", &["originId"]),
            ])
        }
    }
}

pub fn run_permission(command: PermissionCmd, ctx: &Context) -> Result<(), String> {
    match command {
        PermissionCmd::Namespaces => {
            let value = call(ctx, Method::Get, "/_apis/securitynamespaces", None)?;
            emit_list(ctx, &value, &["ID", "NAME", "DISPLAY NAME"], "No security namespaces found.", |v| {
                vec![at_any(v, &[&["namespaceId"], &["id"]]), at(v, &["name"]), at(v, &["displayName"])]
            })
        }
        PermissionCmd::List { namespace_id, token } => emit_value(ctx, &call(ctx, Method::Get, &format!("/_apis/accesscontrolentries/{}?token={}", segment(&namespace_id), segment(&token)), None)?),
        PermissionCmd::Token { token } => emit_value(ctx, &call(ctx, Method::Get, &format!("/_apis/accesscontrollists?token={}", segment(&token)), None)?),
    }
}

pub fn run_repo(command: RepoCmd, ctx: &Context) -> Result<(), String> {
    match command {
        RepoCmd::List => {
            let value = call(ctx, Method::Get, "/{project}/_apis/git/repositories", None)?;
            emit_list(ctx, &value, &["NAME", "DEFAULT BRANCH", "ID"], "No repositories found.", |v| {
                vec![
                    at(v, &["name"]),
                    at(v, &["defaultBranch"]).trim_start_matches("refs/heads/").to_owned(),
                    at(v, &["id"]),
                ]
            })
        }
        RepoCmd::Show { repo } => {
            let value = call(ctx, Method::Get, &format!("/{{project}}/_apis/git/repositories/{}", segment(&repo)), None)?;
            emit_fields(ctx, &value, &[
                ("Name", &["name"]),
                ("ID", &["id"]),
                ("Default branch", &["defaultBranch"]),
                ("Web URL", &["webUrl"]),
            ])
        }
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
        RepoCmd::Policies { repo } => {
            let value = call(ctx, Method::Get, &format!("/{{project}}/_apis/git/repositories/{}/policyConfigurations", segment(&repo)), None)?;
            emit_list(ctx, &value, &["ID", "TYPE", "ENABLED", "BLOCKING"], "No policies found.", |v| {
                vec![
                    at(v, &["id"]),
                    at_any(v, &[&["type", "displayName"], &["type", "id"]]),
                    flag(v, &["isEnabled"]),
                    flag(v, &["isBlocking"]),
                ]
            })
        }
    }
}

pub fn run_pipeline(command: PipelineCmd, ctx: &Context) -> Result<(), String> {
    match command {
        PipelineCmd::List => {
            let value = call(ctx, Method::Get, "/{project}/_apis/build/definitions", None)?;
            emit_list(ctx, &value, &["ID", "NAME", "PATH"], "No pipelines found.", |v| {
                vec![at(v, &["id"]), at(v, &["name"]), at(v, &["path"])]
            })
        }
        PipelineCmd::Show { id } => {
            let value = call(ctx, Method::Get, &format!("/{{project}}/_apis/build/definitions/{id}"), None)?;
            emit_fields(ctx, &value, &[
                ("Name", &["name"]),
                ("ID", &["id"]),
                ("Path", &["path"]),
                ("Repository", &["repository", "name"]),
            ])
        }
        PipelineCmd::Builds { definition, top } => {
            let filter = definition.map(|id| format!("&definitions={id}")).unwrap_or_default();
            let value = call(ctx, Method::Get, &format!("/{{project}}/_apis/build/builds?$top={top}{filter}"), None)?;
            emit_list(ctx, &value, &["ID", "NUMBER", "STATUS", "RESULT", "PIPELINE"], "No builds found.", |v| {
                vec![
                    at(v, &["id"]),
                    at(v, &["buildNumber"]),
                    at(v, &["status"]),
                    at(v, &["result"]),
                    at(v, &["definition", "name"]),
                ]
            })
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
        ReleaseCmd::Definitions => {
            let value = call(ctx, Method::Get, "/{project}/_apis/release/definitions", None)?;
            emit_list(ctx, &value, &["ID", "NAME", "PATH"], "No release definitions found.", |v| {
                vec![at(v, &["id"]), at(v, &["name"]), at(v, &["path"])]
            })
        }
        ReleaseCmd::Deployments { top } => {
            let value = call(ctx, Method::Get, &format!("/{{project}}/_apis/release/deployments?$top={top}"), None)?;
            emit_list(ctx, &value, &["ID", "RELEASE", "ENVIRONMENT", "STATUS"], "No deployments found.", |v| {
                vec![
                    at(v, &["id"]),
                    at(v, &["release", "name"]),
                    at(v, &["environment", "name"]),
                    at_any(v, &[&["deploymentStatus"], &["status"]]),
                ]
            })
        }
    }
}

pub fn run_test(command: TestCmd, ctx: &Context) -> Result<(), String> {
    match command {
        TestCmd::Plans => {
            let value = call(ctx, Method::Get, "/{project}/_apis/test/plans", None)?;
            emit_list(ctx, &value, &["ID", "NAME", "STATE", "AREA"], "No test plans found.", |v| {
                vec![at(v, &["id"]), at(v, &["name"]), at(v, &["state"]), at(v, &["areaPath"])]
            })
        }
        TestCmd::Runs { top } => {
            let value = call(ctx, Method::Get, &format!("/{{project}}/_apis/test/runs?$top={top}"), None)?;
            emit_list(ctx, &value, &["ID", "NAME", "STATE", "TOTAL", "PASSED"], "No test runs found.", |v| {
                vec![
                    at(v, &["id"]),
                    at(v, &["name"]),
                    at(v, &["state"]),
                    at(v, &["totalTests"]),
                    at(v, &["passedTests"]),
                ]
            })
        }
    }
}

pub fn run_wiki(command: WikiCmd, ctx: &Context) -> Result<(), String> {
    match command {
        WikiCmd::List => {
            let value = call(ctx, Method::Get, "/{project}/_apis/wiki/wikis", None)?;
            emit_list(ctx, &value, &["NAME", "TYPE", "MAPPED PATH"], "No wikis found.", |v| {
                vec![at(v, &["name"]), at(v, &["type"]), at(v, &["mappedPath"])]
            })
        }
        WikiCmd::Page { wiki, path } => {
            let path: Vec<String> = path.trim_start_matches('/').split('/').filter(|p| !p.is_empty()).map(segment).collect();
            emit_value(ctx, &call(ctx, Method::Get, &format!("/{{project}}/_apis/wiki/wikis/{}/pages/{}?includeContent=true", segment(&wiki), path.join("/")), None)?)
        }
    }
}

pub fn run_hook(command: HookCmd, ctx: &Context) -> Result<(), String> {
    match command {
        HookCmd::List => {
            let value = call(ctx, Method::Get, "/_apis/hooks/subscriptions", None)?;
            emit_list(ctx, &value, &["ID", "EVENT", "CONSUMER", "STATUS"], "No service hooks found.", |v| {
                vec![at(v, &["id"]), at(v, &["eventType"]), at(v, &["consumerId"]), at(v, &["status"])]
            })
        }
        HookCmd::Show { id } => {
            let value = call(ctx, Method::Get, &format!("/_apis/hooks/subscriptions/{}", segment(&id)), None)?;
            emit_fields(ctx, &value, &[
                ("ID", &["id"]),
                ("Event", &["eventType"]),
                ("Consumer", &["consumerId"]),
                ("Status", &["status"]),
                ("Publisher", &["publisherId"]),
            ])
        }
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
