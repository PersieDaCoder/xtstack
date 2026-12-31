#[path = "support/github_web.rs"]
mod github_web;

use std::time::{Duration, SystemTime};

use github_web::{ORG, REV, Web, comment, connection, found, issue, place, reply, route};
use serde_json::{Value, json};
use xtstack_core::ado_http::client::Method;
use xtstack_core::connectors::connector::Connector;
use xtstack_core::connectors::github::GitHub;
use xtstack_core::data::write_dispatch::{Receipt, Row, Write};
use xtstack_core::data::write_edits::{FieldEdit, FieldValue, ItemPatch, ItemRel, LinkEdit, NewItem, Spot, Upload, field};
use xtstack_core::data::write_errors::{PlanError, WriteError};
use xtstack_core::model::Person;

fn send(web: &Web, write: &Write) -> Result<Receipt, WriteError> {
    GitHub.write(web, &found(), write, SystemTime::now())
}

fn patch(edits: Vec<FieldEdit>, links: Vec<LinkEdit>) -> Write {
    Write::Update(ItemPatch { place: place(), id: 7, rev: REV, edits, links })
}

fn spot() -> Spot {
    Spot { place: place(), id: 7 }
}

fn person(login: &str) -> Person {
    Person { id: login.into(), name: login.into(), unique: login.into() }
}

fn new(kind: &str, edits: Vec<FieldEdit>) -> NewItem {
    NewItem { kind: kind.into(), title: "Land".into(), description: "<p>Do <b>it</b></p>".into(), edits, parent: None, links: Vec::new() }
}

fn milestones() -> Value {
    json!([
        {"number": 1, "title": "v3", "state": "closed", "created_at": "2025-01-01T00:00:00Z"},
        {"number": 4, "title": "v3", "state": "open", "created_at": "2026-01-01T00:00:00Z"}
    ])
}

#[test]
fn an_edit_is_one_request_with_the_words_of_github() {
    let saved = json!({"title": "Soar", "state": "closed", "state_reason": "completed", "assignees": [{"login": "bob"}],
        "labels": [{"name": "bug"}, {"name": "new"}], "milestone": {"number": 4, "title": "v3"}, "updated_at": "2026-01-06T00:00:00Z"});
    let old = json!({"assignees": [{"login": "ana"}, {"login": "cleo"}]});
    let web = Web::default().get("/issues/7", issue(7, "Fly", old)).get("/milestones", milestones()).on(
        Method::Patch,
        "/issues/7",
        reply(200, issue(7, "Soar", saved)),
    );
    let edits = vec![
        FieldEdit::text(field::TITLE, "Soar"),
        FieldEdit::text(field::STATE, "Closed"),
        FieldEdit::assignee(Some(person("bob"))),
        FieldEdit::text(field::ITERATION, "v3"),
        FieldEdit::tags(&["bug".into(), "new".into()]),
        FieldEdit::html(field::DESCRIPTION, "<p>New <b>words</b></p>"),
        FieldEdit::text(field::AREA, "rocket"),
    ];
    let Receipt::Item { item, notes } = send(&web, &patch(edits, Vec::new())).unwrap() else { panic!() };
    assert_eq!((item.title.as_str(), item.state.as_str(), item.iteration.as_str()), ("Soar", "Closed", "v3"));
    assert!(notes.is_empty(), "{notes:?}");
    let body = json!({"title": "Soar", "state": "closed", "state_reason": "completed", "assignees": ["cleo", "bob"], "milestone": 4,
        "labels": ["bug", "new"], "body": "New **words**"});
    assert_eq!(web.changes(), [(Method::Patch, "/issues/7".to_owned(), body)]);
}

#[test]
fn an_edit_of_an_old_revision_writes_nothing() {
    let web = Web::default()
        .get("/issues/7", issue(7, "Theirs", json!({"updated_at": "2026-01-05T10:00:01Z"})))
        .get("/issues/7/timeline", json!([{"event": "renamed", "actor": {"login": "bob"}, "created_at": "2026-01-05T10:00:01Z"}]));
    let error = send(&web, &patch(vec![FieldEdit::text(field::TITLE, "Mine")], Vec::new())).unwrap_err();
    let WriteError::Stale(stale) = error else { panic!("{error}") };
    assert_eq!((stale.by.name.as_str(), stale.server.title.as_str(), stale.server.rev), ("bob", "Theirs", REV + 1));
    assert_eq!((stale.changes[0].now.as_str(), stale.changes[0].mine.as_deref()), ("Theirs", Some("Mine")));
    assert!(web.changes().is_empty());
}

#[test]
fn an_edit_that_changes_nothing_is_not_sent() {
    let web = Web::default().get("/issues/7", issue(7, "Fly", json!({})));
    let edits = vec![
        FieldEdit::text(field::TITLE, "Fly"),
        FieldEdit::tags(&["urgent".into(), "BUG".into()]),
        FieldEdit::html(field::DESCRIPTION, "<p>Old <strong>words</strong></p>"),
    ];
    let Receipt::Item { notes, .. } = send(&web, &patch(edits, Vec::new())).unwrap() else { panic!() };
    assert_eq!(notes, ["the item already has these values"]);
    assert!(web.changes().is_empty());
}

#[test]
fn a_write_without_an_answer_is_unsure_and_sent_once() {
    for lost in [reply(0, Value::Null), reply(502, json!({}))] {
        let web = Web::default().get("/issues/7", issue(7, "Fly", json!({}))).on(Method::Patch, "/issues/7", lost);
        let error = send(&web, &patch(vec![FieldEdit::text(field::TITLE, "Soar")], Vec::new())).unwrap_err();
        assert!(error.unsure(), "{error}");
        assert_eq!(web.changes().len(), 1);
    }
}

#[test]
fn a_part_that_github_left_out_is_told() {
    let web =
        Web::default().get("/issues/7", issue(7, "Fly", json!({}))).on(Method::Patch, "/issues/7", reply(200, issue(7, "Fly", json!({}))));
    let Receipt::Item { notes, .. } = send(&web, &patch(vec![FieldEdit::tags(&["new".into()])], Vec::new())).unwrap() else { panic!() };
    assert!(notes[0].contains("the labels: bug; urgent"), "{notes:?}");
}

#[test]
fn what_an_issue_does_not_have_is_refused_before_the_write() {
    let web = Web::default().get("/issues/7", issue(7, "Fly", json!({}))).get("/milestones", milestones());
    let refused = [
        patch(vec![FieldEdit::text(field::AREA, "rocket\\Wings")], Vec::new()),
        patch(vec![FieldEdit::new(field::PRIORITY, Some(FieldValue::Number(1.0)))], Vec::new()),
        patch(vec![FieldEdit::text(field::STATE, "Resolved")], Vec::new()),
        patch(vec![FieldEdit::text(field::ITERATION, "v9")], Vec::new()),
        patch(vec![FieldEdit::text(field::TITLE, "Soar")], vec![LinkEdit::Item { rel: ItemRel::Related, id: 8 }]),
        Write::Delete { spot: spot(), rev: REV, typed: 7 },
        Write::Restore(spot()),
        Write::AttachFiles { spot: spot(), rev: REV, files: vec![Upload { name: "a.png".into(), bytes: vec![1].into(), url: None }] },
    ];
    for write in &refused {
        let error = send(&web, write).unwrap_err();
        assert!(matches!(error, WriteError::Setup(_)), "{error}");
        assert!(!error.to_string().contains("Azure"), "{error}");
    }
    assert!(web.changes().is_empty());
}

#[test]
fn a_description_that_the_editor_cannot_keep_is_not_overwritten() {
    let web = Web::default().get("/issues/7", issue(7, "Fly", json!({"body": "|a|\n|---|\n|1|"})));
    let error = send(&web, &patch(vec![FieldEdit::html(field::DESCRIPTION, "<p>x</p>")], Vec::new())).unwrap_err();
    assert!(error.to_string().contains("Edit it on GitHub"), "{error}");
    assert!(web.changes().is_empty());
}

#[test]
fn a_parent_is_a_sub_issue_link() {
    let web = Web::default().get("/issues/7", issue(7, "Fly", json!({}))).get("/issues/2", issue(2, "Space", json!({}))).on(
        Method::Post,
        "/issues/2/sub_issues",
        reply(201, json!({})),
    );
    send(&web, &patch(Vec::new(), vec![LinkEdit::Parent(Some(2))])).unwrap();
    let body = json!({"sub_issue_id": 9_000_000_007_u64, "replace_parent": true});
    assert_eq!(web.changes(), [(Method::Post, "/issues/2/sub_issues".to_owned(), body)]);

    let web = Web::default().get("/issues/7", issue(7, "Fly", json!({}))).get("/issues/7/parent", issue(2, "Space", json!({}))).on(
        Method::Delete,
        "/issues/2/sub_issue",
        reply(200, json!({})),
    );
    send(&web, &patch(Vec::new(), vec![LinkEdit::Parent(None)])).unwrap();
    assert_eq!(web.changes(), [(Method::Delete, "/issues/2/sub_issue".to_owned(), json!({"sub_issue_id": 9_000_000_007_u64}))]);
}

#[test]
fn a_second_step_that_fails_says_what_is_saved() {
    let web = Web::default()
        .get("/issues/7", issue(7, "Fly", json!({})))
        .get("/issues/2", issue(2, "Space", json!({})))
        .on(Method::Patch, "/issues/7", reply(200, issue(7, "Soar", json!({}))))
        .on(Method::Post, "/issues/2/sub_issues", reply(403, json!({"message": "no"})));
    let error = send(&web, &patch(vec![FieldEdit::text(field::TITLE, "Soar")], vec![LinkEdit::Parent(Some(2))])).unwrap_err();
    assert!(error.unsure() && error.to_string().contains("first part of the change is saved"), "{error}");
    assert!(!error.to_string().contains("Nothing was written"), "{error}");
}

#[test]
fn many_edits_stop_after_a_lost_one_and_look_before_they_go_on() {
    let one = |id: u32| ItemPatch {
        id,
        ..ItemPatch { place: place(), id, rev: REV, edits: vec![FieldEdit::text(field::STATE, "Closed")], links: Vec::new() }
    };
    let closed = json!({"state": "closed", "updated_at": "2026-01-06T00:00:00Z"});
    let web = Web::default()
        .get("/issues/7", issue(7, "Fly", json!({})))
        .get("/issues/7", issue(7, "Fly", closed.clone()))
        .get("/issues/8", issue(8, "Dig", json!({})))
        .on(Method::Patch, "/issues/7", reply(0, Value::Null))
        .on(Method::Patch, "/issues/8", reply(200, issue(8, "Dig", closed)));
    let patches = vec![one(7), one(8)];
    let Receipt::Items(rows) = send(&web, &Write::UpdateMany { patches: patches.clone(), before: Vec::new() }).unwrap() else { panic!() };
    assert!(matches!(rows[..], [Row::Unsure(_), Row::NotSent]), "{rows:?}");
    let Receipt::Items(rows) = send(&web, &Write::UpdateMany { patches, before: rows }).unwrap() else { panic!() };
    assert!(rows.iter().all(|r| r.done().is_some()), "{rows:?}");
    let sent: Vec<String> = web.changes().into_iter().map(|c| c.1).collect();
    assert_eq!(sent, ["/issues/7", "/issues/8"], "the lost one is there, so it is not sent again");
}

#[test]
fn a_new_issue_has_type_parent_and_criteria() {
    let web = Web::default().get("/orgs/acme/issue-types", json!([{"name": "Bug"}])).get("/issues/2", issue(2, "Space", json!({}))).on(
        Method::Post,
        "/issues",
        reply(201, issue(30, "Land", json!({"type": {"name": "Bug"}}))),
    );
    let edits = vec![
        FieldEdit::text(field::ITERATION, "rocket"),
        FieldEdit::text(field::AREA, "rocket"),
        FieldEdit::text(field::ASSIGNEE, "ana"),
        FieldEdit::tags(&["bug".into()]),
        FieldEdit::html(field::CRITERIA, "<ul><li>lands</li></ul>"),
    ];
    let items = vec![NewItem { parent: Some(2), ..new("Bug", edits) }, new("Task", Vec::new())];
    let Receipt::Items(rows) = send(&web, &Write::Create { place: place(), items, before: Vec::new() }).unwrap() else { panic!() };
    assert_eq!(rows[0].done().map(|i| (i.id, i.kind.as_str())), Some((30, "Bug")));
    let bodies: Vec<Value> = web.changes().into_iter().map(|c| c.2).collect();
    let first = json!({"title": "Land", "body": "Do **it**\n\n## Acceptance criteria\n\n- lands", "assignees": ["ana"], "labels": ["bug"],
        "type": "Bug", "parent_issue_id": 9_000_000_002_u64});
    assert_eq!(bodies, [first, json!({"title": "Land", "body": "Do **it**"})]);
}

#[test]
fn a_lost_new_issue_is_found_and_not_made_twice() {
    let now = xtstack_core::dates::iso(xtstack_core::dates::now());
    let made = issue(31, "Land", json!({"body": "Do **it**", "created_at": now, "user": {"login": "ana"}}));
    let web = Web::default().get("/issues", json!([made])).on(Method::Post, "/issues", reply(0, Value::Null));
    let items = vec![new("Issue", Vec::new())];
    let Receipt::Items(rows) = send(&web, &Write::Create { place: place(), items: items.clone(), before: Vec::new() }).unwrap() else {
        panic!()
    };
    assert!(matches!(rows[..], [Row::Unsure(_)]));
    let Receipt::Items(rows) = send(&web, &Write::Create { place: place(), items, before: rows }).unwrap() else { panic!() };
    assert_eq!(rows[0].done().map(|i| i.id), Some(31));
    assert_eq!(web.changes().len(), 1);
}

#[test]
fn nothing_is_made_when_one_new_issue_is_wrong() {
    let web = Web::default();
    let items = vec![new("Issue", Vec::new()), new("Issue", vec![FieldEdit::new(field::ESTIMATE, Some(FieldValue::Number(3.0)))])];
    let error = send(&web, &Write::Create { place: place(), items, before: Vec::new() }).unwrap_err();
    assert!(error.to_string().contains("no hours"), "{error}");
    assert!(web.changes().is_empty());
}

#[test]
fn comments_are_written_as_markdown_and_only_yours_change() {
    let mine = (1_u64 << 40) + 9;
    let web = Web::default()
        .get("/issues/7", issue(7, "Fly", json!({"comments": 2})))
        .get("/issues/7/comments", json!([comment(mine, "ana", "Mine"), comment(10, "bob", "Theirs")]))
        .on(Method::Post, "/issues/7/comments", reply(201, comment(11, "ana", "Hi @bob")))
        .on(Method::Patch, "/issues/comments/1099511627785", reply(200, comment(mine, "ana", "Better")))
        .on(Method::Delete, "/issues/comments/1099511627785", reply(204, Value::Null));
    let hello = "<p>Hi <a href=\"#\" data-vss-mention=\"version:2.0,bob\">@Bob</a></p>";
    let Receipt::Comment(made) = send(&web, &Write::Comment { spot: spot(), html: hello.into() }).unwrap() else { panic!() };
    assert_eq!((made.id, made.mine), (11, true));
    let edit = |comment: u32, version: u32| Write::EditComment { spot: spot(), comment, version, html: "<p>Better</p>".into() };
    send(&web, &edit(9, REV)).unwrap();
    assert_eq!(send(&web, &edit(9, REV - 1)).unwrap_err(), PlanError::Changed("comment").into());
    assert_eq!(send(&web, &edit(10, REV)).unwrap_err(), PlanError::NotYours.into());
    assert_eq!(send(&web, &Write::DeleteComment { spot: spot(), comment: 10 }).unwrap_err(), PlanError::NotYours.into());
    assert_eq!(send(&web, &Write::DeleteComment { spot: spot(), comment: 9 }).unwrap(), Receipt::Gone(9));
    let changes = web.changes();
    assert_eq!(changes.len(), 3);
    assert_eq!(changes[0].2, json!({"body": "Hi @bob"}));
    assert_eq!((changes[1].0, changes[1].2.clone()), (Method::Patch, json!({"body": "Better"})));
    assert_eq!((changes[2].0, changes[2].1.as_str()), (Method::Delete, "/issues/comments/1099511627785"));
}

#[test]
fn only_the_account_that_you_saw_writes() {
    let title = patch(vec![FieldEdit::text(field::TITLE, "Soar")], Vec::new());
    let mut both = found();
    both.connections.push(connection(ORG, "t-bob", "bob"));
    both.routes = vec![route("bob", "ana")];
    let web = Web::default().get("/issues/7", issue(7, "Fly", json!({})));
    let error = GitHub.write(&web, &both, &title, SystemTime::now()).unwrap_err();
    assert_eq!(error, PlanError::WrongAccount { project: "rocket".into(), account: "bob".into() }.into());
    let mut other = found();
    other.connections = vec![connection(ORG, "t-bob", "bob")];
    let error = GitHub.write(&web, &other, &title, SystemTime::now()).unwrap_err();
    assert!(matches!(error, WriteError::Ado(_)), "{error}");
    // The saved name says ana, and the token belongs to bob.
    other.connections = vec![connection(ORG, "t-bob", "ana")];
    assert!(GitHub.write(&web, &other, &title, SystemTime::now()).is_err());
    let old = SystemTime::now() - Duration::from_secs(16 * 60);
    assert_eq!(GitHub.write(&web, &found(), &title, old).unwrap_err(), WriteError::Expired);
    assert!(web.changes().is_empty());
}
