mod support;

use std::sync::{Arc, Mutex};

use rune::{Key, Mods};
use support::Page;
use xtstack_core::data::read_dispatch::Read;
use xtstack_core::data::write_dispatch::Write;
use xtstack_core::data::write_errors::{NewPush, WriteError};
use xtstack_core::model::{Area, Fault, Hours, Snapshot, Vote};
use xtstack_ui::app::{App, Mode, Pane, Screen, Tab};
use xtstack_ui::demo;

thread_local! {
    static SENT: Arc<Mutex<Vec<(u32, Write)>>> = Arc::default();
    static ASKED: Arc<Mutex<Vec<(u32, Read)>>> = Arc::default();
    static READS: Arc<Mutex<u32>> = Arc::default();
}

fn live() -> App {
    let mut app = App::empty(Mode::Live);
    app.receive(demo::snapshot());
    app.keyring.book = demo::book();
    app.keyring.loaded = true;
    app.screen = Screen::Work;
    let (sent, asked, reads) = (SENT.with(Clone::clone), ASKED.with(Clone::clone), READS.with(Clone::clone));
    app.out.writer = Some(Arc::new(move |ticket, write, _| sent.lock().unwrap().push((ticket, write))));
    app.library.reader = Some(Arc::new(move |ticket, read| asked.lock().unwrap().push((ticket, read))));
    app.loader = Some(Arc::new(|_| {}));
    app.refresher = Some(Arc::new(move || *reads.lock().unwrap() += 1));
    app
}

fn feed(page: &mut Page) {
    loop {
        let asked: Vec<(u32, Read)> = ASKED.with(|a| a.lock().unwrap().drain(..).collect());
        if asked.is_empty() {
            return;
        }
        for (ticket, read) in asked {
            page.rt.update(|s, tx| {
                let data = demo::read(s, &read);
                s.receive_read(ticket, data, tx);
            });
        }
        page.settle();
    }
}

fn page() -> Page {
    SENT.with(|s| s.lock().unwrap().clear());
    ASKED.with(|s| s.lock().unwrap().clear());
    READS.with(|r| *r.lock().unwrap() = 0);
    let mut page = Page::new(live, true);
    feed(&mut page);
    page
}

fn give_detail(page: &mut Page) {
    page.rt.update(|s, _| {
        let pr = s.open_pr.clone().unwrap();
        let key = s.open_key().unwrap();
        s.receive_detail(&key, Ok(demo::detail(&pr)));
    });
    page.settle();
}

fn review(page: &mut Page) {
    page.rt.update(|s, _| {
        s.go(Screen::PrList);
        let key = s.pr_key(s.pr_visible[0]);
        s.open_pr_key(&key);
        s.show_page(xtstack_ui::app::PrPage::Files);
    });
    page.settle();
    give_detail(page);
    feed(page);
}

fn fault(org: &str, area: Area, refused: bool, text: &str) -> Fault {
    Fault { org: org.into(), account: "alex.demo@example.com".into(), area, refused, text: text.into() }
}

fn failing(faults: Vec<Fault>, without: &str) -> Snapshot {
    let mut shot = demo::snapshot();
    shot.pull_requests.retain(|p| p.org != without);
    shot.errors = faults.iter().map(|f| f.text.clone()).collect();
    shot.faults = faults;
    shot
}

#[test]
fn missing_plan_names_the_empty_fields_in_place_of_the_date() {
    let mut page = Page::demo();
    page.rt.update(|s, _| {
        s.go(Screen::Work);
        let at = s.visible[0];
        let item = &mut s.items[at];
        (item.original_estimate, item.remaining_work, item.start_date, item.finish_date) =
            (Hours::new(4.0), None, None, Some("2026-12-20T00:00:00Z".into()));
        s.refilter();
    });
    page.settle();
    assert!(page.says("Changed") && !page.says("Missing"));
    let count = page.rt.state.in_plan_gap;
    assert!(count > 0);
    page.rt.update(|s, _| {
        s.missing_plan = true;
        s.refilter();
    });
    page.settle();
    assert!(page.says("Missing") && !page.says("Changed"));
    assert_eq!(page.rt.state.visible.len(), count);
    assert!(page.says("Remaining, Start"));
}

#[test]
fn missing_plan_sorts_by_the_number_of_gaps() {
    let mut page = Page::demo();
    page.rt.update(|s, _| {
        s.go(Screen::Work);
        s.missing_plan = true;
        s.refilter();
        for (n, at) in s.visible[..3].iter().copied().enumerate() {
            s.items[at].finish_date = Some("2026-12-20T00:00:00Z".into());
            s.items[at].remaining_work = (n > 0).then(|| Hours::new(1.0)).flatten();
        }
        s.sort_by("missing", true);
    });
    let state = &page.rt.state;
    let gaps: Vec<usize> = state.visible.iter().map(|&i| xtstack_ui::app::plan_gaps(&state.items[i]).len()).collect();
    assert!(gaps.windows(2).all(|w| w[0] >= w[1]) && gaps[0] > *gaps.last().unwrap());
}

#[test]
fn the_inbox_is_sorted_by_latest_update_newest_first() {
    let mut page = Page::demo();
    page.rt.update(|s, _| s.go(Screen::PrList));
    page.settle();
    let state = &page.rt.state;
    let order: Vec<i64> = state.pr_visible.iter().map(|&i| xtstack_core::dates::millis(state.prs[i].last_updated()).unwrap()).collect();
    assert!(order.windows(2).all(|pair| pair[0] >= pair[1]), "PRs are not newest-updated first: {order:?}");
    assert!(state.pr_visible.iter().any(|&i| state.prs[i].draft) && state.pr_visible.iter().any(|&i| !state.prs[i].draft));
}

#[test]
fn pr_tabs_are_mine_active_and_completed() {
    let mut page = Page::demo();
    page.rt.update(|s, _| s.go(Screen::PrList));
    page.settle();
    let tabs: Vec<String> = ["tab-mine", "tab-active", "tab-completed"].into_iter().map(|key| page.under(key)).collect();
    assert_eq!(tabs.iter().map(|s| s.split_whitespace().next().unwrap_or_default()).collect::<Vec<_>>(), ["Mine", "Active", "Completed"]);
    assert!(page.says("Pull requests") && page.has("inbox-tabs") && !page.says("Abandoned"));
    let tabs = page.under("inbox-tabs");
    assert!(!tabs.contains("To review") && !tabs.contains("Follow-up"), "{tabs}");
    let state = &page.rt.state;
    let key = state.pr_key(state.pr_visible[0]);
    assert!(page.under(&key).contains(&state.prs[state.pr_visible[0]].title) && page.says("Updated"));
    assert!(page.under("pr-filters").contains("All repositories") && !page.has("pr-creator"), "Mine has no creator filter");
    page.click("tab-active");
    assert!(page.under("pr-filters").contains("All repositories") && page.under("pr-filters").contains("All creators"));
    assert!(page.rt.state.pr_visible.iter().all(|&i| page.rt.state.prs[i].status == xtstack_core::model::PrStatus::Active));
    page.click("tab-completed");
    assert!(!page.rt.state.pr_visible.is_empty());
    assert!(page.rt.state.pr_visible.iter().all(|&i| page.rt.state.prs[i].status == xtstack_core::model::PrStatus::Completed));
}

#[test]
fn the_inbox_fits_a_narrow_window() {
    let mut page = Page::sized(App::demo, true, (1100.0, 640.0));
    page.rt.update(|s, _| s.go(Screen::PrList));
    page.settle();
    for key in ["inbox-head", "inbox-tabs", "pr-search", "pr-filters", "updated"] {
        let e = page.get(key).unwrap_or_else(|| panic!("no {key}"));
        assert!(e.rect[0] >= 0.0 && e.rect[0] + e.rect[2] <= 1100.0, "{key} {:?}", e.rect);
    }
}

#[test]
fn the_inbox_keeps_latest_update_order_after_refiltering_and_changing_tabs() {
    let mut page = Page::demo();
    page.rt.update(|s, _| s.go(Screen::PrList));
    page.settle();
    let updated: Vec<i64> =
        page.rt.state.pr_visible.iter().map(|&i| xtstack_core::dates::millis(page.rt.state.prs[i].last_updated()).unwrap()).collect();
    page.rt.update(|s, _| s.refilter_prs());
    let again: Vec<i64> =
        page.rt.state.pr_visible.iter().map(|&i| xtstack_core::dates::millis(page.rt.state.prs[i].last_updated()).unwrap()).collect();
    assert_eq!(updated, again);
    page.rt.update(|s, _| s.set_tab(Tab::Active));
    let active: Vec<i64> =
        page.rt.state.pr_visible.iter().map(|&i| xtstack_core::dates::millis(page.rt.state.prs[i].last_updated()).unwrap()).collect();
    assert!(active.windows(2).all(|pair| pair[0] >= pair[1]), "Active tab lost the newest-updated order: {active:?}");
}

#[test]
fn errors_are_one_line_for_each_org_with_retry_and_token_page() {
    let mut page = page();
    page.rt.update(|s, _| {
        s.receive(failing(
            vec![
                fault("north-demo", Area::Code, true, "alex.demo@example.com on north-demo: list pull requests failed: no Code scope"),
                fault("north-demo", Area::Code, true, "alex.demo@example.com on north-demo: list pull requests failed: no Code scope"),
                fault("river-demo", Area::Items, false, "alex.demo@example.com on river-demo: read work items failed: no reply"),
            ],
            "north-demo",
        ))
    });
    page.settle();
    page.click("sync-errors");
    assert!(page.has("error-1") && !page.has("error-2"));
    let north = page.under("error-0");
    assert!(north.contains("north-demo: items ok, code no access"), "{north}");
    assert_eq!(north.matches("no Code scope").count(), 1);
    assert!(page.under("error-1").contains("river-demo: items not complete, code ok"));
    assert!(page.has("error-token-0") && page.has("error-retry-0"));
    page.click("error-retry-0");
    assert_eq!(READS.with(|r| *r.lock().unwrap()), 1);
    assert!(page.rt.state.refreshing);
    page.rt.update(|s, _| s.receive(demo::snapshot()));
    page.settle();
    assert!(!page.rt.state.show_errors && !page.has("sync-errors"));
}

#[test]
fn an_error_is_red_only_when_it_blocks_this_screen_or_worked_before() {
    let mut app = App::empty(Mode::Live);
    let mut first = demo::snapshot();
    first.pull_requests.clear();
    app.receive(first);
    app.screen = Screen::Work;
    let mut shot = failing(vec![fault("north-demo", Area::Code, true, "no code")], "north-demo");
    shot.pull_requests.clear();
    app.receive(shot);
    assert!(!app.troubles()[0].red);
    app.screen = Screen::PrList;
    assert!(app.troubles()[0].red);
    app.screen = Screen::Work;
    app.receive(demo::snapshot());
    app.receive(failing(vec![fault("north-demo", Area::Code, true, "no code")], "north-demo"));
    assert!(app.troubles()[0].red);
}

#[test]
fn a_failed_sign_in_and_an_app_error_have_their_own_words() {
    let mut app = App::empty(Mode::Live);
    let mut shot = Snapshot { errors: vec!["The keychain is locked.".into(), "refused".into()], ..Snapshot::default() };
    shot.faults =
        vec![Fault { org: "north-demo".into(), account: "work".into(), area: Area::SignIn, refused: true, text: "refused".into() }];
    app.receive(shot);
    let lines: Vec<String> = app.troubles().into_iter().map(|t| t.line).collect();
    assert_eq!(lines, ["The keychain is locked.", "north-demo: items no access, code no access"]);
}

#[test]
fn a_new_push_opens_a_mode_with_only_the_changed_files() {
    let mut page = page();
    review(&mut page);
    page.rt.update(|s, tx| {
        s.set_vote(Vote::Approved);
        for file in 0..12 {
            s.toggle_reviewed(file);
        }
        s.open_submit();
        s.confirm_submit();
        let ticket = SENT.with(|w| w.lock().unwrap().last().unwrap().0);
        s.receive_write(ticket, Err(WriteError::NewPush(NewPush { seen: 3, latest: 4, pushed: Vec::new() })), tx);
    });
    page.settle();
    let old = page.rt.state.detail.as_ref().unwrap().files.iter().map(|f| f.path.clone()).collect::<Vec<_>>();
    page.click("submit-read");
    feed(&mut page);
    let state = &page.rt.state;
    let changed: Vec<String> = state.detail.as_ref().unwrap().files.iter().map(|f| f.path.clone()).collect();
    assert!(!changed.is_empty() && changed.len() < old.len());
    assert_eq!(state.since.len(), changed.len());
    assert!(state.reviewed.is_empty() && state.vote == Vote::Approved);
    assert!(page.under("tree-pane").contains("New"));
    assert!(page.under("draft-bar").contains(&format!("Changed since your review: {} files", changed.len())));
    page.press(Key::Text("v".into()), Mods::default());
    assert_eq!(page.rt.state.reviewed.len(), 1);
    page.click("show-all");
    give_detail(&mut page);
    let state = &page.rt.state;
    assert_eq!(state.detail.as_ref().unwrap().files.len(), old.len());
    let read: Vec<&String> = state.reviewed.iter().map(|&f| &old[f]).collect();
    assert_eq!(read.iter().filter(|p| changed.contains(p)).count(), 1);
    assert_eq!(read.iter().filter(|p| !changed.contains(p)).count(), old[..12].iter().filter(|p| !changed.contains(p)).count());
    assert!(state.since.is_empty() && !page.has("show-all"));
}

#[test]
fn in_the_changed_mode_v_goes_through_the_new_files_only() {
    let mut page = Page::scene("submit-new-push", true);
    page.rt.update(|s, _| {
        s.reviewed.extend([0, 1, 2]);
    });
    page.click("show-pushed");
    let state = &page.rt.state;
    assert!(state.submit.is_none() && state.pushed.is_empty() && state.since == vec![0, 1]);
    assert_eq!(state.reviewed.iter().copied().collect::<Vec<_>>(), [2]);
    page.press(Key::Text("v".into()), Mods::default());
    page.press(Key::Text("v".into()), Mods::default());
    assert!(page.rt.state.reviewed.contains(&0) && page.rt.state.reviewed.contains(&1));
    assert_eq!(page.rt.state.notice.as_deref(), Some("All changed files are read."));
    page.click("show-all");
    assert!(page.rt.state.since.is_empty() && !page.under("tree-pane").contains("New"));
    page.click("submit-review");
    page.click("submit-confirm");
    assert!(page.rt.state.submit.is_none());
}

#[test]
fn the_files_tree_hides_with_one_key_and_one_button() {
    let mut page = Page::scene("review", true);
    assert!(page.has("tree-pane") && !page.has("thread-pane"));
    page.click("hide-files");
    assert!(!page.has("tree-pane") && page.has("show-files"));
    page.click("show-files");
    assert!(page.has("tree-pane"));
    page.press(Key::Text("f".into()), Mods::default());
    assert!(!page.has("tree-pane"));
    page.press(Key::Text("f".into()), Mods::default());
    assert!(page.has("tree-pane") && !page.has("thread-pane") && !page.has("show-threads"));
}

#[test]
fn comments_open_in_the_overview_not_in_files() {
    let mut page = Page::scene_at("review", true, (1100.0, 640.0));
    assert!(page.has("tree-pane") && !page.has("thread-pane") && !page.has("show-threads"));
    page.rt.update(|s, tx| s.start_compose(xtstack_ui::app::Target::Pr, tx));
    page.settle();
    assert_eq!(page.rt.state.pulls.page, xtstack_ui::app::PrPage::Overview);
    assert!(page.has("pr-comments") && page.has("compose-pr") && !page.has("thread-pane"));
}

#[test]
fn hidden_panes_are_kept_with_the_widths() {
    let mut app = App::demo();
    app.widths.fold(Pane::Files, Some(true));
    let saved = app.widths.save();
    let mut next = App::demo();
    next.widths.load(&saved);
    assert!(next.widths.hides(Pane::Files, 1440.0) && next.widths.save() == saved);
}

#[test]
fn a_long_vote_does_not_push_the_title_out() {
    let mut page = Page::scene_at("review", true, (1100.0, 640.0));
    page.rt.update(|s, _| s.set_vote(Vote::ApprovedWithSuggestions));
    page.settle();
    assert!(page.get("vote").unwrap().rect[2] <= 306.0);
    assert!(page.get("pr-title").unwrap().rect[2] > 140.0);
}

#[test]
fn filters_take_several_values_and_know_people_and_tags() {
    let mut page = Page::demo();
    page.rt.update(|s, _| s.go(Screen::Work));
    let facets = [xtstack_ui::app::Facet::Person, xtstack_ui::app::Facet::Tag, xtstack_ui::app::Facet::State];
    for facet in facets {
        let values = page.rt.state.choices(facet);
        assert!(values.len() >= 2, "{facet:?} {values:?}");
        page.rt.update(|s, _| {
            s.toggle_filter(facet, &values[0]);
            s.toggle_filter(facet, &values[1]);
        });
        let state = &page.rt.state;
        let has = |i: usize, v: &String| facet.of(&state.items[i]).contains(&v.as_str());
        let expected = (0..state.listed).filter(|&i| has(i, &values[0]) || has(i, &values[1])).count();
        assert!(expected > 0 && state.visible.len() == expected, "{facet:?}");
        page.rt.update(|s, _| s.toggle_filter(facet, &values[0]));
        assert!(page.rt.state.visible.iter().all(|&i| facet.of(&page.rt.state.items[i]).contains(&values[1].as_str())));
        page.rt.update(|s, _| s.toggle_filter(facet, &values[1]));
        assert!(page.rt.state.filters.is_empty());
    }
}

#[test]
fn a_filter_menu_stays_open_for_a_second_value() {
    let mut page = Page::scene("work-filter-menu", true);
    let values = page.rt.state.choices(xtstack_ui::app::Facet::State);
    page.click("choice0");
    page.click("choice1");
    assert_eq!(page.rt.state.filters[&xtstack_ui::app::Facet::State].iter().cloned().collect::<Vec<_>>(), values[..2]);
    assert!(page.says("State: 2"));
    page.click("all");
    assert!(page.rt.state.filters.is_empty() && page.rt.state.open_menu.is_none());
}

#[test]
fn each_organization_keeps_its_own_read_time() {
    let mut page = Page::new(live, true);
    let shot = demo::snapshot();
    page.rt.update(|s, _| s.synced = Some("08:00".into()));
    let broken = Snapshot {
        errors: vec!["north failed".into()],
        faults: vec![Fault {
            org: "north-demo".into(),
            account: "alex".into(),
            area: Area::Items,
            refused: false,
            text: "north failed".into(),
        }],
        ..shot
    };
    page.rt.update(move |s, _| s.receive(broken));
    let state = &page.rt.state;
    assert!(state.last_read("north-demo").is_some() && state.last_read("river-demo") == state.synced.as_deref());
    page.rt.update(|s, _| s.show_errors = true);
    page.settle();
    assert!(page.under("errors-dialog").contains("Last complete read"), "{}", page.under("errors-dialog"));
}

#[test]
fn a_required_field_of_the_project_is_asked_for_and_sent() {
    SENT.with(|s| s.lock().unwrap().clear());
    ASKED.with(|a| a.lock().unwrap().clear());
    let mut page = Page::new(live, true);
    page.rt.update(|s, tx| {
        s.choose_project("north-demo/Orchard");
        let mut info = demo::kind("Task");
        let rule = |field: &str, name: &str, allowed: &[&str], default: Option<String>| xtstack_core::model::FieldRule {
            field: field.into(),
            name: name.into(),
            required: true,
            allowed: allowed.iter().map(|a| (*a).to_owned()).collect(),
            default,
            help: String::new(),
        };
        info.fields.push(rule("Custom.Team", "Delivery team", &["Red", "Blue"], None));
        info.fields.push(rule("Custom.Reason", "Business reason", &[], None));
        info.fields.push(rule("Custom.Known", "Known", &[], Some("x".into())));
        s.library.rules.insert((("north-demo".into(), "orchard".into()), "Task".into()), info);
        s.start_new_item(tx);
        let form = s.create.as_mut().unwrap();
        form.title = rune::TextEdit::new("DEMO");
        form.description = rune::TextEdit::new("DEMO text").rich();
    });
    page.settle();
    assert!(page.under("create-problem").contains("2 required fields need a value") && page.disabled("create-review-open"));
    assert!(!page.under("create-body").contains("Known"));
    page.rt.update(|s, tx| s.choose(xtstack_ui::app::Slot::NewExtra(0), "Blue", tx));
    page.settle();
    page.click("create-more-1");
    page.typed("Audit");
    page.click("create-review-open");
    let review = page.under("create-review-body");
    assert!(review.contains("Blue") && review.contains("Audit"), "{review}");
    page.click("create-confirm");
    let write = SENT.with(|s| s.lock().unwrap().pop()).expect("nothing was sent").1;
    let Write::Create { items, .. } = write else { panic!("{write:?}") };
    for (field, value) in [("Custom.Team", "Blue"), ("Custom.Reason", "Audit")] {
        assert!(items[0].edits.contains(&xtstack_core::data::write_edits::FieldEdit::text(field, value)), "{field}");
    }
    assert!(!items[0].edits.iter().any(|e| e.field == "Custom.Known"));
}
