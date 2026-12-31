#![allow(dead_code)]
//! A GitHub that answers from a list. All names and numbers are invented.

use std::sync::Mutex;
use std::time::Duration;

use serde_json::{Value, json};
use xtstack_core::accounts::account_book::Place;
use xtstack_core::accounts::credentials::{Connection, Import, Secret};
use xtstack_core::ado_http::client::{HttpRequest, HttpResponse, Method, Transport};
use xtstack_core::ado_http::memo::Memo;
use xtstack_core::model::{PrKey, Project};

pub const ORG: &str = "github:acme/rocket";

struct Route {
    method: Method,
    /// The end of the path. With a question mark: a part of the address.
    needle: String,
    /// A part of the body, to tell the questions of GraphQL apart.
    words: String,
    replies: Vec<HttpResponse>,
}

#[derive(Default)]
pub struct Web {
    routes: Mutex<Vec<Route>>,
    pub seen: Mutex<Vec<HttpRequest>>,
    memo: Option<Memo>,
}

pub fn reply(status: u16, body: Value) -> HttpResponse {
    HttpResponse {
        status,
        content_type: "application/json".into(),
        retry_after: None,
        body: body.to_string().into_bytes(),
        too_large: false,
    }
}

pub fn raw(text: &str) -> HttpResponse {
    HttpResponse { body: text.as_bytes().to_vec(), ..reply(200, Value::Null) }
}

impl Web {
    /// With the short memory that the real transport has.
    pub fn with_memo() -> Web {
        Web { memo: Some(Memo::default()), ..Web::default() }
    }

    fn add(self, method: Method, needle: &str, words: &str, reply: HttpResponse) -> Web {
        {
            let mut routes = self.routes.lock().unwrap();
            match routes.iter_mut().find(|r| r.method == method && r.needle == needle && r.words == words) {
                Some(route) => route.replies.push(reply),
                None => routes.push(Route { method, needle: needle.into(), words: words.into(), replies: vec![reply] }),
            }
        }
        self
    }

    /// Several replies for one address come one after the other. The last one stays.
    pub fn on(self, method: Method, needle: &str, answer: HttpResponse) -> Web {
        self.add(method, needle, "", answer)
    }

    pub fn get(self, needle: &str, body: Value) -> Web {
        self.on(Method::Get, needle, reply(200, body))
    }

    /// An answer of GraphQL for the question that has these words.
    pub fn graph(self, words: &str, data: Value) -> Web {
        self.graph_reply(words, reply(200, json!({ "data": data })))
    }

    pub fn graph_reply(self, words: &str, answer: HttpResponse) -> Web {
        self.add(Method::Post, "/graphql", words, answer)
    }

    pub fn count(&self, needle: &str) -> usize {
        self.seen.lock().unwrap().iter().filter(|r| r.url.contains(needle)).count()
    }

    /// The changes that were sent: the method, the path and the body. Questions of GraphQL are not changes.
    pub fn changes(&self) -> Vec<(Method, String, Value)> {
        let seen = self.seen.lock().unwrap();
        let body = |r: &HttpRequest| r.body.as_deref().map(|b| serde_json::from_slice(b).unwrap()).unwrap_or(Value::Null);
        let question = |body: &Value| body["query"].as_str().is_some_and(|q| q.starts_with("query"));
        let path = |r: &HttpRequest| r.url.replace("https://api.github.com", "").replace("/repos/acme/rocket", "");
        seen.iter()
            .filter(|r| r.method != Method::Get)
            .map(|r| (r.method, path(r), body(r)))
            .filter(|(_, _, body)| !question(body))
            .collect()
    }
}

impl Transport for Web {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, String> {
        self.seen.lock().unwrap().push(request.clone());
        assert!(request.url.starts_with("https://api.github.com/"), "the token went to {}", request.url);
        let signed = request.headers.iter().find(|h| h.0 == "Authorization").map(|h| h.1.as_str());
        let who = match signed {
            Some("Bearer t-ana") => "ana",
            Some("Bearer t-bob") => "bob",
            _ => return Ok(reply(401, json!({"message": "Bad credentials"}))),
        };
        let path = request.url.split('?').next().unwrap();
        let words = String::from_utf8(request.body.clone().unwrap_or_default()).unwrap();
        let mut routes = self.routes.lock().unwrap();
        let fits = |r: &&mut Route| {
            let there = if r.needle.contains('?') { request.url.contains(&r.needle) } else { path.ends_with(&r.needle) };
            r.method == request.method && there && words.contains(&r.words)
        };
        match routes.iter_mut().find(fits) {
            Some(route) if route.replies.len() > 1 => match route.replies.remove(0) {
                broken if broken.status == 0 => Err("connection reset".into()),
                answer => Ok(answer),
            },
            Some(route) if route.replies[0].status == 0 => Err("connection reset".into()),
            Some(route) => Ok(route.replies[0].clone()),
            None if path.ends_with("/user") => Ok(reply(200, json!({"login": who, "name": format!("{who} of Acme")}))),
            None => Ok(reply(404, json!({"message": "Not Found"}))),
        }
    }

    fn pause(&self, _: Duration) {}

    fn memo(&self) -> Option<&Memo> {
        self.memo.as_ref()
    }
}

pub fn connection(org: &str, token: &str, account: &str) -> Connection {
    Connection {
        key: format!("github:github.com/{account}"),
        org: org.into(),
        project: org.rsplit('/').next().unwrap().into(),
        token: Secret::new(token.into()),
        account: Some(account.into()),
    }
}

pub fn found() -> Import {
    Import { connections: vec![connection(ORG, "t-ana", "ana")], problems: Vec::new(), routes: Vec::new() }
}

pub fn route(work: &str, code: &str) -> Place {
    Place { org: ORG.into(), project: "rocket".into(), work: Some(work.into()), code: Some(code.into()), confirmed: true }
}

pub fn place() -> Project {
    Project { org: ORG.into(), project: "rocket".into(), account: "ana".into() }
}

pub fn key(id: u32) -> PrKey {
    PrKey { place: place(), repo: "rocket".into(), id }
}

/// An open issue of ana. `more` replaces or adds fields.
pub fn issue(id: u32, title: &str, more: Value) -> Value {
    let mut out = json!({
        "id": 9_000_000_000_u64 + u64::from(id),
        "number": id,
        "title": title,
        "state": "open",
        "state_reason": null,
        "body": "Old **words**",
        "user": {"login": "bob"},
        "assignees": [{"login": "ana"}],
        "labels": [{"name": "bug"}, {"name": "urgent"}],
        "milestone": {"number": 3, "title": "v2"},
        "comments": 0,
        "created_at": "2026-01-02T03:04:05Z",
        "updated_at": "2026-01-05T10:00:00Z",
        "html_url": format!("https://github.com/acme/rocket/issues/{id}"),
        "repository_url": "https://api.github.com/repos/acme/rocket",
        "sub_issues_summary": {"total": 0}
    });
    merge(&mut out, more);
    out
}

pub fn merge(into: &mut Value, more: Value) {
    if let Value::Object(more) = more {
        for (name, value) in more {
            into[name] = value;
        }
    }
}

/// The second of the change in [`issue`].
pub const REV: u32 = 1_767_607_200;

pub fn comment(id: u64, by: &str, body: &str) -> Value {
    json!({
        "id": id, "body": body, "user": {"login": by},
        "created_at": "2026-01-04T08:00:00Z", "updated_at": "2026-01-05T10:00:00Z"
    })
}

fn commit(sha: &str, by: &str, when: &str) -> Value {
    json!({"commit": {
        "oid": sha, "message": "work", "committedDate": when, "authoredDate": when,
        "author": {"name": by, "email": format!("{by}@acme.test"), "user": {"login": by}}
    }})
}

/// An open pull request of bob with two commits, as GraphQL gives it.
pub fn pull(id: u32, more: Value) -> Value {
    let mut out = json!({
        "id": "PR_node", "number": id, "title": "Add wings", "isDraft": false, "state": "OPEN", "body": "Why.\r\n\r\nCloses #7",
        "createdAt": "2026-01-02T00:00:00Z", "updatedAt": "2026-01-05T00:00:00Z", "closedAt": null,
        "headRefName": "wings", "baseRefName": "main", "headRefOid": "sha2", "baseRefOid": "base0",
        "mergeable": "MERGEABLE", "mergeStateStatus": "CLEAN", "reviewDecision": null,
        "author": {"login": "bob"}, "autoMergeRequest": null,
        "headRepository": {"nameWithOwner": "acme/rocket"},
        "reviewRequests": {"nodes": [{"requestedReviewer": {"__typename": "User", "login": "ana"}}]},
        "latestOpinionatedReviews": {"nodes": [{"author": {"login": "cleo"}, "state": "APPROVED", "submittedAt": "2026-01-03T00:00:00Z"}]},
        "reviewThreads": {"nodes": [{"isResolved": false}, {"isResolved": true}]},
        "commits": {"totalCount": 2, "nodes": [commit("sha1", "bob", "2026-01-02T00:00:00Z"), commit("sha2", "bob", "2026-01-04T00:00:00Z")]},
        "timelineItems": {"filteredCount": 0},
        "closingIssuesReferences": {"nodes": [{
            "number": 7, "title": "Fly", "state": "OPEN", "stateReason": null, "issueType": null,
            "repository": {"name": "rocket", "nameWithOwner": "acme/rocket"}, "assignees": {"nodes": [{"login": "ana"}]}
        }]}
    });
    merge(&mut out, more);
    out
}

pub fn repo(more: Value) -> Value {
    let mut out = json!({
        "databaseId": 55, "mergeCommitAllowed": true, "squashMergeAllowed": true, "rebaseMergeAllowed": false,
        "deleteBranchOnMerge": false, "nameWithOwner": "acme/rocket", "defaultBranchRef": {"name": "main"}
    });
    merge(&mut out, more);
    json!({ "repository": out })
}

/// The words that only the question for one whole pull request has.
pub const NOW: &str = "closingIssuesReferences";
pub const TALK: &str = "reviewThreads(first:100,after";
pub const CHECKS: &str = "statusCheckRollup";
pub const LISTS: &str = "search(type:ISSUE";

pub fn talk() -> Value {
    let said = |id: u64, by: &str, body: &str, when: &str| json!({"fullDatabaseId": id.to_string(), "body": body, "createdAt": when, "state": "SUBMITTED", "author": {"login": by}, "path": "src/a.rs"});
    repo(json!({"pullRequest": {
        "reviewThreads": {"pageInfo": {"hasNextPage": false, "endCursor": null}, "nodes": [
            {"id": "T_open", "isResolved": false, "isOutdated": false, "path": "src/a.rs", "line": 5, "startLine": 4, "diffSide": "RIGHT",
             "comments": {"nodes": [said(4_294_967_297, "ana", "Why?", "2026-01-03T00:00:00Z"), said(4_294_967_298, "bob", "So.", "2026-01-04T00:00:00Z")]}},
            {"id": "T_done", "isResolved": true, "isOutdated": true, "path": "src/a.rs", "line": 9, "startLine": null, "diffSide": "LEFT",
             "comments": {"nodes": [said(4_294_967_300, "cleo", "Typo", "2026-01-03T00:00:00Z")]}}
        ]},
        "comments": {"nodes": [{"fullDatabaseId": "70", "body": "Nice", "createdAt": "2026-01-03T00:00:00Z", "author": {"login": "cleo"}}]},
        "reviews": {"nodes": [{"fullDatabaseId": "71", "body": "", "state": "COMMENTED", "submittedAt": "2026-01-03T12:00:00Z", "author": {"login": "ana"}}]}
    }}))
}

pub fn checks(state: &str, more: Value) -> Value {
    let mut pull = json!({
        "reviewDecision": null, "mergeStateStatus": "CLEAN",
        "commits": {"nodes": [{"commit": {"statusCheckRollup": {"contexts": {"nodes": [
            {"__typename": "CheckRun", "name": "test", "status": "COMPLETED", "conclusion": state, "isRequired": true,
             "detailsUrl": "https://github.com/acme/rocket/actions/runs/88/job/99", "checkSuite": {"workflowRun": {"workflow": {"name": "CI"}}}},
            {"__typename": "StatusContext", "context": "lint", "state": "PENDING", "isRequired": false, "targetUrl": null}
        ]}}}}]}
    });
    merge(&mut pull, more);
    repo(json!({ "pullRequest": pull }))
}

/// The answers for everything that a change of pull request 12 reads first.
pub fn with_pull(web: Web, more: Value) -> Web {
    web.graph(NOW, repo(json!({"pullRequest": pull(12, more)}))).graph(TALK, talk()).graph(CHECKS, checks("SUCCESS", json!({})))
}
