use base64::Engine;
use serde_json::{Value, json};
use xtstack_core::accounts::credentials::Secret;
use xtstack_core::data::service_hook_events::{BODY_LIMIT, Hint, Kind, Relay, parse};

const ORG: &str = "https://dev.azure.com/Contoso/";

fn event(kind: &str, resource: Value) -> Vec<u8> {
    json!({"eventType": kind, "resource": resource, "resourceContainers": {"account": {"baseUrl": ORG}}}).to_string().into_bytes()
}

fn hint(kind: Kind, id: u64) -> Hint {
    Hint { org: "contoso".into(), kind, id }
}

#[test]
fn each_event_names_one_thing() {
    let item = "https://dev.azure.com/contoso/_apis/wit/workItems/5";
    let cases = [
        ("workitem.created", json!({"id": 5, "url": item}), Kind::Item, 5),
        ("workitem.updated", json!({"id": 2, "workItemId": 5}), Kind::Item, 5),
        ("workitem.updated", json!({"id": 2, "url": format!("{item}/updates/2")}), Kind::Item, 5),
        ("workitem.commented", json!({"id": 5}), Kind::Item, 5),
        ("workitem.deleted", json!({"url": "https://dev.azure.com/contoso/_apis/wit/recyclebin/5"}), Kind::Item, 5),
        ("workitem.restored", json!({"id": 5}), Kind::Item, 5),
        ("git.pullrequest.created", json!({"pullRequestId": 7}), Kind::Pull, 7),
        ("git.pullrequest.updated", json!({"pullRequestId": 7}), Kind::Pull, 7),
        ("git.pullrequest.merged", json!({"url": "https://dev.azure.com/contoso/_apis/git/repositories/r/pullRequests/7"}), Kind::Pull, 7),
        ("ms.vss-code.git-pullrequest-comment-event", json!({"comment": {"id": 2}, "pullRequest": {"pullRequestId": 7}}), Kind::Pull, 7),
        ("build.complete", json!({"id": 99}), Kind::Build, 99),
    ];
    for (name, resource, kind, id) in cases {
        assert_eq!(parse(&event(name, resource.clone())), Some(hint(kind, id)), "{name} {resource}");
    }
}

#[test]
fn what_cannot_be_trusted_or_used_is_dropped() {
    assert_eq!(parse(b"not json"), None);
    assert_eq!(parse(&event("git.push", json!({"id": 1}))), None);
    assert_eq!(parse(&event("workitem.updated", json!({"id": 2}))), None);
    let foreign = json!({"eventType": "build.complete", "resource": {"id": 1, "url": "https://evil.example/contoso"}});
    assert_eq!(parse(foreign.to_string().as_bytes()), None);
    let old_host =
        json!({"eventType": "build.complete", "resource": {"id": 1, "url": "https://Contoso.visualstudio.com/p/_apis/build/Builds/1"}});
    assert_eq!(parse(old_host.to_string().as_bytes()), Some(hint(Kind::Build, 1)));
}

fn relay(room: usize) -> (Relay, String) {
    let signed = format!("Basic {}", base64::engine::general_purpose::STANDARD.encode("hook:pw"));
    (Relay::new("hook", &Secret::new("pw".into()), 1, room), signed)
}

fn pull(id: u64) -> Vec<u8> {
    event("git.pullrequest.updated", json!({"pullRequestId": id}))
}

#[test]
fn a_delivery_needs_the_password_and_gets_no_error_for_a_useless_body() {
    let (mut relay, signed) = relay(8);
    let start = relay.since(None);
    assert!(start.reconcile && start.hints.is_empty());
    assert_eq!(relay.accept(None, &pull(1)), 401);
    assert_eq!(relay.accept(Some("Basic aG9vazpubw=="), &pull(1)), 401);
    assert_eq!(relay.accept(Some(&signed), b"garbage"), 200);
    assert_eq!(relay.accept(Some(&signed), &vec![b' '; BODY_LIMIT + 1]), 413);
    assert_eq!(relay.since(Some(start.cursor)).hints, []);
}

#[test]
fn a_reader_gets_each_thing_once_and_is_told_about_a_gap() {
    let (mut relay, signed) = relay(3);
    let start = relay.since(None).cursor;
    for id in [1, 1, 2] {
        relay.accept(Some(&signed), &pull(id));
    }
    let batch = relay.since(Some(start));
    assert_eq!((batch.hints, batch.reconcile), (vec![hint(Kind::Pull, 1), hint(Kind::Pull, 2)], false));
    assert_eq!(relay.since(Some(batch.cursor)).hints, []);
    relay.accept(Some(&signed), &pull(3));
    assert!(relay.since(Some(start)).reconcile, "the first hint fell out of the buffer");
    let mut restarted = batch.cursor;
    restarted.epoch = 0;
    assert!(relay.since(Some(restarted)).reconcile);
}
