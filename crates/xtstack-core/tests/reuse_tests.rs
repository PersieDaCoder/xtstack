mod support;

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

use support::{Fake, FakeVault, Folder, bytes, identity, json as ok, status};
use xtstack_core::accounts::account_desk::{Desk, Order};
use xtstack_core::accounts::credentials::Secret;
use xtstack_core::ado_http::client::{HttpRequest, HttpResponse, Method, Transport};
use xtstack_core::ado_http::reuse::{Reuse, SHARED, SLOW};

const ORG: &str = "https://dev.azure.com/contoso";

fn request(method: Method, path: &str, token: &str) -> HttpRequest {
    let headers = vec![("Authorization".to_string(), token.to_string())];
    HttpRequest { method, url: format!("{ORG}{path}"), headers, body: None, max_bytes: 1000 }
}

fn get(path: &str) -> HttpRequest {
    request(Method::Get, path, "pat-1")
}

fn server() -> Fake {
    Fake::default().on(Method::Get, "/_apis/", ok(serde_json::json!({}))).on(Method::Post, "/_apis/", ok(serde_json::json!({})))
}

/// A cache over the fake server, and the clock that it reads, in seconds.
fn clocked(fake: Fake) -> (Reuse<Fake>, Arc<AtomicU64>) {
    let seconds = Arc::new(AtomicU64::new(0));
    let clock = seconds.clone();
    (Reuse::with_clock(fake, move || Duration::from_secs(clock.load(Ordering::SeqCst))), seconds)
}

fn sent(reuse: &Reuse<Fake>) -> usize {
    reuse.inner().seen.lock().unwrap().len()
}

fn twice(reuse: &Reuse<Fake>, request: &HttpRequest) {
    reuse.send(request).unwrap();
    reuse.send(request).unwrap();
}

#[test]
fn a_read_is_shared_for_a_short_time_and_a_slow_one_for_longer() {
    let (reuse, clock) = clocked(server());
    let list = get("/Alpha/_apis/git/pullrequests?api-version=7.1");
    let me = get("/_apis/connectionData?api-version=7.1-preview");
    twice(&reuse, &list);
    twice(&reuse, &me);
    assert_eq!(sent(&reuse), 2);
    clock.store(SHARED.as_secs(), Ordering::SeqCst);
    reuse.send(&list).unwrap();
    reuse.send(&me).unwrap();
    assert_eq!(sent(&reuse), 3);
    clock.store(SLOW.as_secs(), Ordering::SeqCst);
    reuse.send(&me).unwrap();
    assert_eq!(sent(&reuse), 4);
}

#[test]
fn another_credential_body_size_limit_or_reply_type_is_another_read() {
    let (reuse, _) = clocked(server());
    let query = |body: &str, token: &str| HttpRequest { body: Some(body.into()), ..request(Method::Post, "/Alpha/_apis/wit/wiql", token) };
    for request in [query("a", "pat-1"), query("b", "pat-1"), query("a", "pat-2"), HttpRequest { max_bytes: 5, ..query("a", "pat-1") }, {
        let mut bytes = query("a", "pat-1");
        bytes.headers.push(("Accept".into(), "application/octet-stream".into()));
        bytes
    }] {
        twice(&reuse, &request);
    }
    assert_eq!(sent(&reuse), 5);
}

#[test]
fn a_write_or_forget_makes_the_next_read_reach_the_server_but_a_file_stays() {
    let (reuse, _) = clocked(server().on(Method::Patch, "/_apis/", ok(serde_json::json!({}))));
    let item = get("/_apis/wit/workitems/5");
    let file = get("/_apis/git/repositories/r/blobs/0000000000000000000000000000000000000001");
    twice(&reuse, &item);
    twice(&reuse, &file);
    assert_eq!(sent(&reuse), 2);
    // A write is never kept: both are sent.
    twice(&reuse, &request(Method::Patch, "/_apis/wit/workitems/5", "pat-1"));
    twice(&reuse, &item);
    twice(&reuse, &file);
    assert_eq!(sent(&reuse), 5);
    reuse.forget();
    reuse.send(&item).unwrap();
    reuse.send(&file).unwrap();
    assert_eq!(sent(&reuse), 6);
}

#[test]
fn a_refused_credential_drops_what_it_had_read() {
    let fake = server();
    let fake = Fake::default().on(Method::Get, "/refused", status(401)).on(Method::Get, "/_apis/", fake.send(&get("/_apis/x")).unwrap());
    let (reuse, _) = clocked(fake);
    let me = get("/_apis/connectionData");
    let other = request(Method::Get, "/_apis/connectionData", "pat-2");
    twice(&reuse, &me);
    twice(&reuse, &other);
    reuse.send(&get("/_apis/refused")).unwrap();
    reuse.send(&me).unwrap();
    reuse.send(&other).unwrap();
    // The two identities, the refusal, and only the refused identity again.
    assert_eq!(sent(&reuse), 4);
}

#[test]
fn a_failed_reply_is_not_kept_and_a_wait_is_not_repeated() {
    let throttled = HttpResponse { retry_after: Some(9), ..status(429) };
    let slowed = HttpResponse { retry_after: Some(3), ..ok(serde_json::json!({})) };
    let (reuse, _) = clocked(Fake::default().on(Method::Get, "/_apis/", throttled).on(Method::Get, "/_apis/", slowed));
    let me = get("/_apis/connectionData");
    assert_eq!(reuse.send(&me).unwrap().status, 429);
    assert_eq!(reuse.send(&me).unwrap().retry_after, Some(3));
    assert_eq!(reuse.send(&me).unwrap().retry_after, None);
    assert_eq!(sent(&reuse), 2);
}

/// Answers slowly, so that callers overlap.
#[derive(Default)]
struct Slow(AtomicUsize, bool);

impl Transport for Slow {
    fn send(&self, _: &HttpRequest) -> Result<HttpResponse, String> {
        self.0.fetch_add(1, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(100));
        if self.1 { Err("offline".into()) } else { Ok(bytes(b"x")) }
    }
}

#[test]
fn overlapping_reads_are_sent_once() {
    // A clock that is past the short time at once: only the overlap can share.
    let ticks = AtomicU64::new(0);
    let reuse = Reuse::with_clock(Slow::default(), move || Duration::from_secs(ticks.fetch_add(3600, Ordering::SeqCst)));
    let file = get("/_apis/git/repositories/r/blobs/0000000000000000000000000000000000000002");
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| assert_eq!(reuse.send(&file).unwrap().body, b"x"));
        }
    });
    assert_eq!(reuse.inner().0.load(Ordering::SeqCst), 1);
}

#[test]
fn overlapping_reads_share_a_failure_and_the_next_one_tries_again() {
    let reuse = Reuse::new(Slow(AtomicUsize::new(0), true));
    let me = get("/_apis/connectionData");
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| assert_eq!(reuse.send(&me).unwrap_err(), "offline"));
        }
    });
    assert_eq!(reuse.inner().0.load(Ordering::SeqCst), 1);
    assert!(reuse.send(&me).is_err());
    assert_eq!(reuse.inner().0.load(Ordering::SeqCst), 2);
}

#[test]
fn an_anonymous_identity_is_not_kept() {
    let fake = Fake::default().on(Method::Get, "connectionData", identity("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa", "", "Anonymous"));
    let (reuse, _) = clocked(fake);
    twice(&reuse, &get("/_apis/connectionData"));
    assert_eq!(sent(&reuse), 2);
}

#[test]
fn a_check_of_a_pat_always_reaches_the_server() {
    let folder = Folder::new();
    let fake = Fake::default().on(Method::Get, "connectionData", identity("id", "a@x.com", "Ann")).on(
        Method::Get,
        "_apis/projects",
        ok(serde_json::json!({"value": []})),
    );
    let reuse = Arc::new(Reuse::new(fake));
    let desk = Desk::new(reuse.clone(), Arc::new(FakeVault::default()), &folder.0, None, || "now".into());
    let verify = || Order::Verify { org: "contoso".into(), projects: Vec::new(), token: Some(Secret::new("tok".into())), expect: None };
    desk.run(verify()).unwrap();
    let once = sent(&reuse);
    desk.run(verify()).unwrap();
    assert_eq!(sent(&reuse), 2 * once);
}
