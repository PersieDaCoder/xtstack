//! A pretend Azure DevOps organization that answers like the real one and counts what it sends.

#![allow(dead_code)]

use std::sync::Mutex;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::time::Duration;

use serde_json::{Value, json};
use xtstack_core::accounts::account_book::Place;
use xtstack_core::accounts::credentials::{Connection, Import, Secret};
use xtstack_core::ado_http::client::{HttpRequest, HttpResponse, Method, Transport};
use xtstack_core::ado_http::read_helpers::Limits;
use xtstack_core::data::read_snapshot::load_snapshot_with;
use xtstack_core::home::read_home::{HomeAsk, load_home_with};
use xtstack_core::model::ItemRef;
use xtstack_core::pull_requests::read_pr_files::load_pr_detail_with;
use xtstack_core::work_items::read_item::load_item_detail_with;

pub const PROJECTS: [&str; 2] = ["Alpha", "Beta"];
pub const ITEMS: u64 = 100;
const PRS: u64 = 10;

pub static CLOCK: AtomicI64 = AtomicI64::new(1_700_000_000_000);

pub fn clock() -> i64 {
    CLOCK.load(Ordering::SeqCst)
}

pub fn later(minutes: i64) {
    CLOCK.fetch_add(minutes * 60_000, Ordering::SeqCst);
}

#[derive(Default)]
pub struct Ado {
    pub delay: Duration,
    /// (item, title) in the order of saving; the watermark is how many of them were seen.
    pub changes: Mutex<Vec<(u64, String)>>,
    pub seen: Mutex<Vec<(Method, String)>>,
    pub bytes: AtomicU64,
    /// The status the reporting revisions answer with instead of data.
    pub no_revisions: Mutex<Option<u16>>,
}

fn param<'a>(url: &'a str, name: &str) -> Option<&'a str> {
    url.split(['?', '&']).find_map(|part| part.strip_prefix(name)?.strip_prefix('='))
}

fn project_of(id: u64) -> &'static str {
    PROJECTS[(id % 2) as usize]
}

fn pr(id: u64) -> Value {
    json!({
        "pullRequestId": id, "status": "active", "title": format!("Change {id}"), "isDraft": false, "mergeStatus": "succeeded",
        "creationDate": "2026-03-01T00:00:00Z", "createdBy": {"id": "id-other", "displayName": "Other"},
        "reviewers": [{"id": "id-code", "vote": 0, "isRequired": true}],
        "lastMergeSourceCommit": {"commitId": format!("head{id}")},
        "sourceRefName": "refs/heads/f", "targetRefName": "refs/heads/develop",
        "repository": {"id": "repo-1", "name": "web", "project": {"id": "proj-1", "name": project_of(id)}}
    })
}

impl Ado {
    pub fn title(&self, id: u64) -> String {
        let changes = self.changes.lock().unwrap();
        changes.iter().rev().find(|c| c.0 == id).map_or_else(|| format!("Item {id}"), |c| c.1.clone())
    }

    pub fn save(&self, id: u64, title: &str) {
        self.changes.lock().unwrap().push((id, title.into()));
    }

    fn item(&self, id: u64, fields: Option<&Vec<Value>>) -> Value {
        let rev = 1 + self.changes.lock().unwrap().iter().filter(|c| c.0 == id).count();
        let all = json!({
            "System.WorkItemType": "Task", "System.Title": self.title(id), "System.State": "Active",
            "System.TeamProject": project_of(id), "System.IterationPath": project_of(id), "System.AreaPath": project_of(id),
            "System.ChangedDate": "2026-03-01T00:00:00Z", "System.CommentCount": 0,
            "System.AssignedTo": {"displayName": "Work", "uniqueName": "work@example.com"},
            "System.Description": "<p>words about the work</p>".repeat(80),
            "Microsoft.VSTS.Common.AcceptanceCriteria": "<li>it works</li>".repeat(40),
        });
        match fields {
            None => json!({"id": id, "rev": rev, "fields": all}),
            Some(wanted) => {
                let kept: serde_json::Map<String, Value> =
                    wanted.iter().filter_map(|f| Some((f.as_str()?.to_string(), all.get(f.as_str()?)?.clone()))).collect();
                json!({"id": id, "rev": rev, "fields": kept})
            }
        }
    }

    fn answer(&self, request: &HttpRequest) -> Option<Value> {
        let url = request.url.as_str();
        let path = url.split('?').next().unwrap_or(url);
        let body: Value = request.body.as_deref().and_then(|b| serde_json::from_slice(b).ok()).unwrap_or_default();
        let project = PROJECTS.iter().copied().find(|p| path.contains(&format!("/{p}/")));
        let ids = || (1..=ITEMS).filter(|id| project.is_none_or(|p| project_of(*id) == p));
        if path.ends_with("/connectionData") {
            let auth = request.headers.iter().find(|h| h.0 == "Authorization").map_or("", |h| h.1.as_str());
            let who = if auth == basic("tok-code") { "code" } else { "work" };
            return Some(json!({"authenticatedUser": {
                "id": format!("id-{who}"), "providerDisplayName": who,
                "properties": {"Account": {"$value": format!("{who}@example.com")}}
            }}));
        }
        if path.ends_with("/reporting/workitemrevisions") {
            let changes = self.changes.lock().unwrap();
            let from = param(url, "continuationToken").and_then(|t| t.parse().ok()).unwrap_or(changes.len());
            let values: Vec<Value> =
                changes[from..].iter().filter(|c| Some(project_of(c.0)) == project).map(|c| json!({"id": c.0})).collect();
            return Some(json!({"values": values, "continuationToken": changes.len().to_string(), "isLastBatch": true}));
        }
        if path.ends_with("/wiql") {
            let done = body["query"].as_str()?.contains("StateChangeDate");
            let found: Vec<Value> = ids().filter(|_| !done).map(|id| json!({"id": id})).collect();
            return Some(json!({"workItems": found}));
        }
        if path.ends_with("/workitemsbatch") {
            let fields = body["fields"].as_array();
            let value: Vec<Value> = body["ids"].as_array()?.iter().filter_map(Value::as_u64).map(|id| self.item(id, fields)).collect();
            return Some(json!({"value": value}));
        }
        if path.ends_with("/workitemtypes") {
            return Some(json!({"value": [{"name": "Task", "states": [{"name": "Active", "category": "InProgress"}]}]}));
        }
        if url.contains("timeframe=current") {
            return Some(json!({"value": [{"id": "s", "name": "S1", "path": "Alpha\\S1", "attributes": {}}]}));
        }
        if path.ends_with("/pullrequests") {
            let mine = url.contains("reviewerId=id-code") && url.contains("status=active") && param(url, "$skip") == Some("0");
            let found: Vec<Value> = (1..=PRS).filter(|id| mine && project.is_none_or(|p| project_of(*id) == p)).map(pr).collect();
            return Some(json!({"value": found}));
        }
        if path.ends_with("/threads") {
            return Some(json!({"value": [{"id": 1, "status": "active", "comments": [
                {"id": 1, "commentType": "text", "content": "please look", "author": {"id": "id-other"}}]}]}));
        }
        if path.ends_with("/commits") {
            return Some(json!({"value": [{"commitId": "c", "author": {"email": "other@example.com"}}]}));
        }
        if path.ends_with("/policy/evaluations") {
            return Some(json!({"value": []}));
        }
        if path.ends_with("/iterations") {
            return Some(json!({"value": [{"id": 1, "createdDate": "2026-03-01T00:00:00Z"}]}));
        }
        if path.ends_with("/changes") {
            let entry = |n: u64| json!({"changeType": "edit", "item": {"path": format!("/src/{n}.rs"), "objectId": format!("{n:040x}"), "originalObjectId": format!("{:040x}", n + 100)}});
            return Some(json!({"changeEntries": (1..=10).map(entry).collect::<Vec<_>>()}));
        }
        if path.contains("/blobs/") {
            return Some(Value::String("fn main() {}\n".repeat(600)));
        }
        if path.ends_with("/comments") {
            return Some(json!({"comments": []}));
        }
        if path.ends_with("/updates") {
            return Some(json!({"value": []}));
        }
        let id = path.rsplit_once("/_apis/wit/workitems/")?.1.parse().ok()?;
        Some(self.item(id, None))
    }

    pub fn count(&self) -> usize {
        self.seen.lock().unwrap().len()
    }

    pub fn since(&self, from: usize) -> Vec<String> {
        self.seen.lock().unwrap()[from..].iter().map(|s| s.1.clone()).collect()
    }
}

pub fn basic(token: &str) -> String {
    use base64::Engine;
    format!("Basic {}", base64::engine::general_purpose::STANDARD.encode(format!(":{token}")))
}

impl Transport for Ado {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, String> {
        self.seen.lock().unwrap().push((request.method, request.url.clone()));
        std::thread::sleep(self.delay);
        let reply = |status: u16, body: Vec<u8>| HttpResponse {
            status,
            content_type: "application/json".into(),
            retry_after: None,
            body,
            too_large: false,
        };
        if request.url.contains("workitemrevisions")
            && let Some(status) = *self.no_revisions.lock().unwrap()
        {
            return Ok(reply(status, b"{}".to_vec()));
        }
        let body = match self.answer(request) {
            Some(Value::String(file)) => file.into_bytes(),
            Some(value) => value.to_string().into_bytes(),
            None => return Ok(reply(404, b"{}".to_vec())),
        };
        self.bytes.fetch_add(body.len() as u64, Ordering::SeqCst);
        Ok(reply(200, body))
    }
}

pub fn found() -> Import {
    let mut found = Import::default();
    for (key, token) in [("work", "tok-work"), ("code", "tok-code")] {
        for project in PROJECTS {
            found.connections.push(Connection {
                key: key.into(),
                org: "contoso".into(),
                project: project.into(),
                token: Secret::new(token.into()),
                account: None,
            });
        }
    }
    found.routes = PROJECTS
        .map(|p| Place {
            org: "contoso".into(),
            project: p.into(),
            work: Some("work@example.com".into()),
            code: Some("code@example.com".into()),
            confirmed: true,
        })
        .into();
    found
}

pub struct Cost {
    pub action: &'static str,
    pub requests: usize,
    pub bytes: u64,
    pub ms: u128,
}

fn measure(ado: &Ado, action: &'static str, run: impl FnOnce()) -> Cost {
    let (requests, bytes, started) = (ado.count(), ado.bytes.load(Ordering::SeqCst), std::time::Instant::now());
    run();
    Cost { action, requests: ado.count() - requests, bytes: ado.bytes.load(Ordering::SeqCst) - bytes, ms: started.elapsed().as_millis() }
}

/// What the desktop app does in its first minutes.
pub fn day(web: &dyn Transport, ado: &Ado) -> Vec<Cost> {
    let mut costs = Vec::new();
    let ask = HomeAsk { since: "2026-03-10T00:00:00Z".into(), deep: true, ..HomeAsk::default() };
    let mut home = None;
    costs.push(measure(ado, "start: snapshot", || drop(load_snapshot_with(web, found()))));
    costs.push(measure(ado, "start: home deep", || home = Some(load_home_with(web, found(), &ask).data)));
    later(2);
    let quick = HomeAsk { deep: false, before: home.clone().map(Box::new), ..ask.clone() };
    costs.push(measure(ado, "home quick (every 2 min)", || home = Some(load_home_with(web, found(), &quick).data)));
    later(3);
    let deep = HomeAsk { before: home.clone().map(Box::new), ..ask };
    costs.push(measure(ado, "home deep (every 5 min)", || drop(load_home_with(web, found(), &deep))));
    costs.push(measure(ado, "refresh: nothing changed", || drop(load_snapshot_with(web, found()))));
    ado.save(7, "Renamed");
    costs.push(measure(ado, "refresh: 1 item changed", || drop(load_snapshot_with(web, found()))));
    let wanted = ItemRef {
        org: "contoso".into(),
        project: "Alpha".into(),
        account: "work@example.com".into(),
        id: 8,
        kind: String::new(),
        title: String::new(),
        state: String::new(),
        assigned_to: String::new(),
        remaining: None,
    };
    costs.push(measure(ado, "open a work item", || drop(load_item_detail_with(web, found(), &wanted))));
    let prs = load_snapshot_with(web, found()).0.pull_requests;
    costs.push(measure(ado, "open a pull request", || drop(load_pr_detail_with(web, found(), &prs[0], Limits::default()))));
    costs.push(measure(ado, "open it again", || drop(load_pr_detail_with(web, found(), &prs[0], Limits::default()))));
    costs
}

pub fn table(name: &str, costs: &[Cost]) {
    println!("\n== {name}");
    for c in costs {
        println!("{:<28} {:>4} requests {:>10} bytes {:>6} ms", c.action, c.requests, c.bytes, c.ms);
    }
}
