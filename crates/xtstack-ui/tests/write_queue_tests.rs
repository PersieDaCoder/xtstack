mod support;

use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use rune::{Key, Mods, TextEdit};
use support::Page;
use xtstack_core::ado_http::client::{AdoError, ErrorKind};
use xtstack_core::data::write_dispatch::{Receipt, ReviewReport, Row, Write};
use xtstack_core::data::write_edits::{FieldEdit, FieldValue, Note, NoteTarget, Review, Spot, field};
use xtstack_core::data::write_errors::{NewPush, ServerChange, Stale, WriteError};
use xtstack_core::model::{Hours, KindInfo, Person, Project, Side, ThreadStatus, Vote, WorkItem};
use xtstack_ui::app::{App, Mode, Screen};
use xtstack_ui::demo;

type Sent = Arc<Mutex<Vec<(u32, Write, SystemTime)>>>;

thread_local! {
    static SENT: Sent = Sent::default();
}

fn live() -> App {
    let mut app = App::empty(Mode::Live);
    app.receive(demo::snapshot());
    app.keyring.book = demo::book();
    app.keyring.loaded = true;
    for (org, project) in [("north-demo", "orchard"), ("river-demo", "lantern"), ("summit-demo", "compass")] {
        let kinds: Vec<KindInfo> = ["User Story", "Task", "Bug", "Feature", "Epic"].map(demo::kind).into();
        app.library.kinds.insert((org.into(), project.into()), kinds);
    }
    app.screen = Screen::Work;
    let sent = SENT.with(Clone::clone);
    app.out.writer = Some(Arc::new(move |ticket, write, at| sent.lock().unwrap().push((ticket, write, at))));
    app
}

fn page() -> Page {
    SENT.with(|s| s.lock().unwrap().clear());
    Page::new(live, true)
}

fn sent() -> Vec<Write> {
    SENT.with(|s| s.lock().unwrap().iter().map(|s| s.1.clone()).collect())
}

fn last() -> Write {
    sent().pop().expect("nothing was sent")
}

fn answer(page: &mut Page, result: Result<Receipt, WriteError>) {
    let ticket = SENT.with(|s| s.lock().unwrap().last().unwrap().0);
    page.rt.update(|s, tx| s.receive_write(ticket, result, tx));
    page.settle();
}

fn ado_error() -> AdoError {
    AdoError {
        kind: ErrorKind::Network,
        status: None,
        account: "alex".into(),
        org: "north-demo".into(),
        key: "work".into(),
        operation: "save",
        target: "item".into(),
        hint: "no reply".into(),
        retry_after: None,
        unsure: true,
    }
}

fn lost() -> WriteError {
    WriteError::Ado(Box::new(ado_error()))
}

fn choose(page: &mut Page) -> WorkItem {
    let first = page.rt.state.items.iter().position(|i| i.state == "Active" && i.kind == "Task" && i.remaining_work.is_some()).unwrap();
    page.rt.update(|s, _| s.select_item(first));
    page.settle();
    page.rt.state.items[first].clone()
}

fn set_remaining(page: &mut Page, hours: &str) {
    page.click("edit-remaining");
    page.cmd(Key::Command('a'));
    page.typed(hours);
}

fn saved(item: &WorkItem) -> WorkItem {
    WorkItem { rev: item.rev + 1, remaining_work: Hours::new(6.0), account: "alex.demo@example.com".into(), ..item.clone() }
}

#[test]
fn an_update_sends_only_the_changed_fields_as_the_writer() {
    let mut page = page();
    let item = choose(&mut page);
    set_remaining(&mut page, "6");
    page.click("review-changes");
    assert!(page.under("review-dialog").contains(&format!("Writing as alex.demo@example.com to {}", item.org)));
    page.press(Key::Enter, Mods::default());
    assert!(sent().is_empty(), "plain Enter must not send");
    page.click("review-confirm");
    let Write::Update(patch) = last() else { panic!("{:?}", last()) };
    assert_eq!(patch.place, Project { org: item.org.clone(), project: item.project.clone(), account: "alex.demo@example.com".into() });
    assert_eq!((patch.id, patch.rev), (item.id, item.rev));
    assert_eq!(patch.edits, [FieldEdit::hours(field::REMAINING, Hours::new(6.0))]);
    assert!(page.has("sending") && page.disabled("review-confirm"));
    page.cmd(Key::Enter);
    page.press(Key::Escape, Mods::default());
    assert_eq!(sent().len(), 1);
    assert!(page.has("review-dialog"));
    answer(&mut page, Ok(Receipt::Item { item: Box::new(saved(&item)), notes: Vec::new() }));
    assert!(
        !page.has("review-dialog") && page.under("notice").contains(&format!("Saved {} {}, revision {}.", item.org, item.id, item.rev + 1))
    );
    let index = page.rt.state.items.iter().position(|i| i.id == item.id && i.org == item.org).unwrap();
    assert_eq!((page.rt.state.items[index].rev, page.rt.state.items[index].account.as_str()), (item.rev + 1, item.account.as_str()));
    assert!(page.rt.state.pending().is_empty());
}

#[test]
fn an_unconfirmed_account_blocks_the_send_until_it_is_confirmed() {
    let mut page = page();
    let item = choose(&mut page);
    page.rt.update(|s, _| {
        let mut place = s.keyring.book.place(&item.org, &item.project).unwrap().clone();
        place.confirmed = false;
        s.keyring.book.route(place);
    });
    set_remaining(&mut page, "6");
    page.click("review-changes");
    assert!(page.has("confirm-pen-0") && page.disabled("review-confirm"));
    page.cmd(Key::Enter);
    assert!(sent().is_empty());
}

#[test]
fn a_stale_reply_shows_three_values_and_keeps_the_draft() {
    let mut page = page();
    let item = choose(&mut page);
    set_remaining(&mut page, "6");
    page.click("review-changes");
    page.click("review-confirm");
    let server = WorkItem { rev: item.rev + 2, remaining_work: Hours::new(9.0), title: "Server title".into(), ..item.clone() };
    let change = ServerChange { field: field::REMAINING.into(), before: Some("4".into()), now: "9".into(), mine: Some("6".into()) };
    let by = Person { id: "1".into(), name: "Kim Example".into(), unique: "kim@example.com".into() };
    let stale = Stale { server, assignee: None, by, when: "2026-12-25T08:00:00Z".into(), changes: vec![change] };
    answer(&mut page, Err(WriteError::Stale(Box::new(stale))));
    let dialog = page.under("review-dialog");
    assert!(
        dialog.contains("Kim Example") && page.under("change-remaining").contains('9') && page.under("change-remaining").contains('6'),
        "{dialog}"
    );
    assert!(dialog.contains("Server title"));
    page.click("review-rebase");
    page.click("review-confirm");
    let Write::Update(patch) = last() else { panic!() };
    assert_eq!((patch.rev, patch.edits.len(), sent().len()), (item.rev + 2, 1, 2));
}

#[test]
fn an_unsure_update_is_checked_before_it_is_sent_again() {
    let mut page = page();
    let item = choose(&mut page);
    set_remaining(&mut page, "6");
    page.click("review-changes");
    page.click("review-confirm");
    let Write::Update(first) = last() else { panic!() };
    answer(&mut page, Err(lost()));
    assert!(page.under("send-error").contains("never writes it twice"));
    assert_eq!(page.rt.state.draft.as_ref().unwrap().remaining.text, "6");
    page.click("review-confirm");
    assert_eq!(last(), Write::UpdateMany { patches: vec![first], before: vec![Row::Unsure(lost())] });
    answer(&mut page, Ok(Receipt::Items(vec![Row::Done(saved(&item))])));
    assert!(!page.has("review-dialog") && page.rt.state.pending().is_empty());
}

#[test]
fn an_expired_reply_asks_for_a_new_check() {
    let mut page = page();
    choose(&mut page);
    set_remaining(&mut page, "6");
    page.click("review-changes");
    page.click("review-confirm");
    answer(&mut page, Err(WriteError::Expired));
    assert!(page.has("expired") && !page.has("review-confirm"));
    page.click("review-rebuild");
    page.click("review-confirm");
    assert_eq!(sent().len(), 2);
}

#[test]
fn the_send_time_is_the_time_of_the_review() {
    let mut page = page();
    choose(&mut page);
    set_remaining(&mut page, "6");
    page.click("review-changes");
    page.rt.update(|s, _| s.skew = Duration::from_secs(600));
    page.click("review-confirm");
    let at = SENT.with(|s| s.lock().unwrap()[0].2);
    let age = SystemTime::now().duration_since(at).unwrap().as_secs();
    assert!((600..620).contains(&age), "{age}");
}

#[test]
fn a_delete_sends_the_typed_id_and_can_be_restored() {
    let mut page = page();
    let item = choose(&mut page);
    page.click("delete-item");
    page.typed(&item.id.to_string());
    page.click("delete-confirm");
    let spot = Spot {
        place: Project { org: item.org.clone(), project: item.project.clone(), account: "alex.demo@example.com".into() },
        id: item.id,
    };
    assert_eq!(last(), Write::Delete { spot: spot.clone(), rev: item.rev, typed: item.id });
    let before = page.rt.state.visible.len();
    answer(&mut page, Ok(Receipt::Gone(item.id)));
    assert_eq!(page.rt.state.visible.len(), before - 1);
    page.click("notice-act");
    assert!(page.under("plan-dialog").contains("Writing as alex.demo@example.com"));
    page.press(Key::Enter, Mods::default());
    if !page.has("plan-dialog") {
        page.rt.update(|s, _| s.plan_restore(spot.clone(), item.title.clone()));
        page.settle();
    }
    page.click("plan-confirm");
    assert_eq!(last(), Write::Restore(spot));
    answer(&mut page, Ok(Receipt::Restored(item.id)));
    assert_eq!(page.rt.state.visible.len(), before);
}

#[test]
fn a_failed_delete_keeps_the_item() {
    let mut page = page();
    let item = choose(&mut page);
    page.click("delete-item");
    page.typed(&item.id.to_string());
    page.click("delete-confirm");
    let before = page.rt.state.visible.len();
    answer(&mut page, Err(lost()));
    assert_eq!(page.rt.state.visible.len(), before);
    assert!(page.has("delete-dialog") && page.has("send-error"));
}

#[test]
fn a_create_sends_the_form_and_a_retry_looks_first() {
    let mut page = page();
    page.rt.update(|s, tx| {
        s.choose_project("north-demo/Orchard");
        s.start_new_item(tx);
    });
    page.settle();
    page.typed("Add a button");
    page.rt.update(|s, _| {
        let form = s.create.as_mut().unwrap();
        form.description = TextEdit::new("Goal: test").rich();
        form.estimate = TextEdit::new("4");
    });
    page.cmd(Key::Enter);
    assert!(page.under("create-review-dialog").contains("Writing as alex.demo@example.com to north-demo"));
    page.cmd(Key::Enter);
    let Write::Create { place, items, before } = last() else { panic!("{:?}", last()) };
    assert_eq!((place.account.as_str(), items.len(), before.len()), ("alex.demo@example.com", 1, 0));
    let new = &items[0];
    assert_eq!((new.kind.as_str(), new.title.as_str()), ("Task", "Add a button"));
    assert!(new.description.contains("Goal: test"));
    let value = |name: &str| new.edits.iter().find(|e| e.field == name).and_then(|e| e.value.clone());
    assert_eq!((value(field::ESTIMATE), value(field::REMAINING)), (Some(FieldValue::Number(4.0)), Some(FieldValue::Number(4.0))));
    assert!(value(field::ITERATION).is_some() && value(field::AREA).is_some());
    answer(&mut page, Ok(Receipt::Items(vec![Row::Unsure(lost())])));
    assert!(page.has("create-review-dialog") && page.under("create-confirm").to_lowercase().contains("check and create"));
    page.click("create-confirm");
    let Write::Create { before, .. } = last() else { panic!() };
    assert_eq!(before, [Row::Unsure(lost())]);
    let item = WorkItem { id: 990_001, rev: 1, title: "Add a button".into(), kind: "Task".into(), ..page.rt.state.items[0].clone() };
    answer(&mut page, Ok(Receipt::Items(vec![Row::Done(item)])));
    assert!(!page.has("create-review-dialog") && page.under("notice").contains("Created Task 990001"));
    page.click("notice-act");
    assert_eq!(page.rt.state.screen, Screen::Item);
}

fn open_review(page: &mut Page) {
    page.rt.update(|s, tx| {
        s.go(Screen::PrList);
        let index = s.pr_visible[0];
        let key = s.pr_key(index);
        s.open_pr_key(&key);
        let detail = demo::detail(s.open_pr.as_ref().unwrap());
        s.receive_detail(&key, Ok(detail));
        let range = xtstack_kit::base::diff::LineRange {
            file: 0,
            start: xtstack_kit::base::diff::LineRef::new(xtstack_kit::base::diff::Side::New, 19),
            end: xtstack_kit::base::diff::LineRef::new(xtstack_kit::base::diff::Side::New, 20),
        };
        s.start_compose(xtstack_ui::app::Target::Lines(range), tx);
        s.compose.as_mut().unwrap().body = TextEdit::new("Is this right?");
        s.add_to_draft();
        s.start_compose(xtstack_ui::app::Target::Reply(1), tx);
        s.compose.as_mut().unwrap().body = TextEdit::new("Thanks");
        s.add_to_draft();
        s.set_vote(Vote::Waiting);
    });
    page.settle();
}

#[test]
fn a_review_sends_notes_and_vote_as_the_code_account() {
    let mut page = page();
    open_review(&mut page);
    page.click("submit-review");
    assert!(page.under("submit-dialog").contains("Writing as robin.demo@example.com"));
    page.click("submit-confirm");
    let state = &page.rt.state;
    let detail = state.detail.as_ref().unwrap();
    let line = detail.files[0].new_text.lines().nth(19).unwrap();
    let path = detail.files[0].path.clone();
    let expected = Review {
        pr: state.open_pr.as_ref().unwrap().key().acting_as("robin.demo@example.com"),
        seen: 3,
        compared_from: None,
        notes: vec![
            Note {
                target: NoteTarget::Lines { path, side: Side::New, first: 19, last: 20, last_width: line.encode_utf16().count() as u32 },
                text: "Is this right?".into(),
            },
            Note { target: NoteTarget::Reply(1), text: "Thanks".into() },
        ],
        vote: Some(Vote::Waiting),
        before: None,
    };
    assert_eq!(last(), Write::Review(expected));
    answer(&mut page, Ok(Receipt::Review(ReviewReport { notes: vec![Row::Done(41), Row::Unsure(lost())], vote: Some(Row::NotSent) })));
    assert_eq!(page.rt.state.drafts.len(), 1);
    assert!(page.under("send-error").contains("1 of 2 comments are sent"));
    page.click("submit-confirm");
    let Write::Review(again) = last() else { panic!() };
    assert_eq!((again.notes.len(), again.before), (1, Some(ReviewReport { notes: vec![Row::Unsure(lost())], vote: None })));
    answer(&mut page, Ok(Receipt::Review(ReviewReport { notes: vec![Row::Done(1)], vote: Some(Row::Done(Vote::Waiting)) })));
    let state = &page.rt.state;
    assert!(state.submit.is_none() && state.drafts.is_empty() && state.open_pr.as_ref().unwrap().my_vote == Some(Vote::Waiting));
}

#[test]
fn a_new_push_sends_nothing_and_keeps_the_review() {
    let mut page = page();
    open_review(&mut page);
    page.click("submit-review");
    page.click("submit-confirm");
    answer(&mut page, Err(WriteError::NewPush(NewPush { seen: 3, latest: 4, pushed: Vec::new() })));
    assert!(page.under("new-push").contains("push 4 is there now") && !page.has("submit-confirm"));
    assert_eq!(page.rt.state.drafts.len(), 2);
    page.cmd(Key::Enter);
    assert_eq!(sent().len(), 1);
}

#[test]
fn a_thread_status_goes_through_the_plan() {
    let mut page = page();
    open_review(&mut page);
    page.rt.update(|s, _| s.plan_thread(1, ThreadStatus::Fixed));
    page.settle();
    assert!(page.under("plan-dialog").contains("Active") && page.under("plan-dialog").contains("Fixed"));
    page.click("plan-confirm");
    let pr = page.rt.state.open_pr.as_ref().unwrap().key().acting_as("robin.demo@example.com");
    assert_eq!(last(), Write::Thread { pr, thread: 1, status: ThreadStatus::Fixed });
    answer(&mut page, Ok(Receipt::Thread(ThreadStatus::Fixed)));
    assert!(page.rt.state.threads.iter().any(|t| t.id == 1 && t.status == ThreadStatus::Fixed));
}
