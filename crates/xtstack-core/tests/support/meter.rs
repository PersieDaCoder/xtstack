//! ADO API eval: a recording transport, an invented ADO server and the user actions.
//! Used by `tests/request_budget_tests.rs` (budgets) and `examples/ado_eval.rs` (report). No network.
#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use serde_json::Value;
use url::Url;
use xtstack_core::ado_http::client::{HttpRequest, HttpResponse, Method, Transport};

#[derive(Clone, Debug)]
pub struct Call {
    pub method: Method,
    pub host: String,
    /// Path after the organization and project, with ids replaced.
    pub route: String,
    /// Exact identity of the request: method, URL, credential and body.
    pub exact: String,
    /// Same, without `$expand`, `$top` and iteration filters: the same resource read again.
    pub resource: String,
    pub sent: usize,
    pub received: usize,
    pub status: u16,
    /// Work item ids that this call asked for.
    pub items: Vec<u64>,
}

/// Records every request that goes through to `inner`.
pub struct Meter<T> {
    pub inner: T,
    /// Simulated round trip. Zero for counting, above zero to see concurrency and depth.
    pub delay: Duration,
    calls: Mutex<Vec<Call>>,
    flying: AtomicUsize,
    peak: AtomicUsize,
    pub paused: Mutex<Duration>,
}

impl<T: Transport> Meter<T> {
    pub fn new(inner: T, delay: Duration) -> Self {
        Self { inner, delay, calls: Mutex::default(), flying: AtomicUsize::new(0), peak: AtomicUsize::new(0), paused: Mutex::default() }
    }

    pub fn take(&self) -> Stats {
        let calls = std::mem::take(&mut *self.calls.lock().unwrap());
        Stats { calls, peak: self.peak.swap(0, Ordering::SeqCst), wall: Duration::ZERO, delay: self.delay }
    }

    /// Runs one user action and returns what it cost.
    pub fn measure<R>(&self, action: impl FnOnce(&Self) -> R) -> (Stats, R) {
        self.take();
        let start = Instant::now();
        let result = action(self);
        let wall = start.elapsed();
        (Stats { wall, ..self.take() }, result)
    }
}

impl<T: Transport> Transport for Meter<T> {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, String> {
        let now = self.flying.fetch_add(1, Ordering::SeqCst) + 1;
        self.peak.fetch_max(now, Ordering::SeqCst);
        if !self.delay.is_zero() {
            std::thread::sleep(self.delay);
        }
        let reply = self.inner.send(request);
        self.flying.fetch_sub(1, Ordering::SeqCst);
        let body = request.body.as_deref().unwrap_or_default();
        let headers: usize = request.headers.iter().map(|(n, v)| n.len() + v.len() + 4).sum();
        let (status, received) = reply.as_ref().map_or((0, 0), |r| (r.status, r.body.len()));
        let mut call = describe(request);
        call.sent = request.url.len() + headers + body.len();
        (call.status, call.received) = (status, received);
        self.calls.lock().unwrap().push(call);
        reply
    }

    fn pause(&self, duration: Duration) {
        *self.paused.lock().unwrap() += duration;
    }
}

fn describe(request: &HttpRequest) -> Call {
    let url = Url::parse(&request.url).expect("request URL");
    let parts: Vec<&str> = url.path_segments().map(|p| p.collect()).unwrap_or_default();
    let at = parts.iter().position(|p| *p == "_apis");
    let tail = at.map_or(&parts[..], |at| &parts[at + 1..]);
    let mut route = Vec::new();
    for (index, part) in tail.iter().enumerate() {
        let after = index.checked_sub(1).map_or("", |i| tail[i]);
        let number = !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
        route.push(if number {
            "{id}".to_owned()
        } else if part.len() == 40 && part.bytes().all(|b| b.is_ascii_hexdigit()) {
            "{sha}".to_owned()
        } else if ["repositories", "projects", "teams", "iterations", "workitemtypes", "boards", "queries"].contains(&after) {
            format!("{{{}}}", after.trim_end_matches('s'))
        } else {
            (*part).to_owned()
        });
    }
    let auth = request.headers.iter().find(|h| h.0 == "Authorization").map(|h| h.1.as_str()).unwrap_or_default();
    let body = String::from_utf8_lossy(request.body.as_deref().unwrap_or_default()).into_owned();
    let mut same = url.clone();
    let kept: Vec<(String, String)> = url
        .query_pairs()
        .filter(|(n, _)| !["$expand", "$top", "$iteration", "$baseIteration"].contains(&n.as_ref()))
        .map(|(n, v)| (n.into_owned(), v.into_owned()))
        .collect();
    same.set_query(None);
    // One pull request is read with and without the project, by repository id and by name.
    if let Some(at) = route.iter().position(|p| p.eq_ignore_ascii_case("pullRequests")).filter(|_| route[0] == "git" && route.len() > 2) {
        let org = parts.first().copied().unwrap_or_default();
        same.set_path(&format!("{org}/_apis/git/{}", tail[at..].join("/").to_lowercase()));
    }
    if !kept.is_empty() {
        same.query_pairs_mut().extend_pairs(kept);
    }
    let mut items = Vec::new();
    if route.join("/") == "wit/workitemsbatch" {
        let asked: Value = serde_json::from_str(&body).unwrap_or_default();
        items = asked["ids"].as_array().into_iter().flatten().filter_map(Value::as_u64).collect();
    } else if route.join("/").starts_with("wit/workitems/{id}") && route.len() == 3 {
        items.extend(tail[2].parse::<u64>().ok());
    }
    Call {
        method: request.method,
        host: url.host_str().unwrap_or_default().to_owned(),
        route: route.join("/"),
        exact: format!("{:?} {} {auth} {body}", request.method, request.url),
        resource: format!("{:?} {same} {auth} {body}", request.method),
        sent: 0,
        received: 0,
        status: 0,
        items,
    }
}

#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub calls: Vec<Call>,
    pub peak: usize,
    pub wall: Duration,
    pub delay: Duration,
}

impl Stats {
    pub fn requests(&self) -> usize {
        self.calls.len()
    }

    pub fn sent(&self) -> usize {
        self.calls.iter().map(|c| c.sent).sum()
    }

    pub fn received(&self) -> usize {
        self.calls.iter().map(|c| c.received).sum()
    }

    fn repeats(&self, key: impl Fn(&Call) -> &str) -> usize {
        self.calls.len() - self.calls.iter().map(key).collect::<BTreeSet<_>>().len()
    }

    /// Byte-for-byte the same request sent again.
    pub fn exact_repeats(&self) -> usize {
        self.repeats(|c| &c.exact)
    }

    /// The same resource read again, also with another `$expand` or iteration filter.
    pub fn resource_repeats(&self) -> usize {
        self.repeats(|c| &c.resource)
    }

    /// Requests sent again after 429, 503 or a broken connection.
    pub fn retries(&self) -> usize {
        let mut failed = BTreeSet::new();
        let mut retries = 0;
        for call in &self.calls {
            retries += usize::from(failed.remove(&call.exact));
            if [0, 429, 503].contains(&call.status) {
                failed.insert(&call.exact);
            }
        }
        retries
    }

    /// Distinct resources that are left when `drop` says which are not needed.
    pub fn once(&self, mut drop: impl FnMut(&Call) -> bool) -> usize {
        self.calls.iter().filter(|c| !drop(c)).map(|c| &c.resource).collect::<BTreeSet<_>>().len()
    }

    pub fn identity_reads(&self) -> usize {
        self.calls.iter().filter(|c| c.route == "connectionData").count()
    }

    /// Work items asked for, and how many of those asks were for an item already asked for.
    pub fn item_asks(&self) -> (usize, usize) {
        let all: Vec<(&str, u64)> = self.calls.iter().flat_map(|c| c.items.iter().map(|id| (c.host.as_str(), *id))).collect();
        (all.len(), all.len() - all.iter().collect::<BTreeSet<_>>().len())
    }

    /// Requests that are left when `drop` says which are not needed.
    pub fn without(&self, mut drop: impl FnMut(&Call) -> bool) -> usize {
        self.calls.iter().filter(|c| !drop(c)).count()
    }

    /// Time in round trips: the longest chain of requests that wait for each other. Only with a delay.
    pub fn depth(&self) -> u32 {
        if self.delay.is_zero() { 0 } else { (self.wall.as_secs_f64() / self.delay.as_secs_f64()).round() as u32 }
    }

    pub fn routes(&self) -> BTreeMap<String, (usize, usize, usize)> {
        let mut out: BTreeMap<String, (usize, usize, usize)> = BTreeMap::new();
        for c in &self.calls {
            let row = out.entry(format!("{:?} {} {}", c.method, c.host, c.route)).or_default();
            *row = (row.0 + 1, row.1 + c.sent, row.2 + c.received);
        }
        out
    }

    pub fn add(&mut self, other: &Stats, times: usize) {
        for _ in 0..times {
            self.calls.extend(other.calls.iter().cloned());
        }
        self.peak = self.peak.max(other.peak);
    }

    pub fn unanswered(&self) -> Vec<&str> {
        self.calls.iter().filter(|c| c.status == 404).map(|c| c.exact.split(" Basic ").next().unwrap_or_default()).collect()
    }
}
