mod support;

use std::sync::{Arc, Mutex};

use rune::{Key, Mods, TextEdit};
use support::Page;
use xtstack_core::data::read_dispatch::Read;
use xtstack_core::home::home_data::HomeData;
use xtstack_core::home::home_events::{Event, Marks};
use xtstack_core::home::read_home::{HomeAsk, HomeLoad};
use xtstack_core::model::{Check, CheckState};
use xtstack_core::storage::saved_settings::Settings;
use xtstack_core::storage::store::{Draft, Shelf};
use xtstack_core::work_items::search_items::{Link, Matches};
use xtstack_ui::app::{App, Keep, Mode, Notifier, PrPage, Screen, Stored, group_name, keep, row_id};
use xtstack_ui::demo;

#[derive(Default)]
struct Bell(Mutex<Vec<Event>>);

impl Notifier for Bell {
    fn post(&self, event: &Event) {
        self.0.lock().unwrap().push(event.clone());
    }
}

thread_local! {
    static ASKED: Arc<Mutex<Vec<HomeAsk>>> = Arc::default();
    static KEPT: Arc<Mutex<Vec<Keep>>> = Arc::default();
    static BELL: Arc<Bell> = Arc::default();
    static READS: Arc<Mutex<Vec<(u32, Read)>>> = Arc::default();
}

const NOW: i64 = 1_798_189_200_000;

fn live() -> App {
    let mut app = App::empty(Mode::Live);
    app.dash.clock = Some(NOW);
    app.receive(demo::snapshot());
    app.keyring.book = demo::book();
    app.keyring.loaded = true;
    let (asked, kept, reads) = (ASKED.with(Clone::clone), KEPT.with(Clone::clone), READS.with(Clone::clone));
    app.dash.loader = Some(Arc::new(move |ask| asked.lock().unwrap().push(ask)));
    app.dash.keeper = Some(Arc::new(move |what| kept.lock().unwrap().push(what)));
    app.dash.notifier = Some(BELL.with(Clone::clone));
    app.library.reader = Some(Arc::new(move |ticket, read| reads.lock().unwrap().push((ticket, read))));
    app
}

fn data() -> (HomeData, HomeData) {
    demo::home(&App::demo())
}

fn reply(page: &mut Page, data: HomeData) {
    page.rt.update(|s, _| s.receive_home(Ok(HomeLoad { data, retry_after: None })));
    page.settle();
}

fn asks() -> usize {
    ASKED.with(|a| a.lock().unwrap().len())
}

fn home() -> Page {
    let mut page = Page::demo();
    page.cmd(Key::Command('1'));
    page
}

#[test]
fn a_live_app_starts_on_home_and_reads_it_on_a_timer() {
    let mut page = Page::new(live, true);
    assert_eq!(page.rt.state.screen, Screen::Home);
    assert!(page.under("home-reading").contains("Reading 2 accounts, 3 organizations"), "{}", page.under("home"));
    assert_eq!(asks(), 1);
    assert!(ASKED.with(|a| a.lock().unwrap()[0].deep));
    page.settle();
    assert_eq!(asks(), 1, "one read at a time");
    let (old, new) = data();
    reply(&mut page, old);
    assert!(BELL.with(|b| b.0.lock().unwrap().is_empty()), "the first look is silent");
    page.rt.update(|s, _| s.dash.clock = Some(NOW + 60_000));
    page.settle();
    assert_eq!(asks(), 1, "not due yet");
    page.rt.update(|s, _| s.dash.clock = Some(NOW + 121_000));
    page.settle();
    assert_eq!(asks(), 2);
    assert!(!ASKED.with(|a| a.lock().unwrap()[1].deep), "a short read between the long ones");
    reply(&mut page, new);
    let told: Vec<String> = BELL.with(|b| b.0.lock().unwrap().iter().map(|e| e.text.clone()).collect());
    assert!(told.iter().any(|t| t.contains("3 new comments on")), "{told:?}");
    let kept = KEPT.with(|k| k.lock().unwrap().clone());
    assert!(kept.iter().any(|k| matches!(k, Keep::Marks(m) if !m.is_first())) && kept.iter().any(|k| matches!(k, Keep::Home(..))));
}

#[test]
fn a_failed_read_keeps_the_old_rows() {
    let mut page = Page::new(live, true);
    reply(&mut page, data().1);
    let rows = page.under("home-prs");
    page.rt.update(|s, _| {
        s.read_home();
        s.receive_home(Err("no network".into()));
    });
    page.settle();
    assert_eq!(page.under("home-prs"), rows);
    assert!(page.under("home-error").contains("Not updated since") && page.under("home-error").contains("no network"));
    let before = asks();
    page.click("home-retry");
    assert_eq!(asks(), before + 1);
}

#[test]
fn arrows_tab_and_enter_work_on_home() {
    let mut page = home();
    let first = page.rt.state.dash.chosen.clone().unwrap();
    page.press(Key::Down, Mods::default());
    let second = page.rt.state.dash.chosen.clone().unwrap();
    assert_ne!(first, second);
    page.press(Key::Up, Mods::default());
    assert_eq!(page.rt.state.dash.chosen.as_ref(), Some(&first));
    page.press(Key::Tab, Mods::default());
    let state = &page.rt.state;
    assert_eq!(group_name(state.dash.view.groups[1].kind), "To review");
    assert_eq!(state.dash.chosen, Some(row_id(&state.dash.view.groups[1].rows[0])));
    page.press(Key::Tab, Mods { shift: true, ..Mods::default() });
    assert_eq!(page.rt.state.dash.chosen.as_ref(), Some(&first));
    assert!(
        page.all().iter().any(|e| e.focused && e.key.as_deref() == Some(&format!("row-{first}"))),
        "{:?}",
        page.all().iter().filter(|e| e.focused).map(|e| e.key.clone()).collect::<Vec<_>>()
    );
    page.press(Key::Enter, Mods::default());
    let state = &page.rt.state;
    assert_eq!((state.screen, state.pulls.page), (Screen::PrReview, PrPage::Overview));
    assert!(first.ends_with(&format!("/{}", state.open_pr.as_ref().unwrap().id)));
    page.press(Key::Escape, Mods::default());
    assert_eq!(page.rt.state.screen, Screen::Home, "Esc goes back to Home");
}

#[test]
fn a_failed_check_opens_the_checks_and_a_gap_opens_the_item() {
    let mut page = home();
    let find =
        |page: &Page, word: &str| page.rt.state.home_rows().iter().find(|r| r.reason.text().contains(word)).map(|r| row_id(r)).unwrap();
    let failed = find(&page, "failed");
    page.rt.update(|s, tx| s.open_row(&failed, tx));
    page.settle();
    assert_eq!(page.rt.state.pulls.page, PrPage::Overview);
    page.cmd(Key::Command('1'));
    let gap = find(&page, "Hours");
    page.rt.update(|s, tx| s.open_row(&gap, tx));
    page.settle();
    assert_eq!(page.rt.state.screen, Screen::Item);
    page.typed("5");
    assert_eq!(page.rt.state.draft.as_ref().unwrap().remaining.text, "5", "the first empty field has the focus");
    page.press(Key::Escape, Mods::default());
    page.press(Key::Escape, Mods::default());
    assert_eq!(page.rt.state.screen, Screen::Home);
}

#[test]
fn a_hidden_row_goes_and_the_next_one_is_selected() {
    let mut page = home();
    let before = page.rt.state.home_rows().len();
    let first = page.rt.state.dash.chosen.clone();
    page.typed("x");
    assert_eq!(page.rt.state.home_rows().len(), before - 1);
    assert!(page.rt.state.dash.chosen.is_some() && page.rt.state.dash.chosen != first);
    assert!(page.under("notice").contains("Hidden"));
}

#[test]
fn the_project_filter_counts_what_waits_elsewhere() {
    let mut page = home();
    page.rt.update(|s, _| s.choose_project("river-demo/Lantern"));
    page.settle();
    assert!(page.under("home-elsewhere").contains("in other projects"));
    page.click("home-elsewhere");
    assert!(page.rt.state.project.is_none());
}

#[test]
fn drafts_marks_and_lists_come_back_after_a_restart() {
    let folder = std::env::temp_dir().join(format!("xtstack-shelf-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let shelf = Shelf::new(&folder);
    let mut page = Page::new(live, true);
    let store = shelf.clone();
    page.rt.update(move |s, _| s.dash.keeper = Some(Arc::new(move |what| keep(&store, &what).unwrap())));
    let edited = Arc::new(Mutex::new(None));
    let seen = edited.clone();
    page.rt.update(move |s, _| {
        s.receive(demo::snapshot());
        s.go(Screen::Work);
        let at = s.items.iter().position(|i| i.description_html.contains("scroll position")).unwrap();
        s.select_item(at);
        let draft = s.draft.as_mut().unwrap();
        draft.state = "Resolved".into();
        draft.description.first().unwrap().insert_user("Kept ");
        *seen.lock().unwrap() = Some((s.selected.clone().unwrap(), draft.description.html()));
        s.widths.set(xtstack_ui::app::Pane::Home, Some(500.0));
        s.choose_project("river-demo/Lantern");
        s.open_new_item();
        let form = s.create.as_mut().unwrap();
        form.title = TextEdit::new("A new title");
        s.save_drafts();
    });
    let (key, html) = edited.lock().unwrap().take().unwrap();
    let stored = Stored::read(&shelf);
    assert!(stored.problems.is_empty() && stored.snapshot.is_some());
    assert!(
        stored.drafts.iter().any(|d| matches!(d, Draft::Item(_))) && stored.drafts.iter().any(|d| matches!(d, Draft::New { .. })),
        "{:?}",
        stored.drafts
    );
    let mut next = App::empty(Mode::Live);
    next.restore(stored);
    assert!(!next.items.is_empty() && next.stale_at.is_some());
    let draft = next.draft_of(&key).unwrap();
    assert_eq!((draft.state.as_str(), draft.description.html()), ("Resolved", html));
    assert_eq!(next.creations.values().next().unwrap().title.text, "A new title");
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn settings_and_widths_are_restored() {
    let mut app = App::empty(Mode::Live);
    let settings = Settings {
        emails: vec![("a@b.c".into(), "x@y.z".into())],
        widths: [("split-home".to_owned(), 500.0)].into(),
        ..Settings::default()
    };
    app.restore(Stored { settings: settings.clone(), marks: Marks::default(), ..Stored::default() });
    assert_eq!((app.widths.save(), app.dash.settings.emails), (settings.widths, settings.emails));
}

#[test]
fn a_url_from_another_org_opens_after_one_read() {
    let mut page = Page::new(live, true);
    page.cmd(Key::Command('k'));
    page.typed("https://dev.azure.com/north-demo/Orchard/_workitems/edit/99999");
    page.press(Key::Enter, Mods::default());
    let (ticket, read) = READS.with(|r| r.lock().unwrap().last().cloned()).unwrap();
    assert!(matches!(&read, Read::Any(Link::Item { org, id: 99999 }) if org == "north-demo"), "{read:?}");
    let mut item = page.rt.state.items[0].clone();
    item.id = 99999;
    page.rt.update(|s, tx| {
        s.receive_read(ticket, Ok(xtstack_core::data::read_dispatch::Data::Any(Matches { items: vec![item], ..Matches::default() })), tx)
    });
    page.settle();
    let state = &page.rt.state;
    assert_eq!((state.screen, state.selected.as_deref()), (Screen::Item, Some("north-demo/99999")));
    assert!(state.palette.is_none());
}

#[test]
fn a_bare_id_with_several_matches_shows_a_choice() {
    let mut page = Page::demo();
    page.cmd(Key::Command('k'));
    page.typed("1234");
    assert!(page.under("palette-list").matches("1234 ").count() >= 3);
    page.press(Key::Down, Mods::default());
    page.press(Key::Enter, Mods::default());
    assert_eq!(page.rt.state.screen, Screen::Item);
    assert_eq!(page.rt.state.items[page.rt.state.selected_index().unwrap()].id, 1234);
}

#[test]
fn an_id_that_does_not_exist_says_so() {
    let mut page = Page::demo();
    page.cmd(Key::Command('k'));
    page.typed("999999");
    page.press(Key::Enter, Mods::default());
    assert!(page.under("palette-dialog").contains("Nothing was found") || page.says("Nothing was found"));
    page.press(Key::Escape, Mods::default());
    assert!(page.rt.state.palette.is_none());
}

#[test]
fn an_opened_pull_request_stays_after_a_refresh() {
    let mut page = Page::new(live, true);
    let mut pr = page.rt.state.prs[0].clone();
    pr.id = 9001;
    page.rt.update(|s, _| {
        s.palette = Some(xtstack_ui::app::Palette {
            text: TextEdit::new("9001"),
            waiting: true,
            answered: Some("9001".into()),
            found: Matches { prs: vec![pr], ..Matches::default() },
            ..Default::default()
        })
    });
    page.rt.update(|s, tx| s.run_hit(0, tx));
    page.settle();
    assert_eq!(page.rt.state.open_pr.as_ref().unwrap().id, 9001);
    let active = page.rt.state.tab_count(xtstack_ui::app::Tab::Active);
    page.rt.update(|s, _| s.receive(demo::snapshot()));
    assert!(page.rt.state.prs.iter().any(|p| p.id == 9001));
    assert_eq!(page.rt.state.tab_count(xtstack_ui::app::Tab::Active), active, "a pull request that was only opened is not in the tabs");
}

#[test]
fn a_command_runs_from_the_palette() {
    let mut page = Page::demo();
    page.cmd(Key::Command('k'));
    page.typed("sprint");
    page.press(Key::Enter, Mods::default());
    assert_eq!(page.rt.state.screen, Screen::Sprint);
}

#[test]
fn settings_keep_the_switches() {
    let mut page = Page::new(live, true);
    page.rt.update(|s, tx| s.open_settings(tx));
    page.settle();
    page.click_scrolled("switch-2");
    let settings = KEPT
        .with(|k| k.lock().unwrap().iter().rev().find_map(|k| if let Keep::Settings(s) = k { Some(Settings::clone(s)) } else { None }))
        .unwrap();
    assert!(!settings.switches.merged && settings.switches.comments);
}

#[test]
fn the_overview_counts_match_the_lists_and_open_the_first_row() {
    let mut page = home();
    let need = page.rt.state.dash.view.need_you;
    assert_eq!(page.under("home-need"), need.to_string());
    let causes: usize = (0..5)
        .filter(|i| page.has(&format!("home-cause-{i}")))
        .map(|i| page.under(&format!("home-cause-{i}")).split(' ').next().unwrap().parse::<usize>().unwrap())
        .sum();
    assert_eq!(causes, need);
    page.click("home-cause-1");
    assert!(page.rt.state.chosen_row().unwrap().reason.text().contains("failed"));
    page.click("home-step-3");
    assert!(page.rt.state.chosen_row().unwrap().reason.text().contains("Ready"));
    page.click("home-step-0");
    assert_eq!(page.rt.state.screen, Screen::PrList);
}

#[test]
fn due_dates_comments_and_waiting_rows_open_their_subject() {
    let mut page = home();
    assert!(!page.says("Sprint hours left"));
    let key = |page: &Page, start: &str| {
        page.all().into_iter().filter_map(|e| e.key).find(|k| k.starts_with(start)).unwrap_or_else(|| panic!("no {start}"))
    };
    let due = key(&page, "due-");
    page.click(&due);
    assert_eq!(page.rt.state.screen, Screen::Item);
    assert!(page.rt.state.selected.as_ref().unwrap().ends_with(due.rsplit('-').next().unwrap()));
    page.press(Key::Escape, Mods::default());
    assert_eq!(page.rt.state.screen, Screen::Home);
    let waiting = key(&page, "waiting-");
    page.rt.update(|_, tx| tx.focus(waiting.clone(), true));
    page.settle();
    let focused: Vec<_> = page.all().iter().filter(|e| e.focused).map(|e| e.key.clone()).collect();
    page.press(Key::Enter, Mods::default());
    assert_eq!((page.rt.state.screen, page.rt.state.pulls.page), (Screen::PrReview, PrPage::Overview), "{focused:?}");
    page.press(Key::Escape, Mods::default());
    let talk = key(&page, "talk-");
    page.rt.update(|_, tx| tx.scroll_into_view(talk.clone()));
    page.settle();
    page.click(&talk);
    assert_eq!((page.rt.state.screen, page.rt.state.pulls.page), (Screen::PrReview, PrPage::Overview));
}

#[test]
fn latest_comments_resolve_mentions_from_home_people() {
    let mut page = Page::new(live, true);
    let mut load = data().1;
    let id = "8ec235d1-d48a-66ab-bcf1-913f9661c768";
    let watch = load.prs.iter_mut().find(|watch| watch.pr.org == "north-demo" && watch.pr.project == "Orchard").expect("no home PR");
    let reviewer = watch.reviewers.first_mut().expect("no reviewer");
    reviewer.person.id = id.into();
    let name = reviewer.person.name.clone();
    let comment =
        watch.threads.iter_mut().flatten().flat_map(|thread| thread.comments.iter_mut()).find(|comment| !comment.mine).expect("no comment");
    comment.body = format!("**Review** for @<{}> and {name}", id.to_uppercase());
    comment.when = "2026-12-25T08:59:00Z".into();
    reply(&mut page, load);
    let talk = page.under("home-talk");
    assert!(talk.contains(&format!("for @{name} and {name}")), "{talk}");
    assert!(!talk.contains("@<") && !talk.contains(id) && !talk.contains(&id.to_uppercase()), "{talk}");
}

#[test]
fn an_item_without_changes_for_days_is_marked() {
    let mut page = Page::new(live, true);
    let mut load = data().1;
    for item in load.items.iter_mut().filter(|w| w.category == "InProgress" && w.done.is_none()) {
        item.item.changed = "2026-12-15T09:00:00Z".into();
    }
    reply(&mut page, load);
    assert!(page.under("home-progress").contains("No change"), "{}", page.under("home-progress"));
}

#[test]
fn cached_comments_drafts_and_merged_rows_show_no_empty_facts() {
    let mut page = Page::new(live, true);
    let mut load = data().1;
    for comment in load.prs.iter_mut().flat_map(|p| p.threads.iter_mut().flatten()).flat_map(|t| &mut t.comments) {
        comment.body.clear();
    }
    let waiting = {
        reply(&mut page, load.clone());
        page.rt.state.dash.view.waiting.clone()
    };
    assert!(page.under("home-talk").contains("Reading the comments"), "{}", page.under("home-talk"));
    assert!(!page.all().iter().filter_map(|e| e.key.as_ref()).any(|k| k.starts_with("talk-")));
    load.prs.iter_mut().find(|w| w.pr.key() == waiting[0]).unwrap().pr.draft = true;
    page.rt.update(|s, _| s.dash.clock = Some(NOW + 121_000));
    page.settle();
    reply(&mut page, load);
    assert!(!page.rt.state.dash.view.waiting.contains(&waiting[0]));
    assert!(page.under("home-flow").contains("draft"));
    assert!(!page.under("home-done").contains(" of "), "{}", page.under("home-done"));
}

#[test]
fn waiting_for_others_shows_reviewers_and_status_without_fake_avatars() {
    let mut page = Page::new(live, true);
    let mut load = data().1;
    reply(&mut page, load.clone());
    let key = page.all().into_iter().filter_map(|e| e.key).find(|k| k.starts_with("waiting-")).expect("waiting row");
    let watch = load.prs.iter_mut().find(|w| format!("waiting-{}-{}", w.pr.org, w.pr.id) == key).expect("waiting PR");
    watch.reviewers.clear();
    watch.checks =
        Some(vec![Check { id: "p".into(), name: "Build".into(), state: CheckState::Queued, blocking: true, build: Some(7), url: None }]);
    page.rt.update(|s, _| s.read_home());
    reply(&mut page, load);
    let root = page.get(&key).expect("waiting row").path;
    let texts: Vec<String> = page.all().into_iter().filter(|e| e.path.starts_with(&root)).filter_map(|e| e.text).collect();
    assert!(texts.iter().any(|t| t == "No reviewer"), "{texts:?}");
    assert!(!texts.iter().any(|t| t == "NR" || t == "CR"), "status was drawn as an avatar: {texts:?}");
    assert!(!page.says("Checks running"));
}
