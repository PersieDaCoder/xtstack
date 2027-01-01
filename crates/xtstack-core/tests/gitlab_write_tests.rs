use std::time::{Duration, SystemTime};

use gitlab_samples::*;
use serde_json::{Value, json};
use support::{Fake, json as reply, status};
use xtstack_core::accounts::account_book::Place;
use xtstack_core::accounts::credentials::Import;
use xtstack_core::ado_http::client::Method::{Delete, Get, Post, Put};
use xtstack_core::connectors::dispatch;
use xtstack_core::data::write_dispatch::{Receipt, Row, Write};
use xtstack_core::data::write_edits::*;
use xtstack_core::data::write_errors::{PlanError, WriteError};
use xtstack_core::model::Person;

#[path = "support/gitlab_samples.rs"]
mod gitlab_samples;
mod support;

const LATER: &str = "2026-05-04T10:05:00.000Z";

fn spot(id: u32) -> Spot {
    Spot { place: place(), id }
}

fn patch(edits: Vec<FieldEdit>) -> ItemPatch {
    ItemPatch { place: place(), id: 5, rev: REV, edits, links: Vec::new() }
}

fn person(value: &Value) -> Person {
    Person { id: value["id"].to_string(), name: value["name"].as_str().unwrap().into(), unique: value["username"].as_str().unwrap().into() }
}

fn item(receipt: Result<Receipt, WriteError>) -> (xtstack_core::model::WorkItem, Vec<String>) {
    match receipt {
        Ok(Receipt::Item { item, notes }) => (*item, notes),
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_edit_sends_only_what_changed_and_keeps_the_other_assignee() {
    let saved = json!({
        "title": "Login fails on Safari", "state": "closed", "updated_at": LATER, "labels": ["team::web", "urgent"],
        "assignees": [{"id": 9, "username": "ola", "name": "Ola Berg"}, kim()], "milestone": {"id": 62, "title": "Sprint 5"},
        "due_date": null, "description": "Steps **here**\n\nMore"
    });
    let fake = signed()
        .on(Get, "/milestones", reply(json!([{"id": 62, "title": "Sprint 5", "state": "active"}])))
        .on(Get, "Fweb/issues/5", reply(with(issue(5), json!({"lock_version": 4}))))
        .on(Put, "Fweb/issues/5", reply(with(issue(5), saved)));
    let edits = vec![
        FieldEdit::text(field::TITLE, "Login fails on Safari"),
        FieldEdit::text(field::STATE, "Closed"),
        FieldEdit::assignee(Some(Person { id: "9".into(), name: "Ola Berg".into(), unique: "ola".into() })),
        FieldEdit::text(field::ITERATION, "Sprint 5"),
        FieldEdit::tags(&["team::web".into(), "urgent".into()]),
        FieldEdit::new(field::FINISH, None),
        FieldEdit::html(field::DESCRIPTION, "<p>Steps <strong>here</strong></p><p>More</p>"),
    ];
    let (saved, notes) = item(write(&fake, &Write::Update(patch(edits))));
    assert_eq!((saved.state.as_str(), saved.rev > REV), ("Closed", true));
    assert_eq!(notes, Vec::<String>::new());
    let expected = json!({
        "title": "Login fails on Safari", "state_event": "close", "assignee_ids": [9, 8], "milestone_id": 62,
        "add_labels": "urgent", "remove_labels": "bug", "due_date": "", "description": "Steps **here**\n\nMore", "lock_version": 4
    });
    assert_eq!(sent(&fake), [(Put, "/issues/5".to_owned(), expected)]);
}

#[test]
fn an_edit_that_changes_nothing_sends_nothing() {
    let fake = signed().on(Get, "Fweb/issues/5", reply(issue(5)));
    let edits = vec![
        FieldEdit::text(field::TITLE, "Login fails"),
        FieldEdit::text(field::STATE, "Open"),
        FieldEdit::assignee(Some(person(&sam()))),
    ];
    let (_, notes) = item(write(&fake, &Write::Update(patch(edits))));
    assert_eq!(notes, ["the item already has these values"]);
    assert!(sent(&fake).is_empty());
}

#[test]
fn an_issue_that_changed_is_not_overwritten() {
    let fake = signed()
        .on(Get, "/issues/5/notes", reply(json!([note(1, kim(), "changed title")])))
        .on(Get, "/issues/5/resource_state_events", reply(json!([])))
        .on(Get, "Fweb/issues/5", reply(with(issue(5), json!({"title": "Theirs", "updated_at": LATER}))));
    let error = write(&fake, &Write::Update(patch(vec![FieldEdit::text(field::TITLE, "Mine")]))).unwrap_err();
    let WriteError::Stale(stale) = error else { panic!("{error:?}") };
    assert_eq!(
        (stale.by.name.as_str(), stale.changes[0].now.as_str(), stale.changes[0].mine.as_deref()),
        ("Kim Roe", "Theirs", Some("Mine"))
    );
    assert!(sent(&fake).is_empty());
}

#[test]
fn a_change_between_the_read_and_the_write_is_seen() {
    let fake = signed()
        .on(Get, "Fweb/issues/5", reply(with(issue(5), json!({"lock_version": 4}))))
        .on(Get, "Fweb/issues/5", reply(with(issue(5), json!({"lock_version": 5, "updated_at": LATER}))))
        .on(Put, "Fweb/issues/5", status(409));
    let title = FieldEdit::text(field::TITLE, "Mine");
    assert!(matches!(write(&fake, &Write::Update(patch(vec![title.clone()]))), Err(WriteError::Stale(_))));

    // GitLab can have saved the state already, so the answer does not say that nothing was written.
    let fake = signed().on(Get, "Fweb/issues/5", reply(with(issue(5), json!({"lock_version": 4})))).on(Put, "Fweb/issues/5", status(409));
    let error = write(&fake, &Write::Update(patch(vec![title, FieldEdit::text(field::STATE, "Closed")]))).unwrap_err();
    assert!(error.unsure(), "{error}");
}

#[test]
fn a_write_is_sent_once_and_an_unknown_result_is_unsure() {
    let title = || FieldEdit::text(field::TITLE, "Mine");
    let fake = signed().on(Get, "Fweb/issues/5", reply(issue(5))).on(Put, "Fweb/issues/5", status(502));
    let batch = |before| Write::UpdateMany { patches: vec![patch(vec![title()])], before };
    let Ok(Receipt::Items(rows)) = write(&fake, &batch(Vec::new())) else { panic!() };
    assert!(matches!(&rows[0], Row::Unsure(error) if error.unsure()));
    assert_eq!(sent(&fake).len(), 1);

    let fake = signed().on(Get, "Fweb/issues/5", reply(with(issue(5), json!({"title": "Mine", "updated_at": LATER}))));
    let Ok(Receipt::Items(rows)) = write(&fake, &batch(rows)) else { panic!() };
    assert!(rows[0].done().is_some(), "it was saved the first time");
    assert!(sent(&fake).is_empty());
}

#[test]
fn a_field_that_gitlab_does_not_have_stops_before_the_first_write() {
    let fake = signed().on(Get, "Fweb/issues/5", reply(issue(5)));
    for edit in [FieldEdit::text(field::PRIORITY, "1"), FieldEdit::text(field::SEVERITY, "low"), FieldEdit::text(field::STATE, "Doing")] {
        let error = write(&fake, &Write::Update(patch(vec![edit]))).unwrap_err();
        assert!(matches!(error, WriteError::Plan(PlanError::BadField(_) | PlanError::BadValue(_))), "{error:?}");
    }
    let parent = ItemPatch { links: vec![LinkEdit::Parent(Some(3))], ..patch(Vec::new()) };
    assert!(matches!(write(&fake, &Write::Update(parent)), Err(WriteError::Setup(_))));
    assert!(sent(&fake).is_empty());
}

#[test]
fn only_the_chosen_account_writes_and_only_for_a_short_time() {
    let fake = signed().on(Get, "Fweb/issues/5", reply(issue(5)));
    let change = Write::Update(patch(vec![FieldEdit::text(field::TITLE, "Mine")]));
    let old = SystemTime::now() - Duration::from_secs(16 * 60);
    assert_eq!(dispatch::write(&fake, &found(), &change, old), Err(WriteError::Expired));
    let route = Place { org: ORG.into(), project: "web".into(), work: Some("kim".into()), code: None, confirmed: true };
    let other = Import { routes: vec![route], ..found() };
    let error = dispatch::write(&fake, &other, &change, SystemTime::now()).unwrap_err();
    assert!(matches!(error, WriteError::Plan(PlanError::WrongAccount { .. })), "{error:?}");
    assert!(fake.urls().is_empty());
}

#[test]
fn links_are_added_and_removed_with_their_own_requests() {
    let old = with(issue(6), json!({"link_type": "relates_to", "issue_link_id": 77}));
    let fake = signed()
        .on(Get, "/issues/5/links", reply(json!([old])))
        .on(Get, "Fweb/issues/5", reply(issue(5)))
        .on(Post, "/issues/5/links", reply(json!({})))
        .on(Delete, "/issues/5/links/77", status(204));
    let links = vec![
        LinkEdit::Item { rel: ItemRel::Related, id: 6 },
        LinkEdit::Item { rel: ItemRel::Successor, id: 8 },
        LinkEdit::Remove { rel: ItemRel::Related.name().into(), url: "https://git.example.org/team/apps/web/-/issues/6".into() },
    ];
    item(write(&fake, &Write::Update(ItemPatch { links, ..patch(Vec::new()) })));
    let body = json!({"target_project_id": 31, "target_issue_iid": 8, "link_type": "blocks"});
    assert_eq!(sent(&fake), [(Post, "/issues/5/links".to_owned(), body), (Delete, "/issues/5/links/77".to_owned(), Value::Null)]);
}

fn new_item(title: &str) -> NewItem {
    NewItem {
        kind: "Incident".into(),
        title: title.into(),
        description: "<p>It <em>stops</em></p><p>/close</p>".into(),
        edits: vec![
            FieldEdit::assignee(Some(person(&kim()))),
            FieldEdit::tags(&["bug".into(), "ops".into()]),
            FieldEdit::text(field::SEVERITY, "high"),
        ],
        parent: None,
        links: Vec::new(),
    }
}

#[test]
fn a_new_issue_runs_no_command_and_a_lost_one_is_found_again() {
    let fake = signed().on(Post, "Fweb/issues", reply(with(issue(40), json!({"title": "One"})))).on(Post, "Fweb/issues", status(504));
    let items = vec![new_item("One"), new_item("Two")];
    let make = |before| Write::Create { place: place(), items: items.clone(), before };
    let Ok(Receipt::Items(rows)) = write(&fake, &make(Vec::new())) else { panic!() };
    assert_eq!(rows[0].done().map(|i| i.id), Some(40));
    assert!(matches!(rows[1], Row::Unsure(_)));
    let expected = json!({
        "title": "One", "issue_type": "incident", "description": "It *stops*\n\n\\/close", "assignee_id": 8, "labels": "bug,ops", "severity": "high"
    });
    assert_eq!(sent(&fake)[0], (Post, "/issues".to_owned(), expected));
    assert_eq!(sent(&fake).len(), 2);

    let made = with(issue(41), json!({"title": "Two", "issue_type": "incident"}));
    let fake = signed().on(
        Get,
        "/issues?scope=all&state=all&author_id=7",
        reply(json!([with(made.clone(), json!({"iid": 39, "title": "Two more"})), made])),
    );
    let Ok(Receipt::Items(rows)) = write(&fake, &make(rows)) else { panic!() };
    assert_eq!(rows[1].done().map(|i| i.id), Some(41));
    assert!(sent(&fake).is_empty(), "it is not made twice");
}

#[test]
fn a_new_issue_without_its_link_is_not_made_again() {
    let fake = signed().on(Post, "/issues/40/links", status(403)).on(Post, "Fweb/issues", reply(issue(40)));
    let new = NewItem { links: vec![LinkEdit::Item { rel: ItemRel::Related, id: 6 }], ..new_item("One") };
    let Ok(Receipt::Items(rows)) = write(&fake, &Write::Create { place: place(), items: vec![new], before: Vec::new() }) else { panic!() };
    assert!(matches!(&rows[0], Row::Unsure(error) if error.to_string().contains("#40 was created")), "{rows:?}");
}

#[test]
fn comments_are_written_as_markdown_and_only_yours_can_change() {
    let mine = with(note(9_000_000_001, sam(), "Old **text**"), json!({"updated_at": CHANGED}));
    let id = (9_000_000_001_u64 & u64::from(u32::MAX)) as u32;
    let fake = signed()
        .on(Get, "/issues/5/notes", reply(json!([mine, note(8, kim(), "Theirs")])))
        .on(Post, "/issues/5/notes", reply(note(10, sam(), "Hi")))
        .on(Put, "/issues/5/notes/9000000001", reply(note(9_000_000_001, sam(), "New")))
        .on(Delete, "/issues/5/notes/9000000001", status(204));
    let html = "<p>See <a href=\"https://example.org/a\">this</a></p><p>/assign @kim</p>";
    let Ok(Receipt::Comment(new)) = write(&fake, &Write::Comment { spot: spot(5), html: html.into() }) else { panic!() };
    assert!(new.mine);
    let edit = |comment, version| Write::EditComment { spot: spot(5), comment, version, html: "<p>New</p>".into() };
    assert_eq!(write(&fake, &edit(8, 0)), Err(PlanError::NotYours.into()));
    assert_eq!(write(&fake, &edit(id, REV - 1)), Err(PlanError::Changed("comment").into()));
    assert!(matches!(write(&fake, &edit(id, REV)), Ok(Receipt::Comment(_))));
    assert_eq!(write(&fake, &Write::DeleteComment { spot: spot(5), comment: id }), Ok(Receipt::Gone(id)));
    let changes = sent(&fake);
    assert_eq!(changes[0].2, json!({"body": "See [this](https://example.org/a)\n\n\\/assign @kim"}));
    assert_eq!(changes.iter().map(|c| c.0).collect::<Vec<_>>(), [Post, Put, Delete]);
}

#[test]
fn files_are_uploaded_first_and_then_named_in_the_description() {
    let fake = signed()
        .on(Post, "Fweb/uploads", reply(json!({"url": "/uploads/abc123/shot.png", "alt": "shot"})))
        .on(Get, "Fweb/issues/5", reply(issue(5)))
        .on(Put, "Fweb/issues/5", reply(with(issue(5), json!({"updated_at": LATER}))));
    let file = Upload { name: "shot.png".into(), bytes: b"\x89PNG".as_slice().into(), url: None };
    let change = Write::AttachFiles { spot: spot(5), rev: REV, files: vec![file.clone()] };
    item(write(&fake, &change));
    let upload = fake.seen.lock().unwrap().iter().find(|r| r.method == Post).cloned().unwrap();
    let body = String::from_utf8_lossy(upload.body.as_deref().unwrap()).into_owned();
    assert!(body.contains("name=\"file\"; filename=\"shot.png\"") && body.contains("PNG"), "{body}");
    assert!(upload.headers.iter().any(|h| h.0 == "Content-Type" && h.1.starts_with("multipart/form-data; boundary=")));
    let words = json!({"description": "Steps **here**\n\n![shot.png](/uploads/abc123/shot.png)"});
    assert_eq!(sent(&fake)[1], (Put, "/issues/5".to_owned(), words));

    // The issue changed in the meantime: the file is sent, and the next try does not send it again.
    let fake = signed().on(Post, "Fweb/uploads", reply(json!({"url": "/uploads/abc123/shot.png"}))).on(
        Get,
        "Fweb/issues/5",
        reply(with(issue(5), json!({"updated_at": LATER}))),
    );
    let Err(WriteError::NotAttached { files, cause }) = write(&fake, &change) else { panic!() };
    assert!(matches!(*cause, WriteError::Stale(_)));
    assert_eq!(files[0].url.as_deref(), Some("https://git.example.org/team/apps/web/uploads/abc123/shot.png"));
}

#[test]
fn an_issue_is_never_deleted_for_good() {
    let fake = Fake::default();
    let error = write(&fake, &Write::Delete { spot: spot(5), rev: REV, typed: 5 }).unwrap_err();
    assert!(matches!(&error, WriteError::Setup(reason) if reason.starts_with("GitLab has no recycle bin")), "{error}");
    assert!(fake.urls().is_empty());
}
