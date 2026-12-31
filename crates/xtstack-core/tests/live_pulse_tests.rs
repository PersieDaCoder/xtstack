mod support;

use std::sync::Arc;

use serde_json::{Value, json};
use support::{Fake, identity, json as ok, status};
use xtstack_core::accounts::credentials::{Connection, Import, Secret};
use xtstack_core::ado_http::client::Method;
use xtstack_core::ado_http::reuse::Reuse;
use xtstack_core::data::live_pulse::{PulseAsk, load_pulse_with};
use xtstack_core::work_items::read_item_lists::load_items_with;

fn found() -> Import {
    let connection = |project: &str| Connection {
        key: "contoso".into(),
        org: "contoso".into(),
        project: project.into(),
        token: Secret::new("tok".into()),
        account: Some("me@example.com".into()),
    };
    Import { connections: vec![connection("Alpha"), connection("Bob's")], ..Import::default() }
}

fn ask() -> PulseAsk {
    PulseAsk { since: "2026-02-01T10:00:00.000Z".into(), items: vec![("contoso".into(), 7), ("other".into(), 8)], ..PulseAsk::default() }
}

fn web() -> Fake {
    Fake::default().on(Method::Get, "_apis/connectionData", identity("id-me", "me@example.com", "Me")).on(
        Method::Post,
        "_apis/wit/workitemsbatch",
        ok(json!({"value": [{"id": 7, "rev": 4, "fields": {"System.Title": "New", "System.TeamProject": "Alpha"}}]})),
    )
}

fn queries(web: &Fake) -> Vec<String> {
    let seen = web.seen.lock().unwrap();
    let body = |r: &xtstack_core::ado_http::client::HttpRequest| {
        serde_json::from_slice::<Value>(r.body.as_deref().unwrap()).unwrap()["query"].as_str().unwrap().to_owned()
    };
    seen.iter().filter(|r| r.url.contains("/wiql")).map(body).collect()
}

#[test]
fn one_query_for_each_pat_finds_what_changed_and_no_kept_reply_is_used() {
    let web = Arc::new(web().on(Method::Post, "_apis/wit/wiql", ok(json!({"workItems": [{"id": 7}]}))));
    let reuse = Reuse::new(Passing(web.clone()));
    for _ in 0..2 {
        let pulse = load_pulse_with(&reuse, found(), &ask());
        assert!(!pulse.failed && pulse.prs.is_none());
        assert_eq!(pulse.items.iter().map(|i| (i.id, i.rev)).collect::<Vec<_>>(), [(7, 4)]);
    }
    let asked = queries(&web);
    assert_eq!(asked.len(), 2);
    assert!(
        asked[0].contains("IN ('Alpha', 'Bob''s')")
            && asked[0].contains("[System.Id] IN (7)")
            && asked[0].contains(">= '2026-02-01T10:00:00.000Z'"),
        "{}",
        asked[0]
    );
}

#[test]
fn a_quiet_look_reads_no_items() {
    let web = web().on(Method::Post, "_apis/wit/wiql", ok(json!({"workItems": []})));
    assert!(load_pulse_with(&web, found(), &ask()).items.is_empty());
    assert!(!web.urls().iter().any(|url| url.contains("workitemsbatch")));
}

#[test]
fn a_refused_look_says_so() {
    let web = web().on(Method::Post, "_apis/wit/wiql", status(500));
    assert!(load_pulse_with(&web, found(), &ask()).failed);
}

struct Passing(Arc<Fake>);

impl xtstack_core::ado_http::client::Transport for Passing {
    fn send(&self, request: &xtstack_core::ado_http::client::HttpRequest) -> Result<xtstack_core::ado_http::client::HttpResponse, String> {
        self.0.send(request)
    }
}

fn two() -> Import {
    let connection = |org: &str| Connection {
        key: "main".into(),
        org: org.into(),
        project: "Alpha".into(),
        token: Secret::new(format!("tok-{org}")),
        account: Some("me@example.com".into()),
    };
    Import { connections: vec![connection("contoso"), connection("fabrikam")], ..Import::default() }
}

fn pr(id: u32, vote: i64) -> Value {
    json!({"pullRequestId": id, "status": "active", "title": "T", "repository": {"id": "r", "name": "Web", "project": {"name": "Alpha"}}, "reviewers": [{"id": "id-me", "vote": vote}]})
}

fn pair() -> Fake {
    Fake::default()
        .on(Method::Get, "_apis/connectionData", identity("id-me", "me@example.com", "Me"))
        .on(Method::Post, "_apis/wit/wiql", ok(json!({"workItems": []})))
        .on(Method::Get, "fabrikam/_apis/git/pullrequests", ok(json!({"value": [pr(5, 10)]})))
}

#[test]
fn one_organization_that_fails_does_not_hide_the_other() {
    let web = pair()
        .on(Method::Get, "contoso/_apis/git/pullrequests", status(500))
        .on(Method::Get, "contoso/Alpha/_apis/git/pullrequests", status(500))
        .on(Method::Get, "contoso/_apis/projects", ok(json!({"value": []})));
    let pulse = load_pulse_with(&web, two(), &PulseAsk { prs: true, ..ask() });
    assert!(!pulse.failed);
    assert_eq!(pulse.whole, ["fabrikam"]);
    assert_eq!(pulse.prs.unwrap().iter().map(|(pr, _)| pr.id).collect::<Vec<_>>(), [5]);
    assert_eq!(pulse.looked.len(), 2);
}

#[test]
fn a_refused_pat_is_named_and_can_be_left_alone() {
    let web = Fake::default().on(Method::Get, "contoso/_apis/connectionData", status(401));
    let web = web.on(Method::Get, "fabrikam/_apis/connectionData", identity("id-me", "me@example.com", "Me")).on(
        Method::Post,
        "_apis/wit/wiql",
        ok(json!({"workItems": []})),
    );
    let pulse = load_pulse_with(&web, two(), &ask());
    assert!(!pulse.failed && pulse.trouble.len() == 1 && pulse.trouble[0].refused);
    assert_eq!(pulse.trouble[0].reader, "contoso/main");
    let before = web.urls().len();
    let skip = vec![pulse.trouble[0].reader.clone()];
    assert!(load_pulse_with(&web, two(), &PulseAsk { skip, ..ask() }).trouble.is_empty());
    assert!(!web.urls()[before..].iter().any(|url| url.contains("contoso")));
}

#[test]
fn a_request_to_slow_down_is_passed_on_and_nothing_sleeps() {
    let mut good = ok(json!({"workItems": []}));
    good.retry_after = Some(120);
    let web = Fake::default().on(Method::Get, "_apis/connectionData", identity("id-me", "me@example.com", "Me")).on(
        Method::Post,
        "_apis/wit/wiql",
        good,
    );
    let pulse = load_pulse_with(&web, found(), &ask());
    assert!(!pulse.failed);
    assert_eq!(pulse.trouble[0].retry_after, Some(120));
    let mut busy = status(429);
    busy.retry_after = Some(20);
    let web2 = Fake::default().on(Method::Get, "_apis/connectionData", identity("id-me", "me@example.com", "Me")).on(
        Method::Post,
        "_apis/wit/wiql",
        busy,
    );
    let pulse = load_pulse_with(&web2, found(), &ask());
    assert!(pulse.failed && pulse.trouble[0].retry_after == Some(20));
    assert_eq!(queries(&web2).len(), 1, "a look is not sent again");
    assert!(web.pauses.lock().unwrap().is_empty() && web2.pauses.lock().unwrap().is_empty());
}

#[test]
fn each_reader_asks_from_its_own_time() {
    let web = pair();
    let since_by = [("fabrikam/main".to_string(), "2026-02-02T08:00:00.000Z".to_string())].into();
    load_pulse_with(&web, two(), &PulseAsk { since_by, ..ask() });
    let asked = queries(&web);
    assert_eq!(asked.iter().filter(|q| q.contains("2026-02-02T08")).count(), 1);
    assert_eq!(asked.iter().filter(|q| q.contains("2026-02-01T10")).count(), 1);
}

#[test]
fn a_short_error_does_not_hide_a_project() {
    let web = web().on(Method::Post, "_apis/wit/wiql", status(400)).on(Method::Post, "_apis/wit/wiql", ok(json!({"workItems": []}))).on(
        Method::Post,
        "_apis/wit/wiql",
        status(500),
    );
    let pulse = load_pulse_with(&web, found(), &ask());
    assert!(pulse.failed && !pulse.trouble[0].refused);
}

#[test]
fn a_vote_and_a_comment_change_the_marks() {
    let look = |vote: i64, body: &str| {
        let threads =
            json!({"value": [{"id": 1, "status": "active", "comments": [{"content": body, "publishedDate": "2026-02-01T10:00:00Z"}]}]});
        let web = Fake::default()
            .on(Method::Get, "_apis/connectionData", identity("id-me", "me@example.com", "Me"))
            .on(Method::Post, "_apis/wit/wiql", ok(json!({"workItems": []})))
            .on(Method::Get, "/threads", ok(threads))
            .on(Method::Get, "_apis/git/pullrequests", ok(json!({"value": [pr(5, vote)]})));
        let place = xtstack_core::model::Project { org: "fabrikam".into(), project: "Alpha".into(), account: "me@example.com".into() };
        let key = xtstack_core::model::PrKey { place, repo: "Web".into(), id: 5 };
        let pulse = load_pulse_with(&web, two(), &PulseAsk { prs: true, threads: vec![key], ..ask() });
        assert_eq!(pulse.threads[0].open, 1);
        (pulse.prs.unwrap().iter().find(|(pr, _)| pr.org == "fabrikam").unwrap().1, pulse.threads[0].mark)
    };
    let (quiet, voted, talked) = (look(0, "a"), look(10, "a"), look(0, "b"));
    assert_eq!(quiet, look(0, "a"));
    assert!(quiet.0 != voted.0 && quiet.1 == voted.1 && quiet.1 != talked.1);
}

#[test]
fn the_sign_in_of_a_look_does_not_sleep() {
    let mut busy = status(503);
    busy.retry_after = Some(45);
    let web = Fake::default().on(Method::Get, "_apis/connectionData", busy);
    let pulse = load_pulse_with(&web, found(), &ask());
    assert!(pulse.failed && pulse.trouble[0].retry_after == Some(45));
    assert_eq!(web.urls().len(), 1);
    assert!(web.pauses.lock().unwrap().is_empty());
}

#[test]
fn a_pat_that_expires_does_not_make_its_pull_requests_disappear() {
    let web = pair().on(Method::Get, "contoso/_apis/git/pullrequests", status(401)).on(
        Method::Get,
        "contoso/Alpha/_apis/git/pullrequests",
        status(401),
    );
    assert_eq!(load_pulse_with(&web, two(), &PulseAsk { prs: true, ..ask() }).whole, ["fabrikam"]);
}

#[test]
fn the_item_lists_come_from_the_readers_that_answer() {
    let item = json!({"value": [{"id": 7, "rev": 4, "fields": {"System.Title": "New", "System.TeamProject": "Alpha"}}]});
    let web = |code: u16| {
        Fake::default()
            .on(Method::Get, "contoso/_apis/connectionData", status(code))
            .on(Method::Get, "fabrikam/_apis/connectionData", identity("id-me", "me@example.com", "Me"))
            .on(Method::Post, "_apis/wit/wiql", ok(json!({"workItems": [{"id": 7}]})))
            .on(Method::Post, "_apis/wit/workitemsbatch", ok(item.clone()))
    };
    let lists = load_items_with(&web(401), &two(), &[]);
    assert_eq!((lists.items.len(), lists.again), (1, false));
    assert_eq!(lists.missing, [("contoso".to_string(), "Alpha".to_string())]);
    assert!(load_items_with(&web(500), &two(), &[]).again);
    let quiet = web(500);
    let lists = load_items_with(&quiet, &two(), &["contoso/main".into()]);
    assert_eq!((lists.missing.len(), lists.again), (1, false));
    assert!(!quiet.urls().iter().any(|url| url.contains("contoso")));
}
