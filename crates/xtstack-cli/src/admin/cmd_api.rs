use std::path::PathBuf;

use clap::Args;
use serde_json::{Value, json};
use xtstack_core::ado_http::client::{Method, Payload};
use xtstack_core::ado_http::raw_api::{ApiRequest, api_with};

use crate::admin::cmd_admin::expand;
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

pub(crate) fn json_from_file(path: &PathBuf) -> Result<Value, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{} is not valid JSON: {e}", path.display()))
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
                        if method == Method::Patch && content_type.as_deref().is_none_or(|t| t.to_ascii_lowercase().contains("json-patch"))
                        {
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
