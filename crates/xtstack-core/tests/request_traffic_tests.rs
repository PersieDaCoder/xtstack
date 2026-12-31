//! Eval: what XTStack asks Azure DevOps for. Request counts are exact for this fake world. Bytes depend on
//! the fixture sizes below. Run: cargo test -p xtstack-core --test request_traffic_tests -- --nocapture

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use xtstack_core::accounts::credentials::{Connection, Import, Secret};
use xtstack_core::ado_http::client::{Client, HttpRequest, HttpResponse, Transport};
use xtstack_core::ado_http::share::Shared;
use xtstack_core::data::read_snapshot::load_snapshot_with;
use xtstack_core::home::home_data::HomeData;
use xtstack_core::home::home_schedule::{Due, Pace};
use xtstack_core::home::read_home::{HomeAsk, load_home_with};

mod support;

#[derive(Clone, Copy)]
struct Size {
    name: &'static str,
    projects: u32,
    mine: u32,
    reviews: u32,
    items: u32,
}

const SIZES: [Size; 2] = [
    Size { name: "small", projects: 1, mine: 3, reviews: 5, items: 15 },
    Size { name: "large", projects: 4, mine: 10, reviews: 30, items: 120 },
];

#[derive(Clone, Copy, Default)]
struct Count {
    requests: u64,
    bytes: u64,
}

struct World {
    size: Size,
    delay: Duration,
    seen: Mutex<BTreeMap<&'static str, Count>>,
    asked: Mutex<BTreeSet<(String, Vec<u8>)>>,
    repeats: Mutex<u64>,
}

impl World {
    fn new(size: Size) -> Self {
        Self { size, delay: Duration::ZERO, seen: Mutex::default(), asked: Mutex::default(), repeats: Mutex::default() }
    }

    fn take(&self) -> BTreeMap<&'static str, Count> {
        self.asked.lock().unwrap().clear();
        *self.repeats.lock().unwrap() = 0;
        std::mem::take(&mut self.seen.lock().unwrap())
    }

    fn total(&self) -> Count {
        sum(&self.take())
    }

    fn pr(&self, id: u32) -> Value {
        let project = id % self.size.projects;
        json!({"pullRequestId": id, "title": format!("PR {id}"), "status": "active", "description": "d".repeat(2500),
            "createdBy": {"id": if id < self.size.mine { "me" } else { "cara" }}, "creationDate": "2026-03-09T00:00:00Z",
            "repository": {"id": format!("r{project}"), "name": "web", "project": {"id": format!("g{project}"), "name": format!("P{project}")}},
            "lastMergeSourceCommit": {"commitId": format!("sha{id}")},
            "reviewers": [{"id": if id < self.size.mine { "cara" } else { "me" }, "vote": 0}]})
    }

    fn answer(&self, url: &str, body: &str) -> (&'static str, Value) {
        let after = |mark: &str| url.split(mark).nth(1).and_then(|rest| rest.split(['/', '?', '&']).next()).unwrap_or_default();
        let project: u32 = after("/contoso/P").parse().unwrap_or_default();
        let prs = |range: std::ops::Range<u32>| -> Vec<Value> {
            range.filter(|id| id % self.size.projects == project).map(|id| self.pr(id)).collect()
        };
        let all = self.size.mine + self.size.reviews;
        if url.contains("connectionData") {
            (
                "identity",
                json!({"authenticatedUser": {"id": "me", "providerDisplayName": "Me", "properties": {"Account": {"$value": "me@x.com"}}}}),
            )
        } else if url.contains("_apis/projects") {
            ("projects", json!({"value": (0..self.size.projects).map(|p| json!({"name": format!("P{p}")})).collect::<Vec<_>>()}))
        } else if url.contains("/wiql") {
            let mine = !body.contains("StateChangeDate");
            let ids = (0..self.size.items).filter(|id| mine && id % self.size.projects == project);
            ("wiql", json!({"workItems": ids.map(|id| json!({"id": 1000 + id})).collect::<Vec<_>>()}))
        } else if url.contains("workitemsbatch") {
            let asked: Value = serde_json::from_str(body).unwrap();
            let links = asked.get("$expand").is_some();
            let items: Vec<Value> = asked["ids"].as_array().unwrap().iter().map(|id| if links {
                json!({"id": id, "relations": []})
            } else {
                json!({"id": id, "rev": 1, "fields": {"System.WorkItemType": "Task", "System.State": "Active", "System.CommentCount": 0,
                    "System.Title": format!("Item {id}"), "System.Description": "d".repeat(2000)}})
            }).collect();
            (if links { "item links batch" } else { "item fields batch" }, json!({"value": items}))
        } else if url.contains("workitemtypes") {
            ("item types", json!({"value": [{"name": "Task", "states": [{"name": "Active", "category": "InProgress"}]}]}))
        } else if url.contains("timeframe=current") {
            ("sprint", json!({"value": [{"id": "s", "name": "S1", "path": "S1", "attributes": {}}]}))
        } else if url.contains("status=completed") {
            ("PR list", json!({"value": []}))
        } else if url.contains("status=active") {
            let range = if url.contains("creatorId") { 0..self.size.mine } else { self.size.mine..all };
            ("PR list", json!({"value": prs(range)}))
        } else if url.contains("/commits") {
            let id: u32 = after("/pullRequests/").parse().unwrap();
            let email = if id < self.size.mine { "me@x.com" } else { "cara@x.com" };
            ("PR commits", json!({"value": [{"commitId": "c", "author": {"email": email}}]}))
        } else if url.contains("/threads") {
            let thread = |t: u32| json!({"id": t, "status": "active", "comments": [{"id": 1, "content": "c".repeat(1500), "author": {"id": "cara"}, "publishedDate": "2026-03-09T00:00:00Z"}]});
            ("PR threads", json!({"value": (1..=4).map(thread).collect::<Vec<_>>()}))
        } else if url.contains("policy/evaluations") {
            (
                "PR checks",
                json!({"value": [{"evaluationId": "e", "status": "approved", "configuration": {"isBlocking": true, "type": {"displayName": "Build"}}}]}),
            )
        } else if url.contains("_apis/git/pullrequests/") {
            ("PR", self.pr(after("pullrequests/").parse().unwrap()))
        } else {
            panic!("the fake world has no answer for {url}")
        }
    }
}

impl Transport for World {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, String> {
        std::thread::sleep(self.delay);
        let sent = request.body.as_deref().unwrap_or_default();
        let (class, reply) = self.answer(&request.url, std::str::from_utf8(sent).unwrap());
        let response = support::json(reply);
        if !self.asked.lock().unwrap().insert((request.url.clone(), sent.to_vec())) {
            *self.repeats.lock().unwrap() += 1;
        }
        let mut seen = self.seen.lock().unwrap();
        let count = seen.entry(class).or_default();
        count.requests += 1;
        count.bytes += (request.url.len() + sent.len() + response.body.len()) as u64;
        Ok(response)
    }
}

fn sum(seen: &BTreeMap<&'static str, Count>) -> Count {
    seen.values().fold(Count::default(), |a, c| Count { requests: a.requests + c.requests, bytes: a.bytes + c.bytes })
}

fn found(size: Size) -> Import {
    let connections = (0..size.projects)
        .map(|p| Connection {
            key: "k".into(),
            org: "contoso".into(),
            project: format!("P{p}"),
            token: Secret::new("tok".into()),
            account: None,
        })
        .collect();
    Import { connections, ..Import::default() }
}

fn home_through(web: &dyn Transport, size: Size, deep: bool, before: Option<HomeData>) -> HomeData {
    let ask = HomeAsk { since: "2026-03-10T00:00:00Z".into(), deep, before: before.map(Box::new), ..HomeAsk::default() };
    let load = load_home_with(web, found(size), &ask);
    assert_eq!(load.data.problems, Vec::<String>::new());
    load.data
}

fn home(world: &World, deep: bool, before: Option<HomeData>) -> HomeData {
    home_through(world, world.size, deep, before)
}

fn snapshot_through(web: &dyn Transport, size: Size) {
    let (_, errors) = load_snapshot_with(web, found(size));
    assert_eq!(errors, []);
}

fn snapshot(world: &World) {
    snapshot_through(world, world.size);
}

/// What `tick_home` starts for a deep read: both loads at once. `share` is what the app does since the
/// change; without it, this is the app before.
fn deep_tick(world: &World, warm: HomeData, share: bool) -> HomeData {
    let shared = Shared::new(Duration::from_secs(10));
    let reads = shared.over(world);
    let web: &dyn Transport = if share { &reads } else { world };
    std::thread::scope(|scope| {
        scope.spawn(|| snapshot_through(web, world.size));
        home_through(web, world.size, true, Some(warm))
    })
}

/// One idle hour of the desktop app, on the real timer (`Pace`): the Home reads, and the full list
/// refresh that `tick_home` adds to each deep read.
fn polled_hour(world: &World, warm: &HomeData, share: bool) -> (u32, u32, Count) {
    world.take();
    let (mut data, mut pace, mut lists, mut deep) = (warm.clone(), Pace::default(), 0, 0);
    pace.done(Due::Deep, 0, None);
    for second in 1..=3600 {
        let now = second * 1000;
        let Some(due) = pace.due(now) else { continue };
        if due == Due::Deep {
            data = deep_tick(world, data, share);
            deep += 1;
        } else {
            data = home(world, false, Some(data));
            lists += 1;
        }
        pace.done(due, now, None);
    }
    (lists, deep, world.total())
}

/// The reads a push client makes for one hour of `events` changes, half work items and half pull requests,
/// none of them merged into one read, plus `reconciles` full reads as the net for lost events.
/// This is a model: XTStack has no targeted refresh yet.
fn pushed_hour(world: &World, warm: &HomeData, events: u32, reconciles: u32) -> Count {
    world.take();
    let token = Secret::new("tok".into());
    let client = Client::new(world, &token, "contoso", "me");
    for n in 0..events {
        if n % 2 == 0 {
            let url = "https://dev.azure.com/contoso/_apis/wit/workitemsbatch?api-version=7.1";
            client.post_read(url, &json!({"ids": [1000], "fields": ["System.Title"]}), "read work items", "").unwrap();
        } else {
            let root = "https://dev.azure.com/contoso/P0/_apis";
            for url in [
                "https://dev.azure.com/contoso/_apis/git/pullrequests/0?api-version=7.1".to_string(),
                format!("{root}/git/repositories/r0/pullRequests/0/threads?api-version=7.1"),
                format!("{root}/policy/evaluations?artifactId=x"),
            ] {
                client.get_json(&url, "read", "").unwrap();
            }
        }
    }
    for _ in 0..reconciles {
        deep_tick(world, warm.clone(), true);
    }
    world.total()
}

fn row(name: &str, count: Count) {
    println!("  {name:<44} {:>6} requests {:>9.1} KB", count.requests, count.bytes as f64 / 1024.0);
}

#[test]
fn traffic() {
    let mut baseline = Vec::new();
    for size in SIZES {
        let world = World::new(size);
        println!("\n{}: {} projects, {} active PRs, {} work items, 1 PAT", size.name, size.projects, size.mine + size.reviews, size.items);
        let cold = home(&world, true, None);
        row("first Home read", world.total());
        home(&world, false, Some(cold.clone()));
        let lists = world.total();
        row("Home lists read (every 2 min)", lists);
        home(&world, true, Some(cold.clone()));
        let deep = world.total();
        row("Home deep read (every 5 min)", deep);
        snapshot(&world);
        let full = world.take();
        row("full list refresh (with each deep read)", sum(&full));

        home(&world, true, Some(cold.clone()));
        snapshot(&world);
        println!("  one deep tick by endpoint, {} of them exact repeats:", *world.repeats.lock().unwrap());
        for (class, count) in world.take() {
            println!("    {class:<20} {:>4}", count.requests);
        }

        world.take();
        deep_tick(&world, cold.clone(), false);
        let tick_before = world.total();
        row("BEFORE, one deep tick", tick_before);
        deep_tick(&world, cold.clone(), true);
        let tick = world.total();
        row("AFTER, one deep tick", tick);
        let (_, _, before) = polled_hour(&world, &cold, false);
        row("BEFORE, polled idle hour", before);
        let (list_reads, deep_reads, hour) = polled_hour(&world, &cold, true);
        row(&format!("AFTER, polled idle hour ({list_reads} lists + {deep_reads} deep)"), hour);
        for events in [0, 30, 300] {
            for reconciles in [4, 1] {
                let pushed = pushed_hour(&world, &cold, events, reconciles);
                let fewer = hour.requests as f64 / pushed.requests as f64;
                row(&format!("PUSH model, {events} events, {reconciles} reconciles ({fewer:.1}x)"), pushed);
            }
        }
        assert_eq!(deep.requests + sum(&full).requests, tick_before.requests);
        baseline.push((lists.requests, tick_before.requests, tick.requests, before.requests, hour.requests));
    }
    // The baseline. A change here is a change in what users send to Azure DevOps: update it on purpose.
    // lists read, deep tick before and after `share`, idle hour before and after.
    // Completed pull requests are loaded with each snapshot for the ADO-style Completed tab.
    // Each Home read asks once for each PAT and organization where somebody mentioned you.
    assert_eq!(baseline, [(10, 42, 30, 744, 600), (25, 72, 55, 1464, 1260)]);
}

/// How many round trips follow one another: the wall time divided by the time of one reply.
#[test]
fn critical_path() {
    const RTT: Duration = Duration::from_millis(50);
    for size in SIZES {
        let mut world = World::new(size);
        let warm = home(&world, true, None);
        world.delay = RTT;
        let depth = |start: Instant| start.elapsed().as_secs_f64() / RTT.as_secs_f64();
        let start = Instant::now();
        home(&world, false, Some(warm.clone()));
        let lists = depth(start);
        let start = Instant::now();
        home(&world, true, Some(warm.clone()));
        let deep = depth(start);
        let start = Instant::now();
        snapshot(&world);
        let full = depth(start);
        let start = Instant::now();
        deep_tick(&world, warm.clone(), false);
        let before = depth(start);
        let start = Instant::now();
        deep_tick(&world, warm.clone(), true);
        println!(
            "{}: round trips in series: lists {lists:.0}, deep {deep:.0}, full refresh {full:.0}, deep tick before {before:.0} after {:.0}",
            size.name,
            depth(start)
        );
    }
}
