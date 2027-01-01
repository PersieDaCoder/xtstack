mod support;

use std::sync::{Arc, Mutex};

use rune::{Key, Mods, TextEdit};
use support::Page;
use xtstack_core::data::read_dispatch::{Data, Read};
use xtstack_core::data::write_dispatch::{PrState, Receipt, Row, Write};
use xtstack_core::data::write_edits::{Finish, MergeOptions, NewPr, PrEdit, Spot, Swap, Upload};
use xtstack_core::data::write_errors::WriteError;
use xtstack_core::model::{CheckState, FileRef, MergeStrategy, Person, PrKey, PrStatus, Project, PullRequest, Vote};
use xtstack_core::work_items::search_items::{Link, Matches};
use xtstack_ui::app::{App, Mode, PrPage, Screen, Tab, Target};
use xtstack_ui::demo;

type Sent = Arc<Mutex<Vec<(u32, Write)>>>;
type Asked = Arc<Mutex<Vec<(u32, Read)>>>;

thread_local! {
    static SENT: Sent = Sent::default();
    static ASKED: Asked = Asked::default();
}

fn live() -> App {
    let mut app = App::empty(Mode::Live);
    app.receive(demo::snapshot());
    app.keyring.book = demo::book();
    app.keyring.loaded = true;
    app.screen = Screen::PrList;
    let sent = SENT.with(Clone::clone);
    app.out.writer = Some(Arc::new(move |ticket, write, _| sent.lock().unwrap().push((ticket, write))));
    let asked = ASKED.with(Clone::clone);
    app.library.reader = Some(Arc::new(move |ticket, read| asked.lock().unwrap().push((ticket, read))));
    app
}

fn feed(page: &mut Page) {
    for _ in 0..6 {
        let open: Vec<(u32, Read)> = ASKED.with(|a| std::mem::take(&mut *a.lock().unwrap()));
        if open.is_empty() {
            return;
        }
        for (ticket, read) in open {
            let data = demo::read(&page.rt.state, &read);
            page.rt.update(|s, tx| s.receive_read(ticket, data, tx));
        }
        page.settle();
    }
}

fn page() -> Page {
    SENT.with(|s| s.lock().unwrap().clear());
    ASKED.with(|a| a.lock().unwrap().clear());
    let mut page = Page::new(live, true);
    feed(&mut page);
    page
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

fn overview(page: &mut Page, fits: impl Fn(&PullRequest) -> bool) -> PrKey {
    let index = page.rt.state.prs.iter().position(fits).expect("no such pull request");
    page.rt.update(|s, _| {
        let key = s.pr_key(index);
        s.open_pr_key(&key);
        let detail = demo::detail(s.open_pr.as_ref().unwrap());
        s.receive_detail(&key, Ok(detail));
    });
    page.settle();
    feed(page);
    page.rt.update(|s, _| s.show_page(PrPage::Overview));
    page.settle();
    feed(page);
    page.rt.state.open_pr.as_ref().unwrap().key().acting_as("robin.demo@example.com")
}

fn confirm(page: &mut Page, says: &[&str]) {
    let plan = page.under("plan-dialog");
    let writer = if says[0].contains("work items") { "alex" } else { "robin" };
    assert!(plan.contains(&format!("Writing as {writer}.demo@example.com")), "{plan}");
    for word in says {
        assert!(plan.contains(word), "{word}: {plan}");
    }
    page.click("plan-confirm");
}

fn state(pr: &PrKey, status: PrStatus, auto_complete: Option<Person>) -> PrState {
    PrState {
        place: pr.place.clone(),
        repo: pr.repo.clone(),
        id: pr.id,
        status,
        draft: false,
        auto_complete,
        merge: "succeeded".into(),
        url: String::new(),
    }
}

fn calm(pr: &PullRequest) -> bool {
    !pr.draft && !pr.conflicts && !pr.auto_complete && !pr.id.is_multiple_of(3)
}

#[test]
fn a_reviewer_is_added_as_required_and_removed() {
    let mut page = page();
    let pr = overview(&mut page, calm);
    page.rt.update(|s, _| {
        s.pulls.person = TextEdit::new("le");
        s.seek_reviewer();
    });
    page.settle();
    feed(&mut page);
    let wanted = {
        let state = &page.rt.state;
        let have: Vec<String> = state.pulls.overview.as_ref().unwrap().reviewers.iter().map(|r| r.person.id.clone()).collect();
        state.match_people(&pr.place, "le").into_iter().find(|p| !p.id.is_empty() && !have.contains(&p.id)).expect("no new person")
    };
    page.click("add-required");
    confirm(&mut page, &["Add reviewer", &wanted.unique, "Required"]);
    assert_eq!(last(), Write::AddReviewer { pr: pr.clone(), person: wanted, required: true });
    answer(&mut page, Ok(Receipt::Pr(state(&pr, PrStatus::Active, None))));
    feed(&mut page);
    let first = page.rt.state.pulls.overview.as_ref().unwrap().reviewers[0].person.clone();
    page.click("reviewer-remove");
    confirm(&mut page, &["Remove reviewer", &first.name]);
    assert_eq!(last(), Write::RemoveReviewer { pr, person: first });
}

#[test]
fn items_are_linked_and_unlinked() {
    let mut page = page();
    let pr = overview(&mut page, calm);
    let item = page.rt.state.items.iter().rfind(|i| i.org == pr.place.org).unwrap().clone();
    page.rt.update(|s, _| {
        s.pulls.link = TextEdit::new(item.id.to_string());
        s.plan_link_items();
    });
    page.settle();
    confirm(&mut page, &["Link work items", &item.id.to_string()]);
    let place = Project { org: item.org.clone(), project: item.project.clone(), account: "alex.demo@example.com".into() };
    assert_eq!(last(), Write::LinkItems { pr: pr.clone(), add: vec![Spot { place, id: item.id }], remove: Vec::new(), before: Vec::new() });
    answer(&mut page, Ok(Receipt::Links(vec![Row::Done(item.id)])));
    feed(&mut page);
    let linked = page.rt.state.pulls.overview.as_ref().unwrap().items[0].clone();
    page.click("pr-item-cut");
    page.click("plan-confirm");
    let Write::LinkItems { add, remove, .. } = last() else { panic!("{:?}", last()) };
    assert_eq!((add.len(), remove.len(), remove[0].id), (0, 1, linked.id));
}

#[test]
fn the_title_and_the_text_are_sent_with_the_old_values() {
    let mut page = page();
    let pr = overview(&mut page, calm);
    let (title, text) = page.rt.state.pulls.overview.as_ref().map(|o| (o.pr.title.clone(), o.description.clone())).unwrap();
    page.rt.update(|s, _| {
        s.edit_words();
        s.pulls.words.as_mut().unwrap().0 = TextEdit::new("DEMO new title");
    });
    page.settle();
    page.click("pr-words-review");
    confirm(&mut page, &["DEMO new title", &title]);
    let edit = PrEdit { title: Some(Swap { old: title, new: "DEMO new title".into() }), ..PrEdit::default() };
    assert_eq!(last(), Write::EditPr { pr: pr.clone(), edit });
    answer(&mut page, Err(WriteError::Setup("DEMO failure".into())));
    assert!(page.rt.state.pulls.words.as_ref().is_some_and(|w| w.0.text == "DEMO new title"));
    page.rt.update(|s, _| {
        s.close_plan();
        s.pulls.words = None;
        s.edit_words();
        s.pulls.words.as_mut().unwrap().1 = TextEdit::new("New text");
        s.plan_words();
    });
    page.settle();
    page.click("plan-confirm");
    let edit = PrEdit { description: Some(Swap { old: text, new: "New text".into() }), ..PrEdit::default() };
    assert_eq!(last(), Write::EditPr { pr: pr.clone(), edit });
    answer(&mut page, Ok(Receipt::Pr(state(&pr, PrStatus::Active, None))));
    feed(&mut page);
    page.click("pr-draft");
    confirm(&mut page, &["Published", "Draft"]);
    assert_eq!(last(), Write::EditPr { pr, edit: PrEdit { draft: Some(true), ..PrEdit::default() } });
}

#[test]
fn auto_complete_names_the_open_policies_and_can_be_cancelled() {
    let mut page = page();
    let pr = overview(&mut page, calm);
    assert!(page.disabled("pr-complete"));
    assert!(page.under("pr-badge").to_uppercase().contains("ACTIVE"), "{:?}", page.under("pr-badge"));
    assert!(page.under("pr-auto-state").to_uppercase().contains("OFF"), "{:?}", page.under("pr-auto-state"));
    assert!(page.has("pr-auto-set") && !page.has("pr-auto-cancel"), "an active PR with auto-complete off must offer Turn on");
    assert!(page.under("pr-auto").to_lowercase().contains("turn on"), "{:?}", page.under("pr-auto"));
    page.click("pr-auto-set");
    page.click("merge-close");
    page.click("merge-review");
    confirm(&mut page, &["Set auto-complete", "Minimum number of reviewers", "Squash"]);
    let options = MergeOptions { strategy: MergeStrategy::Squash, delete_source: true, close_items: true, message: None };
    assert_eq!(last(), Write::Finish { pr: pr.clone(), how: Finish::AutoComplete { seen: 3, options } });
    let robin = Person { id: "robin".into(), name: "Robin Demo".into(), unique: "robin.demo@example.com".into() };
    answer(&mut page, Ok(Receipt::Pr(state(&pr, PrStatus::Active, Some(robin)))));
    assert!(page.under("pr-auto").contains("Robin Demo"));
    assert!(page.under("pr-badge").to_uppercase().contains("AUTO-COMPLETE"), "{:?}", page.under("pr-badge"));
    assert!(page.under("pr-auto-state").to_uppercase().contains("ON"), "{:?}", page.under("pr-auto-state"));
    assert!(page.has("pr-auto-cancel") && !page.has("pr-auto-set"), "auto-complete on must offer Turn off");
    assert!(page.under("pr-auto").to_lowercase().contains("turn off"), "{:?}", page.under("pr-auto"));
    page.click("pr-auto-cancel");
    confirm(&mut page, &["Cancel auto-complete"]);
    assert_eq!(last(), Write::Finish { pr: pr.clone(), how: Finish::CancelAutoComplete });
    answer(&mut page, Ok(Receipt::Pr(state(&pr, PrStatus::Active, None))));
    assert!(page.under("pr-badge").to_uppercase().contains("ACTIVE"), "{:?}", page.under("pr-badge"));
    assert!(page.under("pr-auto-state").to_uppercase().contains("OFF"), "{:?}", page.under("pr-auto-state"));
    assert!(page.has("pr-auto-set") && !page.has("pr-auto-cancel"));
}

#[test]
fn complete_needs_passed_policies_and_a_new_push_stops_it() {
    let mut page = page();
    let pr = overview(&mut page, calm);
    page.rt.update(|s, _| {
        for check in &mut s.pulls.overview.as_mut().unwrap().checks {
            check.state = CheckState::Approved;
        }
    });
    page.settle();
    assert!(page.under("pr-status").contains("Ready to complete"));
    page.click("pr-complete");
    page.rt.update(|s, _| {
        let merge = s.pulls.merge.as_mut().unwrap();
        merge.strategy = MergeStrategy::NoFastForward;
        merge.message = TextEdit::new("Merged by DEMO");
    });
    page.settle();
    page.click("merge-review");
    confirm(&mut page, &["Complete pull request", "Merged by DEMO"]);
    let options = MergeOptions {
        strategy: MergeStrategy::NoFastForward,
        delete_source: true,
        close_items: false,
        message: Some("Merged by DEMO".into()),
    };
    assert_eq!(last(), Write::Finish { pr: pr.clone(), how: Finish::Complete { seen: 3, options } });
    answer(&mut page, Err(WriteError::NewPush(xtstack_core::data::write_errors::NewPush { seen: 3, latest: 4, pushed: Vec::new() })));
    assert!(page.rt.state.prs.iter().any(|p| p.id == pr.id));
    assert!(!page.has("plan-dialog") && !page.has("merge-dialog") && page.under("notice").contains("the author pushed"));
    let read = ASKED.with(|a| a.lock().unwrap().iter().any(|(_, r)| matches!(r, Read::Overview(key) if key.id == pr.id)));
    assert!(read, "the new push is read again");
}

#[test]
fn a_pull_request_is_abandoned_and_reactivated() {
    let mut page = page();
    let pr = overview(&mut page, calm);
    assert!(page.under("pr-badge").to_uppercase().contains("ACTIVE"), "{:?}", page.under("pr-badge"));
    assert!(page.has("pr-abandon"), "an active PR must expose Abandon");
    page.click("pr-abandon");
    page.press(rune::Key::Enter, rune::Mods::default());
    assert!(sent().is_empty(), "Enter never sends");
    if !page.has("plan-dialog") {
        page.click("pr-abandon");
    }
    confirm(&mut page, &["Abandon pull request", "Abandoned"]);
    assert_eq!(last(), Write::Finish { pr: pr.clone(), how: Finish::Abandon });
    answer(&mut page, Ok(Receipt::Pr(state(&pr, PrStatus::Abandoned, None))));
    assert!(!page.rt.state.prs.iter().any(|p| p.id == pr.id && p.org == pr.place.org));
    assert!(page.under("pr-badge").to_uppercase().contains("ABANDONED"), "{:?}", page.under("pr-badge"));
    assert!(page.under("pr-status").trim() == "Abandoned", "{:?}", page.under("pr-status"));
    assert!(page.under("pr-auto-state").to_uppercase().contains("NOT AVAILABLE"), "{:?}", page.under("pr-auto-state"));
    assert!(page.under("pr-auto").to_lowercase().contains("reactivate"), "{:?}", page.under("pr-auto"));
    assert!(page.has("pr-reactivate"), "an abandoned PR must expose Reactivate");
    for key in ["pr-auto-set", "pr-auto-cancel", "pr-complete", "pr-abandon"] {
        assert!(!page.has(key), "abandoned PR still offers {key}");
    }
    page.click("pr-reactivate");
    confirm(&mut page, &["Reactivate pull request"]);
    assert_eq!(last(), Write::Finish { pr: pr.clone(), how: Finish::Reactivate });
    answer(&mut page, Ok(Receipt::Pr(state(&pr, PrStatus::Active, None))));
    assert!(page.under("pr-badge").to_uppercase().contains("ACTIVE"), "{:?}", page.under("pr-badge"));
    assert!(page.under("pr-auto-state").to_uppercase().contains("OFF"), "{:?}", page.under("pr-auto-state"));
    assert!(page.has("pr-auto-set") && page.has("pr-abandon"));
}

#[test]
fn completed_pull_request_shows_completed_and_explains_unavailable_controls() {
    let mut page = page();
    let _pr = overview(&mut page, |pr| pr.status == PrStatus::Completed);
    assert_eq!(page.rt.state.pulls.overview.as_ref().unwrap().status, PrStatus::Completed);
    assert!(page.under("pr-badge").to_uppercase().contains("COMPLETED"), "{:?}", page.under("pr-badge"));
    assert_eq!(page.under("pr-status").trim(), "Completed");
    assert!(page.under("pr-auto-state").to_uppercase().contains("NOT AVAILABLE"), "{:?}", page.under("pr-auto-state"));
    let auto = page.under("pr-auto").to_lowercase();
    assert!(auto.contains("completed") && auto.contains("auto-completed") && auto.contains("abandoned"), "{auto}");
    for key in ["pr-auto-set", "pr-auto-cancel", "pr-complete", "pr-abandon", "pr-reactivate"] {
        assert!(!page.has(key), "completed PR still offers {key}");
    }
}

#[test]
fn draft_pull_request_shows_draft_and_auto_complete_needs_publishing() {
    let mut page = page();
    let pr = overview(&mut page, |pr| pr.draft && !pr.conflicts && !pr.auto_complete);
    assert_eq!(page.rt.state.open_pr.as_ref().unwrap().id, pr.id);
    assert!(page.under("pr-badge").to_uppercase().contains("DRAFT"), "{:?}", page.under("pr-badge"));
    assert_eq!(page.under("pr-status").trim(), "Draft");
    assert!(page.under("pr-auto-state").to_uppercase().contains("OFF"), "{:?}", page.under("pr-auto-state"));
    assert!(page.disabled("pr-auto-set"), "a draft must not allow auto-complete before publishing");
    assert!(!page.has("pr-auto-cancel"));
    assert!(page.under("pr-auto").to_lowercase().contains("publish"), "{:?}", page.under("pr-auto"));
    assert!(page.has("pr-draft") && page.has("pr-abandon") && !page.has("pr-complete"));
}

#[test]
fn a_new_pull_request_sends_the_whole_form_and_is_kept_when_it_fails() {
    let mut page = page();
    page.rt.update(|s, _| s.choose_project("north-demo/Orchard"));
    page.settle();
    page.cmd(Key::Command('k'));
    page.typed("new pull request");
    page.press(Key::Enter, Mods::default());
    page.settle();
    assert!(page.rt.state.pulls.new.is_some(), "the palette should still open the new pull request form");
    feed(&mut page);
    let repo = page.rt.state.pull_repos()[0].name.clone();
    page.rt.update(|s, _| s.set_pull_repo(&repo));
    page.settle();
    feed(&mut page);
    let person = page.rt.state.known_people().into_iter().find(|p| !p.id.is_empty()).unwrap_or(Person {
        id: "sam".into(),
        name: "Sam Sample".into(),
        unique: "sam@example.com".into(),
    });
    page.rt.update(|s, _| {
        let new = s.pulls.new.as_mut().unwrap();
        new.source = "feature/demo".into();
        new.target = "main".into();
        new.title = TextEdit::new("DEMO title");
        new.description = TextEdit::new("DEMO text");
        new.items = TextEdit::new("41, 42");
        new.reviewers = vec![(person.clone(), true)];
        new.draft = true;
    });
    page.settle();
    page.click("pull-review");
    confirm(&mut page, &["Create pull request", "feature/demo into main", "Draft", "41, 42"]);
    let place = Project { org: "north-demo".into(), project: "Orchard".into(), account: "robin.demo@example.com".into() };
    let new = NewPr {
        place: place.clone(),
        repo,
        source: "feature/demo".into(),
        target: "main".into(),
        title: "DEMO title".into(),
        description: "DEMO text".into(),
        draft: true,
        reviewers: vec![(person, true)],
        items: vec![41, 42],
    };
    assert_eq!(last(), Write::CreatePr(new.clone()));
    answer(&mut page, Err(WriteError::Setup("DEMO failure".into())));
    assert!(page.under("send-error").contains("DEMO failure"));
    assert_eq!(page.rt.state.pulls.new.as_ref().unwrap().title.text, "DEMO title");
    page.click("plan-confirm");
    let made = PrState {
        place,
        repo: new.repo,
        id: 880_001,
        status: PrStatus::Active,
        draft: true,
        auto_complete: None,
        merge: "succeeded".into(),
        url: String::new(),
    };
    answer(&mut page, Ok(Receipt::Pr(made)));
    assert!(page.rt.state.pulls.new.is_none() && page.under("notice").contains("880001"));
}

#[test]
fn a_picture_in_a_review_comment_is_uploaded_before_the_review() {
    let mut page = page();
    let pr = overview(&mut page, calm);
    let bytes: Arc<[u8]> = Arc::from(&include_bytes!("../src/demo/shot.png")[..]);
    page.rt.update(|s, tx| {
        s.start_compose(Target::Pr, tx);
        let id = s.add_shot("shot.png", bytes.clone());
        s.compose.as_mut().unwrap().body = TextEdit::new(format!("See ![shot.png]({id})"));
        s.add_to_draft();
    });
    page.settle();
    page.click("submit-review");
    page.click("submit-confirm");
    assert_eq!(last(), Write::UploadPrFile { pr, file: Upload { name: "shot.png".into(), bytes, url: None } });
    let url = "https://dev.azure.com/north-demo/attachments/7";
    answer(&mut page, Ok(Receipt::File(FileRef { url: url.into(), name: "shot.png".into(), size: 1 })));
    let Write::Review(review) = last() else { panic!("{:?}", last()) };
    assert_eq!(review.notes[0].text, format!("See ![shot.png]({url})"));
}

/// Every label inside a row: what a screen reader says for it.
fn spoken(page: &Page, key: &str) -> String {
    let root = page.get(key).unwrap_or_else(|| panic!("no pull request row {key}")).path;
    page.all().into_iter().filter(|e| e.path.starts_with(&root)).filter_map(|e| e.label).collect::<Vec<_>>().join("\n")
}

#[test]
fn a_new_push_marks_an_active_pull_request_as_having_news() {
    let mut page = page();
    let (at, key) = {
        let s = &page.rt.state;
        let at = s
            .prs
            .iter()
            .position(|p| {
                p.status == xtstack_core::model::PrStatus::Active && p.my_vote.is_some_and(|v| v != Vote::NoVote) && !s.is_mine(p)
            })
            .unwrap();
        (at, s.pr_key(at))
    };
    page.rt.update(|s, _| {
        s.prs[at].open_threads = 0;
        s.go(Screen::PrList);
        s.set_tab(Tab::Active);
    });
    page.settle();
    assert!(page.rt.state.pr_visible.contains(&at));
    let pr = page.rt.state.prs[at].clone();
    page.rt.update(|s, _| {
        let (_, mut data) = demo::home(s);
        let mut watch = data.prs[0].clone();
        watch.pr = pr;
        watch.mine = false;
        watch.threads = Some(Vec::new());
        watch.my_last = Some("2026-12-20T08:00:00Z".into());
        watch.pushed = Some("2026-12-21T08:00:00Z".into());
        data.prs = vec![watch];
        s.dash.loader = Some(Arc::new(|_| ()));
        s.read_home();
        s.receive_home(Ok(xtstack_core::home::read_home::HomeLoad { data, retry_after: None }));
    });
    page.settle();
    let spoken = spoken(&page, &key);
    assert!(page.rt.state.pr_visible.contains(&at));
    assert!(spoken.contains("New push"), "{spoken}");
    assert!(!page.under(&key).contains("New push"), "status tags must stay off the row: {}", page.under(&key));
}

#[test]
fn pasted_urls_that_are_not_loaded_are_read_into_the_queue() {
    let mut page = page();
    let mut other = page.rt.state.prs[0].clone();
    other.id = 77_001;
    page.rt.update(|s, _| {
        s.pr_search = TextEdit::new("https://dev.azure.com/north-demo/Orchard/_git/api/pullrequest/77001 https://dev.azure.com/north-demo/Orchard/_git/api/pullrequest/77002");
        s.seek_prs();
        s.seek_prs();
    });
    page.settle();
    assert!(page.under("pr-missing").contains("Reading"));
    let asked: Vec<(u32, Read)> = ASKED.with(|a| std::mem::take(&mut *a.lock().unwrap()));
    assert_eq!(asked.len(), 2);
    assert!(matches!(&asked[0].1, Read::Any(Link::Pr { org, id: 77_001 }) if org == "north-demo"));
    other.org = "north-demo".into();
    other.repo = "api".into();
    page.rt.update(|s, tx| {
        s.receive_read(asked[0].0, Ok(Data::Any(Matches { prs: vec![other], ..Matches::default() })), tx);
        s.receive_read(asked[1].0, Ok(Data::Any(Matches { notes: vec!["Not found.".into()], ..Matches::default() })), tx);
    });
    page.settle();
    assert_eq!(page.rt.state.pr_visible.iter().map(|&i| page.rt.state.prs[i].id).collect::<Vec<_>>(), [77_001]);
    assert!(page.under("pr-missing").contains("Not loaded: north-demo/api 77002"));
    page.rt.update(|s, _| s.seek_prs());
    assert!(ASKED.with(|a| a.lock().unwrap().is_empty()), "a missing pull request is read one time");
}

#[test]
fn a_comment_shows_its_markdown_its_names_and_reads_its_pictures() {
    let mut page = page();
    let pr = overview(&mut page, calm);
    let id = "0f0f0f0f-1111-2222-3333-444444444444";
    let url = "https://dev.azure.com/north-demo/Orchard/_apis/git/repositories/r/pullRequests/1/attachments/shot.png";
    page.rt.update(|s, _| {
        s.library.learn([Person { id: id.into(), name: "Kim Example".into(), unique: "kim.mention@example.com".into() }]);
        let mut detail = demo::detail(s.open_pr.as_ref().unwrap());
        detail.threads[0].comments[0].body = format!("**Important** for @<{}>\n- first point\n![shot]({url})", id.to_uppercase());
        let key = s.open_key().unwrap();
        s.receive_detail(&key, Ok(detail));
        s.show_page(PrPage::Overview);
    });
    page.settle();
    let all: String = page.all().into_iter().filter_map(|e| e.text).collect::<Vec<_>>().join("\n");
    assert!(all.contains("Important for @Kim Example") && all.contains("first point"), "{all}");
    let asked = ASKED.with(|a| {
        a.lock().unwrap().iter().any(|(_, r)| matches!(r, Read::File { place, url: u, .. } if u == url && place.org == pr.place.org))
    });
    assert!(asked, "the picture is read with the account of the pull request");
}

#[test]
fn two_pushes_can_be_compared() {
    let mut page = page();
    overview(&mut page, calm);
    page.rt.update(|s, _| {
        let mut detail = demo::detail(s.open_pr.as_ref().unwrap());
        detail.seen = 3;
        let key = s.open_key().unwrap();
        s.receive_detail(&key, Ok(detail));
        s.show_page(PrPage::Files);
    });
    page.settle();
    let asked = |from: u32, to: u32| {
        ASKED.with(|a| a.lock().unwrap().iter().any(|(_, r)| matches!(r, Read::Compare { from: f, to: t, .. } if (*f, *t) == (from, to))))
    };
    page.click("compare-to");
    page.click("compare-to-1");
    assert!(asked(0, 2));
}

#[test]
fn a_pull_request_with_my_commit_is_mine_and_shows_its_checks() {
    let mut page = page();
    let at = {
        let s = &page.rt.state;
        s.prs
            .iter()
            .position(|p| p.status == xtstack_core::model::PrStatus::Active && p.my_vote == Some(Vote::NoVote) && !s.is_mine(p))
            .unwrap()
    };
    let (key, pr) = (page.rt.state.pr_key(at), page.rt.state.prs[at].clone());
    page.rt.update(|s, _| {
        let (_, mut data) = demo::home(s);
        let mut watch = data.prs[0].clone();
        (watch.pr, watch.mine) = (pr, true);
        for check in watch.checks.iter_mut().flatten() {
            (check.blocking, check.state) = (true, xtstack_core::model::CheckState::Rejected);
        }
        data.prs = vec![watch];
        s.dash.loader = Some(Arc::new(|_| ()));
        s.read_home();
        s.receive_home(Ok(xtstack_core::home::read_home::HomeLoad { data, retry_after: None }));
        s.go(Screen::PrList);
        s.set_tab(Tab::Active);
    });
    page.settle();
    let spoken = spoken(&page, &key);
    assert!(page.rt.state.pr_visible.contains(&at));
    assert!(spoken.contains("Checks failed"), "{spoken}");
    assert!(!page.under(&key).contains("Checks failed"), "status tags must stay off the row: {}", page.under(&key));
    page.rt.update(|s, _| s.set_tab(Tab::Mine));
    page.settle();
    assert!(page.rt.state.pr_visible.contains(&at));
}

#[test]
fn the_list_count_is_of_the_open_tab_until_a_search_covers_every_tab() {
    let mut page = page();
    page.rt.update(|s, _| s.tab = Tab::Completed);
    page.rt.update(|s, _| s.refilter_prs());
    page.settle();
    let tab = page.rt.state.tab_count(Tab::Completed);
    assert_eq!(page.under("pr-count"), format!("{tab} of {tab}"));
    page.rt.update(|s, _| {
        s.pr_search = TextEdit::new("add");
        s.refilter_prs();
    });
    page.settle();
    let loaded = page.rt.state.prs.len();
    assert!(loaded > tab && page.under("pr-count").ends_with(&format!("of {loaded}")), "{}", page.under("pr-count"));
}
