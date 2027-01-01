#![allow(dead_code)]

//! Invented replies of a GitLab on its own host, with a project in a subgroup.

use std::time::{Duration, SystemTime};

use serde_json::{Value, json};
use xtstack_core::accounts::credentials::{Connection, Import, Secret};
use xtstack_core::ado_http::client::{HttpRequest, HttpResponse, Method, Transport};
use xtstack_core::ado_http::memo::Memo;
use xtstack_core::connectors::dispatch;
use xtstack_core::data::write_dispatch::{Receipt, Write};
use xtstack_core::data::write_errors::WriteError;
use xtstack_core::model::{PrKey, Project};

use crate::support::{Fake, json as reply};

pub const ORG: &str = "gitlab:git.example.org/team/apps/web";
pub const API: &str = "https://git.example.org/api/v4/projects/team%2Fapps%2Fweb";
pub const CHANGED: &str = "2026-05-04T10:00:00.000Z";
/// The same moment in seconds, which is the revision.
pub const REV: u32 = 1_777_888_800;

pub fn connection(org: &str, token: &str, account: &str) -> Connection {
    let project = org.rsplit('/').next().unwrap().to_owned();
    Connection {
        key: format!("gitlab:git.example.org/{account}"),
        org: org.into(),
        project,
        token: Secret::new(token.into()),
        account: Some(account.into()),
    }
}

pub fn found() -> Import {
    Import { connections: vec![connection(ORG, "glpat-sam", "sam")], ..Import::default() }
}

pub fn place() -> Project {
    Project { org: ORG.into(), project: "web".into(), account: "sam".into() }
}

pub fn key(id: u32) -> PrKey {
    PrKey { place: place(), repo: "web".into(), id }
}

pub fn sam() -> Value {
    json!({"id": 7, "username": "sam", "name": "Sam Lee", "state": "active", "avatar_url": "https://git.example.org/uploads/-/user/7.png"})
}

pub fn kim() -> Value {
    json!({"id": 8, "username": "kim", "name": "Kim Roe", "state": "active", "avatar_url": "https://pictures.example.net/8.png"})
}

pub fn signed() -> Fake {
    Fake::default().on(Method::Get, "/api/v4/user", reply(sam()))
}

pub fn issue(iid: u32) -> Value {
    json!({
        "id": 90_000 + iid, "iid": iid, "project_id": 31, "title": "Login fails", "description": "Steps **here**", "state": "opened",
        "issue_type": "issue", "labels": ["bug", "team::web"], "assignees": [kim(), sam()], "author": kim(),
        "milestone": {"id": 61, "title": "Sprint 4"}, "created_at": "2026-05-01T08:00:00.000Z", "updated_at": CHANGED,
        "closed_at": null, "due_date": "2026-05-20", "user_notes_count": 0, "merge_requests_count": 0,
        "web_url": format!("https://git.example.org/team/apps/web/-/issues/{iid}"),
        "references": {"full": format!("team/apps/web#{iid}")},
        "time_stats": {"time_estimate": 7200, "total_time_spent": 1800}
    })
}

pub fn merge_request(iid: u32) -> Value {
    json!({
        "id": 80_000 + iid, "iid": iid, "project_id": 31, "title": "Draft: New login", "description": "Text", "state": "opened",
        "draft": false, "author": kim(), "assignees": [], "reviewers": [sam()], "source_branch": "login", "target_branch": "main",
        "created_at": "2026-05-02T08:00:00.000Z", "updated_at": CHANGED, "sha": "bbb2", "detailed_merge_status": "mergeable",
        "has_conflicts": false, "merge_when_pipeline_succeeds": false, "blocking_discussions_resolved": true,
        "references": {"full": format!("team/apps/web!{iid}")},
        "head_pipeline": {"id": 5_000_000_001_u64, "status": "success", "web_url": "https://git.example.org/team/apps/web/-/pipelines/5000000001"}
    })
}

pub fn with(mut value: Value, change: Value) -> Value {
    for (name, new) in change.as_object().unwrap() {
        value[name] = new.clone();
    }
    value
}

/// Two pushes, the newest first, as GitLab lists them.
pub fn versions() -> Value {
    json!([
        {"id": 502, "head_commit_sha": "bbb2", "base_commit_sha": "aaa0", "start_commit_sha": "aaa1", "created_at": "2026-05-03T08:00:00.000Z"},
        {"id": 501, "head_commit_sha": "bbb1", "base_commit_sha": "aaa0", "start_commit_sha": "aaa1", "created_at": "2026-05-02T08:00:00.000Z"}
    ])
}

pub fn note(id: u64, author: Value, body: &str) -> Value {
    json!({
        "id": id, "author": author, "body": body, "system": false, "resolvable": true, "resolved": false,
        "created_at": "2026-05-03T09:00:00.000Z", "updated_at": "2026-05-03T09:00:00.000Z"
    })
}

pub fn project(change: Value) -> Value {
    let plain = json!({
        "id": 31, "default_branch": "main", "merge_method": "merge", "squash_option": "default_off",
        "only_allow_merge_if_pipeline_succeeds": true, "only_allow_merge_if_all_discussions_are_resolved": false
    });
    with(plain, change)
}

pub fn write(web: &dyn Transport, change: &Write) -> Result<Receipt, WriteError> {
    dispatch::write(web, &found(), change, SystemTime::now())
}

/// The requests that change something: the method, the path below the project, and the body.
pub fn sent(fake: &Fake) -> Vec<(Method, String, Value)> {
    let seen = fake.seen.lock().unwrap();
    seen.iter()
        .filter(|r| r.method != Method::Get)
        .map(|r| {
            let body = r.body.as_deref().map_or(Value::Null, |b| serde_json::from_slice(b).unwrap_or(Value::Null));
            (r.method, r.url.strip_prefix(API).unwrap_or(&r.url).to_owned(), body)
        })
        .collect()
}

/// A transport that keeps what a connector remembers.
#[derive(Default)]
pub struct Keeping {
    pub fake: Fake,
    memo: Memo,
}

impl Keeping {
    pub fn new(fake: Fake) -> Self {
        Self { fake, memo: Memo::default() }
    }
}

impl Transport for Keeping {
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
