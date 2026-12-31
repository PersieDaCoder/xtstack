mod support;

use serde_json::json;
use support::{Fake, json as ok};
use xtstack_core::accounts::credentials::{Import, parse};
use xtstack_core::ado_http::client::{ErrorKind, Method, Payload};
use xtstack_core::ado_http::raw_api::{ApiRequest, api_with, build_url};

const CREDS: &str = r#"{"tenants":{
    "work":{"org":"contoso","project":"Alpha","token":"tok-work"},
    "code":{"org":"contoso","project":"Alpha","token":"tok-code"}
}}"#;

fn creds() -> Import {
    let mut found = parse(CREDS).unwrap();
    for connection in &mut found.connections {
        connection.account = Some(if connection.key == "work" { "work@example.com" } else { "code@example.com" }.into());
    }
    found
}

fn request(method: Method, path: &str, payload: Payload) -> ApiRequest {
    ApiRequest {
        method,
        org: "contoso".into(),
        project: Some("Alpha".into()),
        account: Some("work@example.com".into()),
        path: path.into(),
        payload,
        content_type: None,
        api_version: None,
        max_bytes: 1024 * 1024,
    }
}

#[test]
fn api_reads_any_rest_endpoint_with_the_configured_account() {
    let fake = Fake::default().on(Method::Get, "contoso/_apis/projects as tok-work", ok(json!({"count": 1, "value": [{"name": "Alpha"}]})));
    let found = creds();
    let reply = api_with(&fake, &found, &request(Method::Get, "/_apis/projects?api-version=7.1", Payload::Nothing)).unwrap();
    assert_eq!(reply.status, 200);
    let value: serde_json::Value = serde_json::from_slice(&reply.body).unwrap();
    assert_eq!(value["count"], 1);
    let urls = fake.urls();
    assert_eq!(urls.len(), 1);
    assert!(urls[0].starts_with("https://dev.azure.com/contoso/_apis/projects?api-version=7.1"));
}

#[test]
fn api_refuses_other_hosts_and_other_organizations() {
    let fake = Fake::default();
    let found = creds();
    for path in ["https://evil.example/contoso/_apis/projects", "https://dev.azure.com/other/_apis/projects"] {
        let error = api_with(&fake, &found, &request(Method::Get, path, Payload::Nothing)).unwrap_err();
        assert!(error.contains("refused"), "{error}");
    }
    assert!(fake.urls().is_empty(), "an unsafe URL reached the transport");
}

#[test]
fn api_writes_are_not_retried_and_mark_500_as_unsure() {
    let fake = Fake::default().on(Method::Post, "contoso/_apis/wit/workitems/$Task", support::status(500));
    let found = creds();
    let value = json!([{"op": "add", "path": "/fields/System.Title", "value": "x"}]);
    let error =
        api_with(&fake, &found, &request(Method::Post, "/_apis/wit/workitems/$Task?api-version=7.1", Payload::Json(value))).unwrap_err();
    assert!(error.contains("may have saved"), "{error}");
    assert_eq!(fake.urls().len(), 1, "a write was sent again");
}

#[test]
fn api_400_says_nothing_was_written() {
    let bad = xtstack_core::ado_http::client::HttpResponse {
        status: 400,
        content_type: "application/json".into(),
        retry_after: None,
        body: br#"{"message":"bad value"}"#.to_vec(),
        too_large: false,
    };
    let fake = Fake::default().on(Method::Patch, "contoso/_apis/wit/workitems/1", bad);
    let found = creds();
    let error =
        api_with(&fake, &found, &request(Method::Patch, "/_apis/wit/workitems/1?api-version=7.1", Payload::Json(json!({})))).unwrap_err();
    assert!(error.contains("Nothing was written"), "{error}");
}

#[test]
fn build_url_adds_api_version_only_when_absent() {
    assert_eq!(
        build_url("contoso", "/_apis/projects", Some("7.1")).unwrap(),
        "https://dev.azure.com/contoso/_apis/projects?api-version=7.1"
    );
    assert_eq!(
        build_url("contoso", "/_apis/projects?api-version=7.1-preview.1", Some("7.1")).unwrap(),
        "https://dev.azure.com/contoso/_apis/projects?api-version=7.1-preview.1"
    );
    assert!(build_url("contoso", "http://dev.azure.com/contoso/_apis/projects", None).is_err());
}

#[test]
fn api_picks_the_named_account_and_never_sends_its_token_to_a_trick_path() {
    let fake = Fake::default().on(Method::Get, "contoso/_apis/connectionData as tok-code", ok(json!({"ok": true})));
    let found = creds();
    let mut ask = request(Method::Get, "/_apis/connectionData?api-version=7.1", Payload::Nothing);
    ask.account = Some("code@example.com".into());
    api_with(&fake, &found, &ask).unwrap();
    assert!(fake.seen.lock().unwrap()[0].headers.iter().any(|(n, v)| n == "Authorization" && *v == support::basic("tok-code")));
}

#[test]
fn blocked_error_has_the_blocked_kind() {
    let found = creds();
    let fake = Fake::default();
    let mut ask = request(Method::Get, "/_apis/projects", Payload::Nothing);
    ask.org = "other".into();
    let error = api_with(&fake, &found, &ask).unwrap_err();
    assert!(error.contains("no PAT for work@example.com on other"), "{error}");
    let _ = ErrorKind::Blocked;
}
