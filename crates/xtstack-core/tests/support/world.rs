//! An invented Azure DevOps with a realistic shape, and the user actions that are measured.
//! Payload sizes are made up: compare bytes with each other, not with a real organization.
#![allow(dead_code)]

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use serde_json::{Value, json};
use url::Url;
use xtstack_core::accounts::account_book::Place;
use xtstack_core::accounts::check_access;
use xtstack_core::accounts::credentials::{Connection, Import, Secret};
use xtstack_core::ado_http::client::{HttpRequest, HttpResponse, Method, Transport};
use xtstack_core::ado_http::read_helpers::Limits;
use xtstack_core::ado_http::reuse::Reuse;
use xtstack_core::data::read_dispatch::{Read, Request};
use xtstack_core::data::write_dispatch::{Write, write_with};
use xtstack_core::data::write_edits::{FieldEdit, ItemPatch, Spot, field};
use xtstack_core::data::{read_dispatch, read_snapshot};
use xtstack_core::home::home_data::HomeData;
use xtstack_core::home::home_schedule::{Due, Pace};
use xtstack_core::home::read_home;
use xtstack_core::home::read_home::HomeAsk;
use xtstack_core::model::*;
use xtstack_core::pull_requests::read_pr_files;
use xtstack_core::sprint::read_sprints;
use xtstack_core::work_items::read_item;
use xtstack_core::work_items::search_items::Link;

use super::meter::{Meter, Stats};

/// Two organizations, one PAT each, three projects.
pub const PLACES: [(&str, &str, u64); 3] = [("contoso", "Alpha", 1), ("contoso", "Beta", 2), ("fabrikam", "Gamma", 3)];
/// Open work items assigned to the user in each project.
pub const ITEMS: u64 = 30;
/// Open pull requests in each project. Every third one is the user's own.
pub const PRS: [u64; 3] = [6, 3, 3];
pub const FILES: u64 = 10;
const ME: &str = "me@example.com";
const TODAY: &str = "2026-03-10T00:00:00Z";

pub fn found() -> Import {
    let connection = |(org, project, _): &(&str, &str, u64)| Connection {
        key: (*org).into(),
        org: (*org).into(),
        project: (*project).into(),
        token: Secret::new(format!("tok-{org}")),
        account: Some(ME.into()),
    };
    let route = |(org, project, _): &(&str, &str, u64)| Place {
        org: (*org).into(),
        project: (*project).into(),
        work: Some(ME.into()),
        code: Some(ME.into()),
        confirmed: true,
    };
    Import { connections: PLACES.iter().map(connection).collect(), routes: PLACES.iter().map(route).collect(), problems: Vec::new() }
}

fn ok(body: Value) -> HttpResponse {
    HttpResponse {
        status: 200,
        content_type: "application/json".into(),
        retry_after: None,
        body: body.to_string().into_bytes(),
        too_large: false,
    }
}

fn all(values: Vec<Value>) -> HttpResponse {
    ok(json!({"count": values.len(), "value": values}))
}

fn person(id: &str) -> Value {
    json!({"id": id, "displayName": format!("Person {id}"), "uniqueName": if id.starts_with("me-") { ME.to_owned() } else { format!("{id}@example.com") },
        "url": format!("https://spsprodweu1.vssps.visualstudio.com/_apis/Identities/{id}")})
}

fn project_of(id: u64) -> &'static str {
    PLACES.iter().find(|p| p.2 == id / 1000).map_or("Alpha", |p| p.1)
}

fn item(org: &str, id: u64, relations: bool) -> Value {
    let project = project_of(id);
    let text = "<p>As a user I want the list to load fast so that I can start work.</p>".repeat(6);
    let mut value = json!({"id": id, "rev": 3, "fields": {
        "System.WorkItemType": "Task", "System.Title": format!("Work item {id}: make the screen faster"), "System.State": "Active",
        "System.TeamProject": project, "System.IterationPath": format!("{project}\\Sprint 1"), "System.AreaPath": project,
        "System.AssignedTo": person(&format!("me-{org}")), "System.Tags": "speed; api", "Microsoft.VSTS.Common.Priority": 2,
        "System.CreatedDate": "2026-02-01T00:00:00Z", "System.ChangedDate": "2026-03-09T00:00:00Z", "System.CommentCount": 2,
        "System.Description": text, "Microsoft.VSTS.Common.AcceptanceCriteria": text,
        "Microsoft.VSTS.Scheduling.RemainingWork": 3.0, "Microsoft.VSTS.Scheduling.OriginalEstimate": 5.0},
        "url": format!("https://dev.azure.com/{org}/_apis/wit/workItems/{id}")});
    if relations {
        let link = |rel: &str, to: u64| json!({"rel": rel, "url": format!("https://dev.azure.com/{org}/_apis/wit/workItems/{to}"), "attributes": {"name": "Link"}});
        let pull = json!({"rel": "ArtifactLink", "url": format!("vstfs:///Git/PullRequestId/p%2Fr%2F{}", id / 1000 * 100 + 1), "attributes": {"name": "Pull Request"}});
        let base = id / 1000 * 1000;
        let mut links = vec![pull];
        links.push(link("System.LinkTypes.Hierarchy-Reverse", base + 900));
        links.extend((0..4).map(|n| link("System.LinkTypes.Hierarchy-Forward", base + 910 + n)));
        value["relations"] = Value::Array(links);
    }
    value
}

fn mine(id: u64) -> bool {
    id.is_multiple_of(3)
}

fn pull(org: &str, id: u64, status: &str) -> Value {
    let project = project_of(id / 100 * 1000);
    let me = format!("me-{org}");
    let creator = if mine(id) { me.clone() } else { "other".into() };
    let mut reviewers = vec![json!({"id": "third", "displayName": "Third", "vote": 10})];
    if !mine(id) {
        reviewers.push(json!({"id": me, "displayName": "Me", "vote": 0, "isRequired": true}));
    }
    json!({"pullRequestId": id, "status": status, "title": format!("Pull request {id}"), "description": "What changed and why. ".repeat(20),
        "createdBy": person(&creator), "reviewers": reviewers, "sourceRefName": "refs/heads/feature/x", "targetRefName": "refs/heads/develop",
        "creationDate": "2026-03-01T00:00:00Z", "closedDate": "2026-03-10T01:00:00Z", "isDraft": false, "mergeStatus": "succeeded",
        "lastMergeSourceCommit": {"commitId": format!("{id:040x}")},
        "repository": {"id": format!("repo-{project}"), "name": "web", "project": {"id": format!("proj-{project}"), "name": project}}})
}

fn pulls_of(project: &str) -> Vec<u64> {
    let at = PLACES.iter().position(|p| p.1 == project).unwrap_or_default();
    (1..=PRS[at]).map(|n| PLACES[at].2 * 100 + n).collect()
}

fn thread(id: u64) -> Value {
    let comment = |n: u64| json!({"id": n, "parentCommentId": n - 1, "author": person("other"), "content": "Please look at this line again.", "commentType": "text", "publishedDate": "2026-03-09T00:00:00Z"});
    json!({"id": id, "status": "active", "lastUpdatedDate": "2026-03-09T00:00:00Z", "isDeleted": false,
        "threadContext": {"filePath": format!("/src/file{id}.ts"), "rightFileStart": {"line": 3, "offset": 1}, "rightFileEnd": {"line": 3, "offset": 9}},
        "comments": [comment(1), comment(2), comment(3)]})
}

fn sha(n: u64) -> String {
    format!("{:040x}", 0xabc000 + n)
}

/// The server. Anything it does not know is a 404, and the eval test fails on it.
#[derive(Default)]
pub struct World;

impl Transport for World {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, String> {
        Ok(answer(request).unwrap_or(HttpResponse { status: 404, ..ok(json!({})) }))
    }
}

fn answer(request: &HttpRequest) -> Option<HttpResponse> {
    let url = Url::parse(&request.url).ok()?;
    let parts: Vec<String> = url.path_segments()?.map(|p| p.replace("%20", " ")).collect();
    let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
    if url.host_str()? == "api.github.com" {
        return Some(ok(
            json!({"tag_name": "v0.1.0", "name": "XTStack 0.1.0", "html_url": "https://github.com/PersieDaCoder/xtstack/releases/tag/v0.1.0"}),
        ));
    }
    let org = *parts.first()?;
    let at = parts.iter().position(|p| *p == "_apis")?;
    let project = if at > 1 { parts[1] } else { "" };
    let rest = &parts[at + 1..];
    let asked = |name: &str| url.query_pairs().find(|q| q.0 == name).map(|q| q.1.into_owned());
    let body: Value = request.body.as_deref().and_then(|b| serde_json::from_slice(b).ok()).unwrap_or_default();
    let number = |text: &str| text.parse::<u64>().ok();
    let base = PLACES.iter().find(|p| p.0 == org && (project.is_empty() || p.1 == project)).map_or(1, |p| p.2) * 1000;
    let sprint = json!({"id": "sprint-1", "name": "Sprint 1", "path": format!("{project}\\Sprint 1"), "attributes": {"startDate": "2026-03-02T00:00:00Z", "finishDate": "2026-03-13T00:00:00Z"}});
    let states = json!([{"name": "New", "category": "Proposed"}, {"name": "Active", "category": "InProgress"}, {"name": "Closed", "category": "Completed"}]);
    let kind = json!({"name": "Task", "states": states, "transitions": {"Active": [{"to": "Closed"}]}, "fieldInstances": [{"referenceName": "System.Title", "name": "Title"}]});
    Some(match (request.method, rest) {
        (Method::Get, ["connectionData"]) => ok(json!({"authenticatedUser": {"id": format!("me-{org}"), "providerDisplayName": "Me", "properties": {"Account": {"$value": ME}}}})),
        (Method::Get, ["projects"]) => all(PLACES.iter().filter(|p| p.0 == org).map(|p| json!({"name": p.1})).collect()),
        (Method::Get, ["projects", _, "teams"]) => all(vec![json!({"id": "team-1", "name": "Team"})]),
        (Method::Get, ["projects", _, "teams", _, "members"]) => all((0..8).map(|n| json!({"identity": person(&format!("p{n}"))})).collect()),
        (Method::Get, ["identities"]) => all(vec![json!({"id": "p1", "providerDisplayName": "Pat", "properties": {"Account": {"$value": "p1@example.com"}}})]),
        (Method::Post, ["wit", "wiql"]) => {
            let query = body["query"].as_str().unwrap_or_default();
            let count = if query.contains("StateChangeDate") { 3 } else { ITEMS };
            ok(json!({"workItems": (1..=count).map(|n| json!({"id": base + n, "url": "u"})).collect::<Vec<_>>()}))
        }
        (Method::Post, ["wit", "workitemsbatch"]) => {
            let relations = body["$expand"] == "Relations";
            all(body["ids"].as_array()?.iter().filter_map(Value::as_u64).map(|id| item(org, id, relations)).collect())
        }
        (Method::Get, ["wit", "workitems" | "workItems", id]) => ok(item(org, number(id)?, true)),
        (Method::Patch, ["wit", "workitems" | "workItems", id]) => {
            let mut saved = item(org, number(id)?, true);
            saved["rev"] = json!(4);
            saved["fields"]["System.Title"] = json!("New title");
            ok(saved)
        }
        (Method::Get, ["wit", "workItems", _, "comments"]) => ok(json!({"comments": (1..=8).map(|n| json!({"id": n, "version": 1, "text": "<p>Done and tested.</p>", "createdBy": person("other"), "createdDate": "2026-03-09T00:00:00Z"})).collect::<Vec<_>>()})),
        (Method::Post, ["wit", "workItems" | "workitems", _, "comments"]) => ok(json!({"id": 9, "version": 1, "text": "<p>hi</p>", "createdBy": person(&format!("me-{org}")), "createdDate": "2026-03-10T00:00:00Z"})),
        (Method::Get, ["wit", "workItems", _, "updates"]) => all((1..=25).map(|n| json!({"id": n, "revisedBy": person("other"), "fields": {"System.State": {"oldValue": "New", "newValue": "Active"}, "System.ChangedDate": {"newValue": "2026-03-09T00:00:00Z"}}})).collect()),
        (Method::Get, ["wit", "workitemtypes"]) => all(["Task", "Bug", "User Story", "Feature"].iter().map(|n| { let mut k = kind.clone(); k["name"] = json!(n); k }).collect()),
        (Method::Get, ["wit", "workitemtypes", _]) => ok(kind),
        (Method::Get, ["wit", "workitemtypes", _, "fields"]) => all(vec![json!({"referenceName": "System.Title", "name": "Title", "alwaysRequired": true})]),
        (Method::Get, ["wit", "classificationnodes", _]) => ok(json!({"name": project, "children": [{"identifier": "n1", "name": "Sprint 1"}]})),
        (Method::Get, ["wit", "tags"]) => all(vec![json!({"name": "speed"})]),
        (Method::Get, ["wit", "queries"]) => all(vec![json!({"id": "f1", "name": "My Queries", "isFolder": true, "hasChildren": true, "children": [{"id": "q1", "name": "Mine", "wiql": "SELECT [System.Id] FROM WorkItems"}]})]),
        (Method::Get, ["work", "teamsettings", "iterations"]) => all(vec![sprint]),
        (Method::Get, ["work", "teamsettings", "iterations", _, "workitems"]) => ok(json!({"workItemRelations": (1..=ITEMS).map(|n| json!({"source": null, "target": {"id": base + n}})).collect::<Vec<_>>()})),
        (Method::Get, ["work", "boards"]) => all(vec![json!({"id": "b1", "name": "Stories"})]),
        (Method::Get, ["work", "boards", _]) => ok(json!({"name": "Stories", "columns": [{"name": "Doing", "itemLimit": 5, "stateMappings": {"Task": "Active"}}]})),
        (Method::Get, ["git", "pullrequests"]) => {
            let status = asked("searchCriteria.status").unwrap_or_default();
            let authored = asked("searchCriteria.creatorId").is_some();
            let ids = if status == "completed" { vec![base / 10 + 91, base / 10 + 92] } else { pulls_of(project).into_iter().filter(|id| mine(*id) == authored).collect() };
            all(ids.into_iter().map(|id| pull(org, id, &status)).collect())
        }
        (Method::Get, ["git", "pullrequests", id]) => ok(pull(org, number(id)?, "active")),
        (Method::Get, ["git", "repositories"]) => all(vec![json!({"id": format!("repo-{project}"), "name": "web", "project": {"id": format!("proj-{project}")}, "defaultBranch": "refs/heads/develop"})]),
        (Method::Get, ["git", "repositories", _, "refs"]) => all((0..20).map(|n| json!({"name": format!("refs/heads/b{n}"), "objectId": sha(n)})).collect()),
        (Method::Get, ["git", "repositories", _, "blobs", id]) => HttpResponse { content_type: "application/octet-stream".into(), body: format!("// {id}\n{}", "const value = compute(input);\n".repeat(140)).into_bytes(), ..ok(json!({})) },
        (Method::Get, ["git", "repositories", _, "pullRequests", _, "iterations"]) => all((1..=3).map(|n| json!({"id": n, "author": person("other"), "createdDate": "2026-03-09T00:00:00Z", "sourceRefCommit": {"commitId": sha(n)}})).collect()),
        (Method::Get, ["git", "repositories", _, "pullRequests", _, "iterations", _, "changes"]) => ok(json!({"changeEntries": (0..FILES).map(|n| json!({"changeType": "edit", "item": {"path": format!("/src/file{n}.ts"), "objectId": sha(100 + n), "originalObjectId": sha(200 + n), "gitObjectType": "blob"}})).collect::<Vec<_>>()})),
        (Method::Get, ["git", "repositories", _, "pullRequests", _, "threads"]) => all((1..=5).map(thread).collect()),
        (Method::Get, ["git", "repositories", _, "pullRequests", id, "commits"]) => {
            let email = if mine(number(id)?) { ME } else { "other@example.com" };
            all((1..=8).map(|n| json!({"commitId": sha(n), "author": {"name": "A", "email": email, "date": "2026-03-09T00:00:00Z"}, "comment": "Change the reader"})).collect())
        }
        (Method::Get, ["git", "repositories", _, "pullRequests", _, "statuses"]) => all(vec![json!({"id": 1, "state": "succeeded", "context": {"genre": "ci", "name": "sonar"}, "targetUrl": "https://example.com/r"})]),
        (Method::Get, ["git", "repositories", _, "pullRequests", _, "workitems"]) => all(vec![json!({"id": (base + 1).to_string()})]),
        (Method::Put, ["git", "repositories", _, "pullRequests", _, "reviewers", who]) => ok(json!({"id": who, "vote": 10})),
        (Method::Get, ["git", "policy", "configurations"]) => all(Vec::new()),
        (Method::Get, ["policy", "evaluations"]) => all((1..=3).map(|n| json!({"evaluationId": format!("e{n}"), "status": "approved", "context": {"buildId": n}, "configuration": {"isEnabled": true, "isBlocking": true, "type": {"id": "t", "displayName": "Build"}, "settings": {}}})).collect()),
        (Method::Get, ["build", "builds"]) => all((1..=5).map(|n| json!({"id": n, "buildNumber": "1.0", "status": "completed", "result": "succeeded", "definition": {"name": "ci"}, "finishTime": "2026-03-09T00:00:00Z"})).collect()),
        (Method::Get, ["build", "definitions"]) => all(vec![json!({"id": 1})]),
        _ => return None,
    })
}

fn place(project: &str) -> Project {
    let org = PLACES.iter().find(|p| p.1 == project).map_or("contoso", |p| p.0);
    Project { org: org.into(), project: project.into(), account: ME.into() }
}

fn ask(deep: bool, before: Option<&HomeData>) -> HomeAsk {
    HomeAsk { since: TODAY.into(), deep, before: before.cloned().map(Box::new), ..HomeAsk::default() }
}

fn item_ref(id: u32) -> ItemRef {
    ItemRef {
        org: "contoso".into(),
        project: "Alpha".into(),
        account: ME.into(),
        id,
        kind: "Task".into(),
        title: String::new(),
        state: "Active".into(),
        assigned_to: String::new(),
        remaining: None,
    }
}

/// The app's transport over the meter, or the meter alone to see what the reads ask for.
pub enum Rig {
    Direct(Meter<World>),
    Reused(Box<Reuse<Meter<World>>>, Arc<AtomicU64>),
}

impl Rig {
    pub fn new(delay: Duration, reuse: bool) -> Rig {
        let meter = Meter::new(World, delay);
        if !reuse {
            return Rig::Direct(meter);
        }
        let seconds = Arc::new(AtomicU64::new(0));
        let clock = seconds.clone();
        Rig::Reused(Box::new(Reuse::with_clock(meter, move || Duration::from_secs(clock.load(Ordering::SeqCst)))), seconds)
    }

    pub fn meter(&self) -> &Meter<World> {
        match self {
            Rig::Direct(meter) => meter,
            Rig::Reused(reuse, _) => reuse.inner(),
        }
    }

    pub fn transport(&self) -> &dyn Transport {
        match self {
            Rig::Direct(meter) => meter,
            Rig::Reused(reuse, _) => reuse.as_ref(),
        }
    }

    pub fn at(&self, second: u64) {
        if let Rig::Reused(_, clock) = self {
            clock.store(second, Ordering::SeqCst);
        }
    }

    pub fn now(&self) -> u64 {
        match self {
            Rig::Direct(_) => 0,
            Rig::Reused(_, clock) => clock.load(Ordering::SeqCst),
        }
    }

    pub fn measure<R>(&self, action: impl FnOnce(&dyn Transport) -> R) -> (Stats, R) {
        self.meter().measure(|_| action(self.transport()))
    }
}

/// What the deep tick starts: Home and the snapshot, side by side.
fn home_and_snapshot(m: &dyn Transport, before: Option<&HomeData>) -> (HomeData, Snapshot) {
    std::thread::scope(|scope| {
        let home = scope.spawn(|| read_home::load_home_with(m, found(), &ask(true, before)).data);
        let snapshot = read_snapshot::load_snapshot_with(m, found()).0;
        (home.join().expect("home"), snapshot)
    })
}

fn read(meter: &dyn Transport, what: Read) {
    read_dispatch::read_with(meter, found(), &what).unwrap_or_else(|e| panic!("{what:?}: {e}"));
}

fn screen(meter: &dyn Transport, request: Request) {
    read_dispatch::answer_with(meter, found(), &request).unwrap_or_else(|e| panic!("{request:?}: {e}"));
}

fn send(meter: &dyn Transport, write: Write) {
    // `Desk::write` does this before every write.
    meter.forget();
    write_with(meter, &found(), &write, SystemTime::now()).unwrap_or_else(|e| panic!("{e}"));
}

pub struct Measured {
    pub name: &'static str,
    pub stats: Stats,
}

/// Every user action, in the order of one session, 30 seconds apart. With `reuse`, the replies
/// that the app would still hold are used, as in the running app.
pub fn actions(delay: Duration, reuse: bool) -> Vec<Measured> {
    let rig = Rig::new(delay, reuse);
    let mut out = Vec::new();
    macro_rules! action {
        ($name:literal, $body:expr) => {{
            rig.at(rig.now() + 30);
            let (stats, result) = rig.measure($body);
            out.push(Measured { name: $name, stats });
            result
        }};
    }

    // What App::tick and Hub::install start at launch: Home, the snapshot and the update check.
    let (home, snapshot) = action!("startup", |m| std::thread::scope(|scope| {
        scope.spawn(|| xtstack_core::settings::release_check::check(m).expect("update"));
        home_and_snapshot(m, None)
    }));
    action!("home: refresh by hand", |m| {
        m.forget();
        read_home::load_home_with(m, found(), &ask(true, Some(&home)));
    });
    action!("home: poll, lists (2 min)", |m| read_home::load_home_with(m, found(), &ask(false, Some(&home))));
    action!("home: poll, deep (5 min)", |m| read_home::load_home_with(m, found(), &ask(true, Some(&home))));
    action!("snapshot (lists refresh)", |m| read_snapshot::load_snapshot_with(m, found()));
    action!("tick: 5 min (deep + snapshot)", |m| home_and_snapshot(m, Some(&home)));

    let open_item = |m: &dyn Transport| {
        std::thread::scope(|scope| {
            scope.spawn(|| read_item::load_item_detail_with(m, found(), &item_ref(1001)).expect("detail"));
            scope.spawn(|| read(m, Read::Form(item_ref(1001))));
            scope.spawn(|| read(m, Read::Kinds(place("Alpha"))));
            scope.spawn(|| read(m, Read::Kind { place: place("Alpha"), kind: "Task".into() }));
        })
    };
    action!("open work item", open_item);

    let pr = snapshot.pull_requests.iter().find(|p| p.id == 101).cloned().expect("PR 101");
    let key = pr.key();
    let open_pull = |m: &dyn Transport| {
        std::thread::scope(|scope| {
            scope.spawn(|| read_pr_files::load_pr_detail_with(m, found(), &pr, Limits::default()).expect("diff"));
            scope.spawn(|| read(m, Read::Overview(key.clone())));
            scope.spawn(|| read(m, Read::Builds(key.clone())));
        })
    };
    action!("open pull request", open_pull);
    action!("compare iterations", |m| read(m, Read::Compare { pr: Box::new(pr.clone()), from: 1, to: 3 }));
    action!("open pull request again", open_pull);

    let sprint =
        action!("sprint: plan", |m| read_sprints::load_sprints_with(m, found(), &place("Alpha"), None).expect("plan")).sprints.remove(0);
    action!("sprint: items", |m| screen(m, Request::SprintItems { place: place("Alpha"), team: None, sprint: sprint.clone() }));
    action!("query: saved list", |m| screen(m, Request::Queries { place: place("Alpha") }));
    action!("query: run", |m| screen(
        m,
        Request::Run { place: place("Alpha"), team: None, text: "SELECT [System.Id] FROM WorkItems".into() }
    ));
    action!("search words", |m| read(m, Read::Search { place: place("Alpha"), words: "faster".into() }));
    action!("open by number", |m| read(m, Read::Any(Link::Bare(101))));
    action!("changed items", |m| read(m, Read::Changed { place: place("Alpha"), since: TODAY.into(), known: vec![1001, 1002] }));
    action!("mentions", |m| read(m, Read::Mentions { place: place("Alpha"), days: 7 }));
    action!("people picker", |m| read(m, Read::People { place: place("Alpha"), wanted: "pat".into() }));
    action!("boards", |m| read(m, Read::Boards { place: place("Alpha"), team: None }));
    action!("repos + branches", |m| {
        read(m, Read::Repos(place("Alpha")));
        read(m, Read::Branches { place: place("Alpha"), repo: "web".into(), wanted: String::new() });
    });

    // A CLI command is its own process, so it starts with nothing kept.
    action!("cli: pr list", |m| {
        m.forget();
        read_home::load_home_with(m, found(), &HomeAsk { prs_only: true, ..HomeAsk::default() })
    });
    // `xtstack auth login` with all projects: verify once to list them, then verify them.
    // `Desk::run` forgets before each, so both reach the server.
    action!("auth login (verify x2)", |m| {
        let token = Secret::new("tok-contoso".into());
        m.forget();
        let first = check_access::verify_with(m, "contoso", &token, &[]).expect("verify");
        m.forget();
        check_access::verify_with(m, "contoso", &token, &first.projects).expect("verify projects");
    });

    let spot = Spot { place: place("Alpha"), id: 1001 };
    action!("write: update item", |m| send(
        m,
        Write::Update(ItemPatch {
            place: spot.place.clone(),
            id: 1001,
            rev: 3,
            edits: vec![FieldEdit::text(field::TITLE, "New title")],
            links: Vec::new()
        })
    ));
    action!("write: comment", |m| send(m, Write::Comment { spot: spot.clone(), html: "<p>hi</p>".into() }));
    action!("write: PR vote", |m| send(m, Write::Vote { pr: key.clone(), seen: 3, vote: Vote::Approved }));
    out
}

/// One hour with the app open and nothing changing, run for real at the times that `Pace` of
/// Home gives. Returns the list polls, the deep polls and the requests they made.
pub fn idle_hour(reuse: bool) -> (usize, usize, Stats) {
    let rig = Rig::new(Duration::ZERO, reuse);
    let (mut home, _) = home_and_snapshot(rig.transport(), None);
    rig.meter().take();
    let mut pace = Pace::default();
    pace.done(Due::Deep, 0, None);
    let (mut lists, mut deep) = (0, 0);
    let mut total = Stats::default();
    for second in 1..=3600_u64 {
        let Some(due) = pace.due(second as i64 * 1000) else { continue };
        rig.at(second);
        let (stats, next) = rig.measure(|m| match due {
            Due::Deep => home_and_snapshot(m, Some(&home)).0,
            Due::Lists => read_home::load_home_with(m, found(), &ask(false, Some(&home))).data,
        });
        match due {
            Due::Deep => deep += 1,
            Due::Lists => lists += 1,
        }
        home = next;
        total.add(&stats, 1);
        pace.done(due, second as i64 * 1000, None);
    }
    (lists, deep, total)
}
