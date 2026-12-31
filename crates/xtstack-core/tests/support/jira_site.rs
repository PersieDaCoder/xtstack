#![allow(dead_code)]
//! An invented site of Jira: example.atlassian.net with the project KEY.

use std::sync::Mutex;
use std::time::Duration;

use base64::Engine;
use serde_json::{Value, json};
use xtstack_core::accounts::credentials::{Connection, Import, Secret};
use xtstack_core::ado_http::client::{HttpRequest, HttpResponse, Method, Transport};
use xtstack_core::ado_http::memo::Memo;
use xtstack_core::model::{ItemRef, Project};

use crate::support::{Fake, json as reply};

pub const ORG: &str = "jira:example.atlassian.net/KEY";
pub const EMAIL: &str = "ann@example.com";
pub const ME: &str = "712020:ann";
pub const ROOT: &str = "https://example.atlassian.net";
/// 2026-01-05T02:12:11Z
pub const REV: u32 = 1_767_579_131;
pub const UPDATED: &str = "2026-01-05T09:12:11.000+0700";

pub fn connection() -> Connection {
    Connection {
        key: "jira:example.atlassian.net/ann@example.com".into(),
        org: ORG.into(),
        project: "KEY".into(),
        token: Secret::new("secret".into()),
        account: Some(EMAIL.into()),
    }
}

pub fn found() -> Import {
    Import { connections: vec![connection()], ..Import::default() }
}

pub fn place() -> Project {
    Project { org: ORG.into(), project: "KEY".into(), account: EMAIL.into() }
}

pub fn reference(id: u32) -> ItemRef {
    ItemRef {
        org: ORG.into(),
        project: "KEY".into(),
        account: EMAIL.into(),
        id,
        kind: String::new(),
        title: String::new(),
        state: String::new(),
        assigned_to: String::new(),
        remaining: None,
    }
}

pub fn signed() -> String {
    format!("Basic {}", base64::engine::general_purpose::STANDARD.encode("ann@example.com:secret"))
}

pub fn person(id: &str, name: &str) -> Value {
    json!({"accountId": id, "displayName": name, "active": true, "accountType": "atlassian"})
}

pub fn doc(content: Value) -> Value {
    json!({"type": "doc", "version": 1, "content": content})
}

pub fn said(text: &str) -> Value {
    doc(json!([{"type": "paragraph", "content": [{"type": "text", "text": text}]}]))
}

pub fn status(name: &str) -> Value {
    let (id, key) = match name {
        "To Do" => ("1", "new"),
        "Done" => ("3", "done"),
        _ => ("2", "indeterminate"),
    };
    json!({"id": id, "name": name, "statusCategory": {"key": key}})
}

/// An issue with the usual fields. `more` adds fields or changes them.
pub fn issue(id: u32, more: Value) -> Value {
    let mut fields = json!({
        "summary": "Pay by card",
        "status": status("In Progress"),
        "issuetype": {"id": "10", "name": "Story"},
        "assignee": person(ME, "Ann"),
        "priority": {"id": "p2", "name": "High"},
        "labels": ["web", "pay"],
        "components": [{"id": "70", "name": "Shop"}],
        "created": "2026-01-01T08:00:00.000+0000",
        "updated": UPDATED,
        "description": said("Old text"),
        "duedate": "2026-01-20",
        "timeoriginalestimate": 28800,
        "timeestimate": 5400,
        "customfield_10015": "2026-01-02",
        "customfield_10020": [
            {"id": 4, "name": "Sprint 4", "state": "closed", "endDate": "2025-12-30T00:00:00.000Z"},
            {"id": 5, "name": "Sprint 5", "state": "active"},
        ],
        "customfield_10016": 3.0,
    });
    for (name, value) in more.as_object().unwrap() {
        fields[name] = value.clone();
    }
    json!({"id": (10_000 + id).to_string(), "key": format!("KEY-{id}"), "fields": fields})
}

pub fn issues(all: Value) -> HttpResponse {
    reply(json!({"issues": all, "isLast": true}))
}

fn fields() -> Value {
    let custom = |id: &str, name: &str, kind: &str, plugin: &str, custom: &str| json!({"id": id, "name": name, "custom": true, "schema": {"type": kind, "custom": format!("{plugin}:{custom}")}});
    const PLAIN: &str = "com.atlassian.jira.plugin.system.customfieldtypes";
    json!([
        {"id": "summary", "name": "Summary", "custom": false, "schema": {"type": "string", "system": "summary"}},
        custom("customfield_10020", "Sprint", "array", "com.pyxis.greenhopper.jira", "gh-sprint"),
        custom("customfield_10015", "Start date", "date", PLAIN, "datepicker"),
        custom("customfield_10016", "Story point estimate", "number", "com.pyxis.greenhopper.jira", "jsw-story-points"),
        custom("customfield_10030", "Team", "option", PLAIN, "select"),
        custom("customfield_10031", "Notes", "string", PLAIN, "textarea"),
        custom("customfield_10019", "Rank", "any", "com.pyxis.greenhopper.jira", "gh-lexo-rank"),
    ])
}

/// What nearly every question reads first. Add the other routes before these, because the first one that fits answers.
pub fn site(fake: Fake) -> Fake {
    let kind = |id: &str, name: &str| json!({"id": id, "name": name, "statuses": [status("To Do"), status("In Progress"), status("Done")]});
    fake.on(Method::Get, "/rest/api/3/myself", reply(person(ME, "Ann")))
        .on(Method::Get, "/rest/api/3/field", reply(fields()))
        .on(
            Method::Get,
            "/rest/api/3/priority/search",
            reply(json!({"isLast": true, "values": [
                {"id": "p1", "name": "Highest"}, {"id": "p2", "name": "High"}, {"id": "p3", "name": "Medium"},
            ]})),
        )
        .on(Method::Get, "/rest/api/3/project/KEY/statuses", reply(json!([kind("10", "Story"), kind("11", "Bug")])))
        .on(Method::Get, "remotelink", reply(json!([])))
        .on(Method::Get, "changelog?", reply(json!({"values": [], "total": 0})))
        .on(Method::Get, "comment?", reply(json!({"comments": [], "total": 0})))
        .on(Method::Post, "/rest/api/3/search/jql", issues(json!([])))
}

pub fn body(request: &HttpRequest) -> Value {
    serde_json::from_slice(request.body.as_deref().unwrap_or(b"null")).unwrap()
}

/// The requests that change something: method, path and body.
pub fn writes(fake: &Fake) -> Vec<(Method, String, Value)> {
    let seen = fake.seen.lock().unwrap();
    let changes = seen.iter().filter(|r| r.method != Method::Get && !r.url.ends_with("/search/jql"));
    changes.map(|r| (r.method, r.url.trim_start_matches(ROOT).to_owned(), body(r))).collect()
}

/// The queries, in their order.
pub fn queries(fake: &Fake) -> Vec<String> {
    let seen = fake.seen.lock().unwrap();
    seen.iter().filter(|r| r.url.ends_with("/search/jql")).map(|r| body(r)["jql"].as_str().unwrap().to_owned()).collect()
}

/// A site that remembers, as the transport of the app does.
pub struct Remembering {
    pub fake: Fake,
    memo: Memo,
}

impl Remembering {
    pub fn new(fake: Fake) -> Remembering {
        Remembering { fake, memo: Memo::default() }
    }
}

impl Transport for Remembering {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, String> {
        self.fake.send(request)
    }

    fn pause(&self, duration: Duration) {
        self.fake.pause(duration);
    }

    fn memo(&self) -> Option<&Memo> {
        Some(&self.memo)
    }
}

/// Loses the connection after a request that changes something has left.
pub struct Cut {
    pub fake: Fake,
    pub sent: Mutex<u32>,
}

impl Transport for Cut {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, String> {
        if request.method != Method::Get && !request.url.ends_with("/search/jql") {
            *self.sent.lock().unwrap() += 1;
            return Err("connection reset".into());
        }
        self.fake.send(request)
    }

    fn pause(&self, duration: Duration) {
        self.fake.pause(duration);
    }
}
