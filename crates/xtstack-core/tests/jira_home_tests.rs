#[path = "support/jira_site.rs"]
mod jira;
mod support;

use std::collections::HashMap;

use jira::{ME, ORG, REV, Remembering, doc, found, issue, issues, person, queries, said, site, status as state};
use serde_json::{Value, json};
use support::{Fake, json as ok, status};
use xtstack_core::ado_http::client::{HttpResponse, Method};
use xtstack_core::connectors::connector::Connector;
use xtstack_core::connectors::jira::Jira;
use xtstack_core::data::live_pulse::{PulseAsk, reader};
use xtstack_core::home::home_data::SourceState;
use xtstack_core::home::read_home::HomeAsk;

fn talk(author: &str, body: Value) -> Value {
    json!({"id": "7", "author": person(author, "Bob"), "body": body, "created": "2026-01-05T02:00:00.000+0000", "updated": "2026-01-05T02:00:00.000+0000"})
}

fn talked(comments: Value) -> Value {
    json!({"total": comments.as_array().unwrap().len(), "comments": comments})
}

/// A user who saw KEY-12 with this many comments.
fn ask(comments: u32) -> HomeAsk {
    let mut items = serde_json::Map::new();
    items.insert(format!("{}/12", ORG.to_lowercase()), json!({"comments": comments}));
    let marks = serde_json::from_value(json!({"looked": 1, "orgs": [ORG.to_lowercase()], "prs": {}, "items": items})).unwrap();
    HomeAsk { since: "2026-01-04T00:00:00Z".into(), deep: true, marks, ..HomeAsk::default() }
}

fn history(author: &str) -> HttpResponse {
    let moved = json!([{"field": "status", "fromString": "To Do", "toString": "In Progress"}]);
    ok(json!({"total": 1, "values": [{"created": "2026-01-05T02:00:00.000+0000", "author": person(author, "Bob"), "items": moved}]}))
}

fn web(first: Value, mentioned: Value) -> Fake {
    site(
        Fake::default()
            .on(Method::Post, "/search/jql", issues(first))
            .on(Method::Post, "/search/jql", issues(mentioned))
            .on(Method::Get, "/changelog?", history("712020:bob"))
            .on(Method::Get, "/board?projectKeyOrId=KEY", ok(json!({"isLast": true, "values": [{"id": 1, "name": "A", "type": "scrum"}]})))
            .on(Method::Get, "/board/1/sprint?state=active", ok(json!({"isLast": true, "values": [{"id": 5, "name": "Sprint 5"}]}))),
    )
}

#[test]
fn home_shows_what_other_people_did() {
    let mention = doc(json!([{"type": "paragraph", "content": [{"type": "mention", "attrs": {"id": ME, "text": "@Ann"}}]}]));
    let mine = json!([
        issue(12, json!({"comment": talked(json!([talk(ME, said("me")), talk("712020:bob", mention)]))})),
        issue(13, json!({"status": state("Done"), "statuscategorychangedate": "2026-01-05T01:00:00.000+0000"})),
        issue(14, json!({"status": state("Done"), "statuscategorychangedate": "2025-12-01T01:00:00.000+0000"})),
    ]);
    let load = Jira.home(&web(mine, json!([])), found(), &ask(1));
    let data = load.data;
    assert_eq!(data.problems, Vec::<String>::new());
    assert_eq!((data.me[0].id.as_str(), &data.sources[0].state), (ME, &SourceState::NoCode));
    assert_eq!(data.items.iter().map(|w| w.item.id).collect::<Vec<_>>(), [12, 13], "KEY-14 was closed long ago");
    let others = data.items[0].others.as_ref().unwrap();
    assert_eq!((others.len(), others[0].by.as_str(), others[0].mentions_me), (1, "Bob", true));
    assert_eq!(data.items[0].changed_by.as_deref(), Some("Bob"));
    assert!(data.items[0].done.is_none() && data.items[1].done.is_some());
    assert_eq!(data.sprints[0].sprint.name, "Sprint 5");
}

#[test]
fn a_second_look_without_news_asks_for_no_comments_and_no_history() {
    let mine = json!([issue(12, json!({"comment": talked(json!([talk("712020:bob", said("x"))]))}))]);
    let before = Jira.home(&web(mine.clone(), json!([])), found(), &ask(0)).data;
    assert!(before.items[0].others.is_some());
    let again = web(mine, json!([]));
    let next = HomeAsk { deep: false, before: Some(Box::new(before.clone())), ..ask(1) };
    let data = Jira.home(&again, found(), &next).data;
    assert_eq!((data.items, data.sprints), (before.items, before.sprints));
    assert!(!again.urls().iter().any(|u| u.contains("/changelog") || u.contains("/board") || u.contains("/comment?")));
}

#[test]
fn a_mention_query_that_jira_refuses_makes_no_noise() {
    let web = site(Fake::default().on(Method::Post, "/search/jql", issues(json!([issue(12, json!({}))]))).on(
        Method::Post,
        "/search/jql",
        status(400),
    ));
    let data = Jira.home(&web, found(), &HomeAsk { deep: false, ..ask(0) }).data;
    assert_eq!((data.problems.len(), data.items.len(), data.mentions.len()), (0, 1, 0));
}

#[test]
fn home_names_an_account_that_cannot_sign_in() {
    let web = Fake::default().on(Method::Get, "/myself", status(401));
    let data = Jira.home(&web, found(), &ask(0)).data;
    assert_eq!(data.problems.len(), 1);
    assert!(matches!(data.sources[0].state, SourceState::Failed(_)));
}

fn pulse_ask() -> PulseAsk {
    PulseAsk { since: "2026-01-05T00:00:00Z".into(), items: vec![(ORG.into(), 13)], ..PulseAsk::default() }
}

#[test]
fn a_pulse_keeps_what_the_app_shows_and_does_not_ask_too_often() {
    let bob = json!({"assignee": person("712020:bob", "Bob"), "updated": "2026-01-05T09:30:00.000+0700"});
    let all = json!([issue(14, bob.clone()), issue(13, bob), issue(12, json!({}))]);
    let web = Remembering::new(site(Fake::default().on(Method::Post, "/search/jql", issues(all))));
    let first = Jira.pulse(&web, found(), &pulse_ask());
    assert_eq!(first.items.iter().map(|i| i.id).collect::<Vec<_>>(), [13, 12]);
    let (name, newest) = &first.looked[0];
    assert_eq!(name, &reader(ORG, &found().connections[0].key));
    assert_eq!(*newest, Some((i64::from(REV) + 17 * 60 + 49) * 1000), "also the change of KEY-14 counts");
    assert!(first.prs.is_none() && !first.failed);

    let second = Jira.pulse(&web, found(), &pulse_ask());
    assert!(second.looked.is_empty() && second.trouble.is_empty() && !second.failed);
    assert_eq!(queries(&web.fake).len(), 1);
}

#[test]
fn a_pulse_that_fails_tells_its_reader_and_then_rests() {
    let busy = HttpResponse { retry_after: Some(90), ..status(429) };
    let web = Remembering::new(site(Fake::default().on(Method::Post, "/search/jql", busy)));
    let first = Jira.pulse(&web, found(), &pulse_ask());
    assert!(first.failed && first.looked.is_empty());
    assert_eq!((first.trouble[0].retry_after, first.trouble[0].refused), (Some(90), false));
    assert!(!Jira.pulse(&web, found(), &pulse_ask()).failed);
    assert_eq!(queries(&web.fake).len(), 1, "one request, and no second try");
}

#[test]
fn a_reader_that_the_app_holds_is_not_asked() {
    let web = site(Fake::default());
    let skip = vec![reader(ORG, &found().connections[0].key)];
    let pulse = Jira.pulse(&web, found(), &PulseAsk { skip, since_by: HashMap::new(), ..pulse_ask() });
    assert!(pulse.looked.is_empty() && web.urls().is_empty());
}
