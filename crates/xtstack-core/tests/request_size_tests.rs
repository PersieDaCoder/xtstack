//! Eval: how many Azure DevOps calls, bytes and round trips the main reads cost.
//! The server is simulated: it honours `fields`, `ids` and `$expand` so the byte counts follow
//! what the client asks for. Payload sizes are assumptions, not measurements of a real organization.
//! Run with `cargo test -p xtstack-core --test request_size_tests -- --nocapture`.

mod support;

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use support::{identity, json as ok, status};
use xtstack_core::accounts::credentials::{Connection, Import, Secret};
use xtstack_core::ado_http::client::{HttpRequest, HttpResponse, Transport};
use xtstack_core::ado_http::memo::Memo;
use xtstack_core::data::read_snapshot::load_snapshot_with;
use xtstack_core::home::read_home::{HomeAsk, load_home_with};

const PROJECTS: usize = 3;
const ITEMS: u64 = 60;
const PRS: u64 = 8;
const ROUND_TRIP: Duration = Duration::from_millis(40);

#[derive(Default)]
struct Server {
    /// Revisions that moved, and items that were deleted.
    revisions: Mutex<BTreeMap<u64, u64>>,
    gone: Mutex<Vec<u64>>,
    refuse_queries: AtomicBool,
    calls: Mutex<Vec<(&'static str, u64)>>,
    bytes: AtomicU64,
    memo: Memo,
}

fn item(id: u64, rev: u64, fields: Option<&Vec<Value>>, relations: bool) -> Value {
    let all = json!({
        "System.Rev": rev,
        "System.WorkItemType": "Task", "System.Title": format!("Item {id} at revision {rev}"),
        "System.State": "Active", "System.TeamProject": "P0", "System.IterationPath": "P0\\Sprint 1",
        "System.AreaPath": "P0\\Team", "System.ChangedDate": "2026-02-01T00:00:00Z",
        "System.CreatedDate": "2026-01-01T00:00:00Z", "System.CommentCount": 0,
        "Microsoft.VSTS.Common.StateChangeDate": "2026-01-02T00:00:00Z",
        "System.AssignedTo": {"displayName": "Work", "uniqueName": "work@example.com"},
        "System.Description": format!("<div>{}</div>", "Some description text. ".repeat(100)),
        "Microsoft.VSTS.Common.AcceptanceCriteria": format!("<div>{}</div>", "Given, when, then. ".repeat(50)),
    });
    let mut kept = all.as_object().unwrap().clone();
    if let Some(fields) = fields {
        kept.retain(|name, _| fields.iter().any(|f| f.as_str() == Some(name)));
    }
    let mut out = json!({"id": id, "rev": rev, "fields": kept, "url": format!("https://dev.azure.com/contoso/_apis/wit/workItems/{id}")});
    if relations {
        out["relations"] = json!([{"rel": "ArtifactLink", "url": format!("vstfs:///Git/PullRequestId/x%2Fy%2F{}", id % PRS + 1), "attributes": {"name": "Pull Request"}}]);
    }
    out
}

fn answer(server: &Server, request: &HttpRequest) -> (&'static str, Value) {
    let url = request.url.as_str();
    let body: Value = request.body.as_deref().and_then(|b| serde_json::from_slice(b).ok()).unwrap_or(Value::Null);
    if url.contains("_apis/wit/wiql") {
        let done = body["query"].as_str().unwrap_or_default().contains("@Today");
        let ids: Vec<Value> = if done { vec![] } else { (1..=ITEMS).map(|id| json!({"id": id})).collect() };
        return ("wiql", json!({ "workItems": ids }));
    }
    if url.contains("_apis/wit/workitemsbatch") {
        let relations = body["$expand"] == "Relations";
        let (revisions, gone) = (server.revisions.lock().unwrap(), server.gone.lock().unwrap());
        let values: Vec<Value> = body["ids"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_u64)
            .map(|id| {
                if gone.contains(&id) {
                    Value::Null
                } else {
                    item(id, *revisions.get(&id).unwrap_or(&3), body["fields"].as_array(), relations)
                }
            })
            .collect();
        return (if relations { "batch-links" } else { "batch" }, json!({ "value": values }));
    }
    if url.contains("_apis/wit/workitemtypes") {
        // Real replies carry the form XML and every field rule, so they are large.
        let kind =
            |name: &str| json!({"name": name, "xmlForm": "<f/>".repeat(6000), "states": [{"name": "Active", "category": "InProgress"}]});
        let kinds = ["Task", "Bug", "User Story", "Feature", "Epic", "Issue"].map(kind).to_vec();
        return ("kinds", json!({ "value": kinds }));
    }
    if url.contains("teamsettings/iterations") {
        return ("sprint", json!({"value": []}));
    }
    if url.contains("_apis/projects") {
        return ("projects", json!({"value": (0..PROJECTS).map(|p| json!({"name": format!("P{p}")})).collect::<Vec<_>>()}));
    }
    if url.contains("/threads") {
        return ("threads", json!({"value": []}));
    }
    if url.contains("/commits") {
        return ("commits", json!({"value": [{"author": {"email": "work@example.com"}}]}));
    }
    if url.contains("/iterations") {
        return ("iterations", json!({"value": [{"id": 1, "createdDate": "2026-02-01T00:00:00Z"}]}));
    }
    if url.contains("policy/evaluations") {
        return ("policies", json!({"value": []}));
    }
    if url.contains("_apis/git/pullrequests?") {
        let mine = url.contains("creatorId") && url.contains("status=active");
        let values: Vec<Value> = if mine {
            (1..=PRS)
                .map(|id| {
                    json!({"pullRequestId": id, "title": "Change", "status": "active", "createdBy": {"id": "id-work"}, "reviewers": [],
                "repository": {"id": "repo", "name": "web", "project": {"id": "p0", "name": "P0"}},
                "lastMergeSourceCommit": {"commitId": "c1"}})
                })
                .collect()
        } else {
            vec![]
        };
        return ("prs", json!({ "value": values }));
    }
    ("other", json!({"value": []}))
}

impl Transport for Server {
    // The real transport remembers answers, so the measured one does too.
    fn memo(&self) -> Option<&Memo> {
        Some(&self.memo)
    }

    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, String> {
        std::thread::sleep(ROUND_TRIP);
        let (name, response) = if request.url.contains("_apis/connectionData") {
            ("identity", identity("id-work", "work@example.com", "Work"))
        } else {
            let (name, body) = answer(self, request);
            (name, if name == "wiql" && self.refuse_queries.load(Ordering::Relaxed) { status(401) } else { ok(body) })
        };
        self.bytes.fetch_add(response.body.len() as u64, Ordering::Relaxed);
        self.calls.lock().unwrap().push((name, response.body.len() as u64));
        Ok(response)
    }
}

impl Server {
    fn count(&self, what: &str) -> usize {
        self.calls.lock().unwrap().iter().filter(|c| c.0 == what).count()
    }

    fn measure<T>(&self, label: &str, run: impl FnOnce() -> T) -> T {
        self.calls.lock().unwrap().clear();
        self.bytes.store(0, Ordering::Relaxed);
        let start = Instant::now();
        let out = run();
        let wall = start.elapsed();
        let calls = self.calls.lock().unwrap();
        let mut by: BTreeMap<&str, (usize, u64)> = Default::default();
        for (name, bytes) in calls.iter() {
            let row = by.entry(name).or_default();
            *row = (row.0 + 1, row.1 + bytes);
        }
        println!(
            "{label:<24} calls={:<3} bytes={:<9} wall={:>4}ms {by:?}",
            calls.len(),
            self.bytes.load(Ordering::Relaxed),
            wall.as_millis()
        );
        out
    }
}

fn found() -> Import {
    let connection =
        Connection { org: "contoso".into(), project: "P0".into(), key: "k".into(), token: Secret::new("t".into()), account: None };
    Import { connections: vec![connection], ..Import::default() }
}

#[test]
fn footprint_of_the_main_reads() {
    let server = Server::default();
    let ask = HomeAsk { deep: true, since: "2026-02-01T00:00:00Z".into(), ..HomeAsk::default() };
    let first = server.measure("home first load", || load_home_with(&server, found(), &ask));
    assert_eq!(first.data.problems, Vec::<String>::new());
    assert_eq!((first.data.items.len() as u64, first.data.prs.len() as u64), (ITEMS, PRS));
    let again = HomeAsk { deep: false, before: Some(Box::new(first.data.clone())), ..ask.clone() };
    let lists = server.measure("home lists poll (2 min)", || load_home_with(&server, found(), &again));
    assert_eq!(lists.data.items, first.data.items);
    let deep = HomeAsk { deep: true, before: Some(Box::new(lists.data)), ..ask };
    let deep = server.measure("home deep poll (5 min)", || load_home_with(&server, found(), &deep));
    assert_eq!(deep.data.items, first.data.items);
    server.measure("snapshot", || load_snapshot_with(&server, found()));
    server.measure("snapshot again", || load_snapshot_with(&server, found()));
}

#[test]
fn a_moved_revision_is_read_again_and_a_deleted_item_leaves() {
    let server = Server::default();
    let ask = HomeAsk { deep: false, ..HomeAsk::default() };
    let titles = |id: u32| {
        let data = load_home_with(&server, found(), &ask).data;
        data.items.iter().find(|i| i.item.id == id).map(|i| i.item.title.clone())
    };
    assert_eq!(titles(1).as_deref(), Some("Item 1 at revision 3"));
    server.revisions.lock().unwrap().insert(1, 4);
    server.gone.lock().unwrap().push(2);
    server.calls.lock().unwrap().clear();
    assert_eq!(titles(1).as_deref(), Some("Item 1 at revision 4"));
    // One revision check, then one full read of the item that moved.
    assert_eq!((server.count("batch"), server.count("batch-links")), (2, 1));
    assert_eq!(titles(2), None);
    assert_eq!(titles(3).as_deref(), Some("Item 3 at revision 3"));
}

#[test]
fn a_refused_pat_is_asked_who_it_is_again() {
    let server = Server::default();
    load_snapshot_with(&server, found());
    server.calls.lock().unwrap().clear();
    server.refuse_queries.store(true, Ordering::Relaxed);
    load_snapshot_with(&server, found());
    assert_eq!(server.count("identity"), 0);
    server.refuse_queries.store(false, Ordering::Relaxed);
    server.calls.lock().unwrap().clear();
    load_snapshot_with(&server, found());
    assert_eq!(server.count("identity"), 1);
}
