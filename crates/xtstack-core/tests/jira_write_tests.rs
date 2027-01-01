#[path = "support/jira_site.rs"]
mod jira;
mod support;

use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use jira::{Cut, EMAIL, ME, ORG, REV, found, issue, issues, person, place, said, site, status as state, writes};
use serde_json::{Value, json};
use support::{Fake, json as ok, status};
use xtstack_core::ado_http::client::{HttpResponse, Method, Transport};
use xtstack_core::connectors::connector::Connector;
use xtstack_core::connectors::jira::Jira;
use xtstack_core::data::write_dispatch::{Receipt, Row, Write};
use xtstack_core::data::write_edits::{FieldEdit, FieldValue, ItemPatch, ItemRel, LinkEdit, NewItem, Spot, field};
use xtstack_core::data::write_errors::{PlanError, WriteError};
use xtstack_core::model::{Person, Project, WorkItem};

const LATER: &str = "2026-01-05T09:20:00.000+0700";

fn send(web: &dyn Transport, write: &Write) -> Result<Receipt, WriteError> {
    Jira.write(web, &found(), write, SystemTime::now())
}

fn patch(edits: Vec<FieldEdit>) -> ItemPatch {
    ItemPatch { place: place(), id: 12, rev: REV, edits, links: Vec::new() }
}

fn linked(links: Vec<LinkEdit>) -> Write {
    Write::Update(ItemPatch { links, ..patch(Vec::new()) })
}

fn steps() -> HttpResponse {
    ok(json!({"transitions": [
        {"id": "31", "name": "Finish", "to": state("Done"), "fields": {}},
        {"id": "21", "name": "Back", "to": state("To Do"), "fields": {"resolution": {"required": true, "name": "Reason"}}},
    ]}))
}

/// KEY-12 as it is now, and as it is after the change.
fn web(after: Value) -> Fake {
    let mut later = json!({"updated": LATER});
    for (name, value) in after.as_object().unwrap() {
        later[name] = value.clone();
    }
    site(
        Fake::default()
            .on(Method::Get, "/issue/KEY-12?", ok(issue(12, json!({}))))
            .on(Method::Get, "/issue/KEY-12?", ok(issue(12, later)))
            .on(Method::Get, "/transitions", steps())
            .on(Method::Post, "/transitions", status(204))
            .on(Method::Put, "/issue/KEY-12", status(204))
            .on(Method::Get, "/board?projectKeyOrId=KEY", ok(json!({"isLast": true, "values": [{"id": 1, "name": "A", "type": "scrum"}]})))
            .on(
                Method::Get,
                "/board/1/sprint",
                ok(json!({"isLast": true, "values": [{"id": 5, "name": "Sprint 5", "state": "active"}, {"id": 6, "name": "Sprint 6", "state": "future"}]})),
            )
            .on(Method::Post, "/rest/agile/1.0/", status(204)),
    )
}

#[test]
fn fields_state_and_sprint_go_in_their_own_requests() {
    let after = json!({"summary": "New", "status": state("Done"), "priority": {"id": "p1"}, "timeestimate": 0,
        "customfield_10020": [{"id": 6, "name": "Sprint 6", "state": "future"}]});
    let web = web(after);
    let edits = vec![
        FieldEdit::text(field::TITLE, "New"),
        FieldEdit::text(field::STATE, "Done"),
        FieldEdit::new(field::PRIORITY, Some(FieldValue::Number(1.0))),
        FieldEdit::new(field::REMAINING, Some(FieldValue::Number(0.0))),
        FieldEdit::text(field::ITERATION, "Sprint 6"),
        // The issue has this one already.
        FieldEdit::tags(&["pay".into(), "web".into()]),
    ];
    let Receipt::Item { item, notes } = send(&web, &Write::Update(patch(edits))).unwrap() else { panic!() };
    assert_eq!((item.title.as_str(), item.state.as_str(), notes.len()), ("New", "Done", 0), "{notes:?}");
    assert_eq!(
        writes(&web),
        [
            (
                Method::Put,
                "/rest/api/3/issue/KEY-12".into(),
                json!({"fields": {"summary": "New", "priority": {"id": "p1"}, "timetracking": {"remainingEstimate": "0m"}}})
            ),
            (Method::Post, "/rest/api/3/issue/KEY-12/transitions".into(), json!({"transition": {"id": "31"}})),
            (Method::Post, "/rest/agile/1.0/sprint/6/issue".into(), json!({"issues": ["KEY-12"]})),
        ]
    );
}

#[test]
fn the_project_as_sprint_is_the_backlog() {
    let web = web(json!({"customfield_10020": null}));
    send(&web, &Write::Update(patch(vec![FieldEdit::text(field::ITERATION, "KEY")]))).unwrap();
    assert_eq!(writes(&web)[0].1, "/rest/agile/1.0/backlog/issue");
}

#[test]
fn a_change_of_somebody_else_stops_the_write() {
    let history = json!({"total": 1, "values": [{"created": "2026-01-05T02:20:00.000+0000", "author": person("712020:bob", "Bob"), "items": [
        {"field": "summary", "fieldId": "summary", "fromString": "Pay by card", "toString": "Pay by phone"},
    ]}]});
    let web =
        site(Fake::default().on(Method::Get, "/issue/KEY-12?", ok(issue(12, json!({"summary": "Pay by phone", "updated": LATER})))).on(
            Method::Get,
            "/changelog?",
            ok(history),
        ));
    let edits = vec![FieldEdit::text(field::TITLE, "Mine"), FieldEdit::text(field::STATE, "Done")];
    let Err(WriteError::Stale(stale)) = send(&web, &Write::Update(patch(edits))) else { panic!() };
    assert_eq!((stale.by.name.as_str(), stale.server.title.as_str()), ("Bob", "Pay by phone"));
    let title = &stale.changes[0];
    assert_eq!((title.before.as_deref(), title.now.as_str(), title.mine.as_deref()), (Some("Pay by card"), "Pay by phone", Some("Mine")));
    assert!(writes(&web).is_empty());
}

#[test]
fn a_state_that_the_workflow_does_not_allow_is_named_before_anything_is_sent() {
    for (wanted, why) in [("Blocked", "It can go to: Done, To Do."), ("To Do", "Reason")] {
        let web = web(json!({}));
        let edits = vec![FieldEdit::text(field::TITLE, "New"), FieldEdit::text(field::STATE, wanted)];
        match send(&web, &Write::Update(patch(edits))) {
            Err(WriteError::Setup(reason)) => assert!(reason.contains(why), "{reason}"),
            other => panic!("{other:?}"),
        }
        assert!(writes(&web).is_empty());
    }
}

#[test]
fn an_error_after_the_first_request_says_what_is_saved() {
    let base = site(
        Fake::default()
            .on(Method::Get, "/issue/KEY-12?", ok(issue(12, json!({}))))
            .on(Method::Get, "/transitions", steps())
            .on(Method::Post, "/transitions", status(400))
            .on(Method::Put, "/issue/KEY-12", status(204)),
    );
    let edits = vec![FieldEdit::text(field::TITLE, "New"), FieldEdit::text(field::STATE, "Done")];
    let Err(WriteError::Ado(error)) = send(&base, &Write::Update(patch(edits))) else { panic!() };
    assert!(error.unsure && error.hint.contains("Jira saved the fields, but not the state"), "{}", error.hint);
    assert!(!error.hint.contains("Nothing was written"), "{}", error.hint);
}

#[test]
fn a_lost_answer_is_not_sent_again() {
    let web = Cut { fake: web(json!({})), sent: Mutex::new(0) };
    let write = Write::Update(patch(vec![FieldEdit::text(field::TITLE, "New")]));
    let Err(WriteError::Ado(error)) = send(&web, &write) else { panic!() };
    assert!(error.unsure);
    assert_eq!(*web.sent.lock().unwrap(), 1);
}

#[test]
fn a_person_is_found_by_id_email_or_name() {
    let bob = || ok(json!([person("712020:bob", "Bob")]));
    let who = |id: &str, unique: &str, name: &str| Person { id: id.into(), unique: unique.into(), name: name.into() };
    for wanted in [who("712020:bob", "712020:bob", "Bob"), who("", "bob@example.com", "Bob")]
        .map(|w| FieldEdit::assignee(Some(w)))
        .into_iter()
        .chain([FieldEdit::text(field::ASSIGNEE, "Bob")])
    {
        let web = site(
            Fake::default()
                .on(Method::Get, "/user/assignable/search", bob())
                .on(Method::Get, "/issue/KEY-12?", ok(issue(12, json!({}))))
                .on(Method::Put, "/issue/KEY-12", status(204)),
        );
        send(&web, &Write::Update(patch(vec![wanted]))).unwrap();
        assert_eq!(writes(&web)[0].2, json!({"fields": {"assignee": {"accountId": "712020:bob"}}}));
    }
    let web = site(Fake::default().on(Method::Get, "/user/assignable/search", ok(json!([]))).on(
        Method::Get,
        "/issue/KEY-12?",
        ok(issue(12, json!({}))),
    ));
    let nobody = Write::Update(patch(vec![FieldEdit::text(field::ASSIGNEE, "Zed")]));
    assert!(matches!(send(&web, &nobody), Err(WriteError::Setup(_))));
    let me = Write::Update(patch(vec![FieldEdit::assignee(Some(who("", EMAIL, "Ann")))]));
    let Ok(Receipt::Item { notes, .. }) = send(&web, &me) else { panic!() };
    assert_eq!((notes.len(), writes(&web).len()), (1, 0), "the issue is mine already");
}

#[test]
fn a_label_with_a_space_is_refused() {
    let web = web(json!({}));
    let Err(WriteError::Setup(why)) = send(&web, &Write::Update(patch(vec![FieldEdit::tags(&["two words".into()])]))) else { panic!() };
    assert!(why.contains("two words"));
}

#[test]
fn links_are_made_and_removed() {
    let types = json!({"issueLinkTypes": [{"id": "1", "name": "Blocks", "inward": "is blocked by", "outward": "blocks"}]});
    let old = json!({"issuelinks": [{"id": "900", "type": {"id": "1", "name": "Blocks"}, "inwardIssue": {"key": "KEY-4"}}]});
    let web = || {
        site(
            Fake::default()
                .on(Method::Get, "/issue/KEY-12?", ok(issue(12, old.clone())))
                .on(Method::Get, "/issueLinkType", ok(types.clone()))
                .on(Method::Put, "/issue/KEY-12", status(204))
                .on(Method::Post, "/remotelink", ok(json!({"id": 1})))
                .on(Method::Delete, "/issueLink/900", status(204)),
        )
    };
    let first = web();
    let links = vec![
        LinkEdit::Item { rel: ItemRel::Predecessor, id: 4 },
        LinkEdit::Item { rel: ItemRel::Successor, id: 5 },
        LinkEdit::Item { rel: ItemRel::Predecessor, id: 6 },
        LinkEdit::Web { url: "https://example.com/a".into(), comment: "Spec".into() },
    ];
    send(&first, &linked(links)).unwrap();
    let add = |end: &str, key: &str| json!({"update": {"issuelinks": [{"add": {"type": {"id": "1"}, end: {"key": key}}}]}});
    let sent: Vec<Value> = writes(&first).into_iter().map(|w| w.2).collect();
    assert_eq!(
        sent,
        [add("outwardIssue", "KEY-5"), add("inwardIssue", "KEY-6"), json!({"object": {"url": "https://example.com/a", "title": "Spec"}}),],
        "KEY-4 is linked already"
    );

    let second = web();
    let url = "https://example.atlassian.net/rest/api/3/issueLink/900".to_owned();
    send(&second, &linked(vec![LinkEdit::Remove { rel: "System.LinkTypes.Dependency-Reverse".into(), url }])).unwrap();
    assert_eq!((writes(&second)[0].0, writes(&second)[0].1.as_str()), (Method::Delete, "/rest/api/3/issueLink/900"));
}

fn bug(title: &str) -> NewItem {
    NewItem {
        kind: "Bug".into(),
        title: title.into(),
        description: "<p>It <b>breaks</b></p>".into(),
        parent: Some(3),
        edits: Vec::new(),
        links: Vec::new(),
    }
}

fn create(items: Vec<NewItem>, before: Vec<Row<WorkItem>>) -> Write {
    Write::Create { place: place(), items, before }
}

#[test]
fn a_new_issue_gets_its_state_after_it_is_made() {
    let web = site(
        Fake::default()
            .on(Method::Post, "/transitions", status(204))
            .on(Method::Get, "/transitions", steps())
            .on(Method::Post, "/rest/api/3/issue", ok(json!({"id": "10030", "key": "KEY-30"})))
            .on(Method::Get, "/issue/KEY-30?", ok(issue(30, json!({"status": state("To Do")}))))
            .on(Method::Get, "/issue/KEY-30?", ok(issue(30, json!({"status": state("Done")})))),
    );
    let new = NewItem { edits: vec![FieldEdit::text(field::STATE, "Done")], ..bug("Broken") };
    let Receipt::Items(rows) = send(&web, &create(vec![new], Vec::new())).unwrap() else { panic!() };
    assert_eq!(rows[0].done().map(|i| (i.id, i.state.as_str())), Some((30, "Done")));
    let sent = writes(&web);
    assert_eq!(sent.len(), 2);
    let fields = &sent[0].2["fields"];
    assert_eq!(
        (&fields["project"]["key"], &fields["issuetype"]["id"], &fields["parent"]["key"]),
        (&json!("KEY"), &json!("11"), &json!("KEY-3"))
    );
    assert_eq!(fields["description"]["content"][0]["content"][1]["marks"][0]["type"], "strong");
    assert_eq!(sent[1].2, json!({"transition": {"id": "31"}}));
}

#[test]
fn a_create_without_an_answer_is_looked_for_before_it_is_sent_again() {
    let cut = Cut { fake: site(Fake::default()), sent: Mutex::new(0) };
    let Receipt::Items(rows) = send(&cut, &create(vec![bug("Broken")], Vec::new())).unwrap() else { panic!() };
    assert!(matches!(rows[0], Row::Unsure(_)));

    let made = issue(30, json!({"summary": "Broken", "issuetype": {"id": "11", "name": "Bug"}, "parent": {"key": "KEY-3"}}));
    let web = site(Fake::default().on(Method::Post, "/search/jql", issues(json!([made]))));
    let Receipt::Items(rows) = send(&web, &create(vec![bug("Broken")], rows)).unwrap() else { panic!() };
    assert_eq!(rows[0].done().map(|i| i.id), Some(30));
    assert!(writes(&web).is_empty());
}

fn talk(author: &str) -> Value {
    json!({"id": "7", "author": person(author, "X"), "body": said("Old"), "created": "2026-01-05T02:12:11.000+0000",
        "updated": "2026-01-05T02:12:11.000+0000", "visibility": {"type": "role", "value": "Admins"}})
}

#[test]
fn comments_are_added_changed_and_deleted_by_their_author() {
    let spot = || Spot { place: place(), id: 12 };
    let web = |author: &str| {
        site(
            Fake::default()
                .on(Method::Post, "/issue/KEY-12/comment", ok(talk(ME)))
                .on(Method::Get, "/comment/7", ok(talk(author)))
                .on(Method::Put, "/comment/7", ok(talk(author)))
                .on(Method::Delete, "/comment/7", status(204)),
        )
    };
    let mine = web(ME);
    assert!(matches!(send(&mine, &Write::Comment { spot: spot(), html: "<p>Hi</p>".into() }), Ok(Receipt::Comment(c)) if c.mine));
    let edit = |version| Write::EditComment { spot: spot(), comment: 7, version, html: "<p>New</p>".into() };
    assert!(send(&mine, &edit(REV)).is_ok());
    assert_eq!(send(&mine, &edit(REV - 5)), Err(PlanError::Changed("comment").into()));
    assert_eq!(send(&mine, &Write::DeleteComment { spot: spot(), comment: 7 }), Ok(Receipt::Gone(7)));
    let sent = writes(&mine);
    assert_eq!(sent.len(), 3);
    assert_eq!(sent[1].2, json!({"body": said("New"), "visibility": {"type": "role", "value": "Admins"}}));

    let other = web("712020:bob");
    assert_eq!(send(&other, &edit(REV)), Err(PlanError::NotYours.into()));
    assert_eq!(send(&other, &Write::DeleteComment { spot: spot(), comment: 7 }), Err(PlanError::NotYours.into()));
    assert!(writes(&other).is_empty());
}

#[test]
fn many_changes_give_one_row_each() {
    let web =
        site(Fake::default().on(Method::Get, "/issue/KEY-12?", ok(issue(12, json!({})))).on(Method::Put, "/issue/KEY-12", status(204)));
    let one = patch(vec![FieldEdit::text(field::TITLE, "New")]);
    let gone = ItemPatch { id: 99, ..one.clone() };
    let Receipt::Items(rows) = send(&web, &Write::UpdateMany { patches: vec![one, gone], before: Vec::new() }).unwrap() else { panic!() };
    assert!(matches!(rows.as_slice(), [Row::Done(_), Row::Failed(_)]), "{rows:?}");
}

#[test]
fn what_jira_has_not_is_refused_without_a_request() {
    let web = Fake::default();
    let spot = Spot { place: place(), id: 12 };
    let Err(WriteError::Setup(why)) = send(&web, &Write::Delete { spot: spot.clone(), rev: REV, typed: 12 }) else { panic!() };
    assert!(why.contains("cannot come back"));
    assert!(matches!(send(&web, &Write::AttachFiles { spot, rev: REV, files: Vec::new() }), Err(WriteError::Setup(_))));
    let old = SystemTime::now() - Duration::from_secs(24 * 60 * 60);
    let write = Write::Update(patch(vec![FieldEdit::text(field::TITLE, "New")]));
    assert_eq!(Jira.write(&web, &found(), &write, old), Err(WriteError::Expired));
    let stranger = Project { account: "eve@example.com".into(), ..place() };
    let write = Write::Update(ItemPatch { place: stranger, ..patch(vec![FieldEdit::text(field::TITLE, "New")]) });
    let error = send(&web, &write).unwrap_err().to_string();
    assert!(!error.contains(ORG) || error.contains("KEY"), "{error}");
    assert!(web.urls().is_empty());
}
