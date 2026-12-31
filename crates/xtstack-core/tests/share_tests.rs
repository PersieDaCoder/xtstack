use std::time::Duration;

use serde_json::json;
use xtstack_core::accounts::credentials::Secret;
use xtstack_core::ado_http::client::{Client, Method, Payload};
use xtstack_core::ado_http::share::Shared;

use support::{Fake, json as ok, status};

mod support;

const URL: &str = "https://dev.azure.com/contoso/_apis/projects?api-version=7.1";
const ITEM: &str = "https://dev.azure.com/contoso/_apis/wit/workitems/1?api-version=7.1";

#[test]
fn one_read_is_sent_once_for_one_pat_until_a_write_or_old_age() {
    let fake = Fake::default().on(Method::Get, "projects", ok(json!({"value": []}))).on(Method::Patch, "workitems/1", ok(json!({})));
    let (first, second) = (Secret::new("one".into()), Secret::new("two".into()));
    let shared = Shared::new(Duration::from_secs(60));
    let reads = shared.over(&fake);
    let get = |token: &Secret| Client::new(&reads, token, "contoso", "me").get_json(URL, "list", "").unwrap();
    let sent = || fake.urls().len();

    get(&first);
    get(&first);
    assert_eq!(sent(), 1);
    get(&second);
    assert_eq!(sent(), 2, "another PAT never gets this reply");
    Client::new(&reads, &first, "contoso", "me").write(Method::Patch, ITEM, Payload::Patch(json!([])), "write", "").unwrap();
    get(&first);
    assert_eq!(sent(), 4, "a write is followed by a new read");
    shared.forget();
    get(&first);
    assert_eq!(sent(), 5);

    let stale = Shared::new(Duration::ZERO);
    let reads = stale.over(&fake);
    for _ in 0..2 {
        Client::new(&reads, &first, "contoso", "me").get_json(URL, "list", "").unwrap();
    }
    assert_eq!(sent(), 7);
}

#[test]
fn a_refusal_is_not_shared() {
    let fake = Fake::default().on(Method::Get, "projects", status(403));
    let token = Secret::new("one".into());
    let shared = Shared::new(Duration::from_secs(60));
    let reads = shared.over(&fake);
    let client = Client::new(&reads, &token, "contoso", "me");
    assert!(client.get_json(URL, "list", "").is_err() && client.get_json(URL, "list", "").is_err());
    assert_eq!(fake.urls().len(), 2);
}
