mod support;

use std::sync::{Arc, Mutex};

use rune::{Key, Mods, TextEdit};
use support::Page;
use xtstack_core::storage::saved_settings::{Settings, TabSettings};
use xtstack_ui::app::{ALL_PROJECTS, App, Keep, Mode, Screen, Stored};
use xtstack_ui::demo;
use xtstack_ui::demo::demo_services::{self, HARBOUR, SIGNAL, WEB, id_of};

const ORCHARD: &str = "north-demo/Orchard";
const LANTERN: &str = "river-demo/Lantern";

fn choose(page: &mut Page, id: &str) {
    page.rt.update(|s, _| s.choose_project(id));
    page.settle();
}

/// All projects, Orchard, Lantern, harbour, signal and WEB. WEB is active.
fn tabs() -> Page {
    let mut page = Page::demo();
    page.rt.update(|s, _| demo_services::add(s, false));
    for id in [ORCHARD.to_owned(), LANTERN.to_owned(), id_of(HARBOUR), id_of(SIGNAL), id_of(WEB)] {
        choose(&mut page, &id);
    }
    page
}

fn active(page: &Page) -> &str {
    page.rt.state.tabs.active()
}

fn ctrl_tab(page: &mut Page, shift: bool) {
    page.press(Key::Tab, Mods { ctrl: true, shift, ..Mods::default() });
}

#[test]
fn a_project_opens_one_tab() {
    let mut page = tabs();
    assert_eq!(page.rt.state.tabs.open().len(), 5);
    choose(&mut page, "North-Demo/orchard");
    assert_eq!((active(&page), page.rt.state.tabs.open().len()), (ORCHARD, 5));
    choose(&mut page, "no-such/project");
    assert_eq!((active(&page), page.rt.state.project), (ALL_PROJECTS, None));
}

#[test]
fn each_tab_keeps_its_own_view() {
    let mut page = tabs();
    choose(&mut page, ORCHARD);
    page.rt.update(|s, _| {
        s.go(Screen::Work);
        s.search = TextEdit::new("the");
        s.refilter();
        let at = s.visible[1];
        s.select_item(at);
    });
    let (rows, chosen) = (page.rt.state.visible.clone(), page.rt.state.selected.clone());
    assert!(!rows.is_empty() && chosen.is_some());
    choose(&mut page, &id_of(SIGNAL));
    assert!(page.rt.state.search.text.is_empty() && page.rt.state.selected.is_none());
    page.rt.update(|s, _| s.go(Screen::PrList));
    assert!(page.rt.state.pr_visible.iter().all(|&i| page.rt.state.prs[i].org == SIGNAL.0));
    choose(&mut page, ORCHARD);
    let s = &page.rt.state;
    assert_eq!((s.screen, s.search.text.as_str()), (Screen::Work, "the"));
    assert_eq!((&s.visible, &s.selected), (&rows, &chosen));
    choose(&mut page, &id_of(SIGNAL));
    assert_eq!(page.rt.state.screen, Screen::PrList);
}

#[test]
fn an_edit_stays_when_its_tab_changes_or_closes() {
    let mut page = tabs();
    choose(&mut page, ORCHARD);
    page.rt.update(|s, _| {
        s.go(Screen::Work);
        let at = s.visible[0];
        s.select_item(at);
        s.draft.as_mut().unwrap().title = TextEdit::new("Not sent");
    });
    let key = page.rt.state.selected.clone().unwrap();
    let waits = page.rt.state.edited_keys().len();
    choose(&mut page, LANTERN);
    assert_eq!((page.rt.state.edited_keys().len(), page.rt.state.draft_of(&key).unwrap().title.text.as_str()), (waits, "Not sent"));
    choose(&mut page, ORCHARD);
    assert_eq!(page.rt.state.draft.as_ref().unwrap().title.text, "Not sent");
    page.cmd(Key::Command('w'));
    assert!(!page.rt.state.tabs.open().iter().any(|id| id == ORCHARD));
    assert_eq!((page.rt.state.edited_keys().len(), page.rt.state.draft_of(&key).unwrap().title.text.as_str()), (waits, "Not sent"));
}

#[test]
fn an_open_pull_request_and_its_words_come_back() {
    let mut page = tabs();
    choose(&mut page, &id_of(HARBOUR));
    page.rt.update(|s, _| {
        s.go(Screen::PrList);
        let at = s.pr_visible[0];
        let key = s.pr_key(at);
        s.open_pr_key(&key);
        s.pulls.words = Some((TextEdit::new("A better title"), TextEdit::new("Why")));
    });
    page.settle();
    let key = page.rt.state.open_key().unwrap();
    choose(&mut page, LANTERN);
    assert!(page.rt.state.screen != Screen::PrReview && page.rt.state.open_key().is_none());
    choose(&mut page, &id_of(HARBOUR));
    let s = &page.rt.state;
    assert_eq!((s.screen, s.open_key()), (Screen::PrReview, Some(key)));
    assert_eq!(s.pulls.words.as_ref().unwrap().0.text, "A better title");
}

#[test]
fn the_active_tab_gives_its_place_to_a_neighbour() {
    let mut page = tabs();
    choose(&mut page, LANTERN);
    page.cmd(Key::Command('w'));
    assert_eq!(active(&page), id_of(HARBOUR));
    choose(&mut page, &id_of(WEB));
    page.cmd(Key::Command('w'));
    assert_eq!(active(&page), id_of(SIGNAL));
    // A tab behind closes without a change in front.
    page.rt.update(|s, _| s.close_tab(ORCHARD));
    assert_eq!((active(&page), page.rt.state.tabs.open().len()), (id_of(SIGNAL).as_str(), 2));
    page.click("project-tabs-close-2");
    page.click("project-tabs-close-1");
    assert_eq!((active(&page), page.rt.state.tabs.open().len()), (ALL_PROJECTS, 0));
}

#[test]
fn all_projects_has_no_close_and_leaves_cmd_w_to_the_window() {
    let mut page = tabs();
    choose(&mut page, ALL_PROJECTS);
    assert!(!page.has("project-tabs-close-0"));
    page.rt.update(|s, tx| {
        let ev = rune::KeyEvent { key: Key::Command('w'), mods: Mods { cmd: true, ..Mods::default() } };
        assert!(!s.on_key(&ev, tx));
        s.close_active_tab();
    });
    assert_eq!(page.rt.state.tabs.open().len(), 5);
}

#[test]
fn keys_walk_the_strip_and_open_the_picker() {
    let mut page = tabs();
    ctrl_tab(&mut page, false);
    assert_eq!(active(&page), ALL_PROJECTS);
    ctrl_tab(&mut page, false);
    assert_eq!(active(&page), ORCHARD);
    ctrl_tab(&mut page, true);
    ctrl_tab(&mut page, true);
    assert_eq!(active(&page), id_of(WEB));
    let shifted = Mods { cmd: true, shift: true, ..Mods::default() };
    page.press(Key::Command('['), shifted);
    assert_eq!(active(&page), id_of(SIGNAL));
    page.press(Key::Command('}'), shifted);
    assert_eq!(active(&page), id_of(WEB));
    page.cmd(Key::Command('t'));
    assert!(page.rt.state.switcher.is_open());
    page.typed("compass");
    page.press(Key::Enter, Mods::default());
    assert_eq!(page.rt.state.tabs.open().last().map(String::as_str), Some("summit-demo/Compass"));
    page.cmd(Key::Command('0'));
    assert_eq!(active(&page), ALL_PROJECTS);
}

#[test]
fn cmd_w_does_not_close_a_tab_under_a_dialog() {
    let mut page = tabs();
    page.rt.update(|s, _| s.show_keys = true);
    page.settle();
    page.cmd(Key::Command('w'));
    assert_eq!((active(&page), page.rt.state.tabs.open().len()), (id_of(WEB).as_str(), 5));
}

#[test]
fn tabs_move_by_pointer_and_by_key() {
    let mut page = tabs();
    let at = |page: &Page, n: usize| {
        let r = page.get(&format!("project-tabs-tab-{n}")).unwrap().rect;
        (r[0] + 40.0, r[1] + r[3] / 2.0)
    };
    let (from, to) = (at(&page, 1), at(&page, 3));
    page.rt.pointer_down(from.0, from.1);
    for step in 1..=12 {
        page.rt.pointer_move(from.0 + (to.0 + 20.0 - from.0) * step as f32 / 12.0, from.1);
        page.rt.frame(1.0 / 60.0);
    }
    page.rt.pointer_up(to.0 + 20.0, to.1);
    page.settle();
    assert_eq!(page.rt.state.tabs.open()[..3], [LANTERN.to_owned(), id_of(HARBOUR), ORCHARD.to_owned()]);
    choose(&mut page, ORCHARD);
    page.rt.update(|s, _| s.nudge_tab(false));
    page.rt.update(|s, _| s.nudge_tab(false));
    // All projects stays first.
    page.rt.update(|s, _| s.nudge_tab(false));
    assert_eq!((page.rt.state.tabs.open()[0].as_str(), page.rt.state.tabs.strip()[0]), (ORCHARD, ALL_PROJECTS));
}

#[test]
fn a_restart_brings_the_tabs_back_before_the_projects() {
    let kept = Arc::new(Mutex::new(Settings::default()));
    let mut page = tabs();
    let store = kept.clone();
    page.rt.update(move |s, _| {
        s.mode = Mode::Live;
        s.dash.keeper = Some(Arc::new(move |what| {
            if let Keep::Settings(settings) = what {
                *store.lock().unwrap() = *settings;
            }
        }));
        s.move_tab(5, 1);
        s.choose_project(&id_of(HARBOUR));
    });
    let settings = kept.lock().unwrap().clone();
    assert_eq!((settings.tabs.open[0].clone(), settings.tabs.active.clone()), (id_of(WEB), Some(id_of(HARBOUR))));

    let mut next = App::empty(Mode::Live);
    next.restore(Stored { settings: settings.clone(), ..Stored::default() });
    assert_eq!((next.tabs.open(), next.tabs.active()), (&settings.tabs.open[..], id_of(HARBOUR).as_str()));
    assert!(next.waits_for_project() && next.in_scope == 0);
    next.receive(demo::snapshot());
    assert!(next.waits_for_project() && next.visible.is_empty(), "the lists of other projects show in a waiting tab");
    demo_services::add(&mut next, false);
    assert!(!next.waits_for_project());
    assert_eq!(next.current_project().map(|p| p.id()), Some(id_of(HARBOUR)));
    assert!(!next.visible.is_empty() && next.visible.iter().all(|&i| next.items[i].org == HARBOUR.0));
}

#[test]
fn saved_tabs_that_are_not_projects_are_dropped() {
    let mut app = App::empty(Mode::Live);
    let open = vec!["".into(), "word".into(), ORCHARD.into(), "North-demo/orchard".into()];
    let tabs = TabSettings { open, active: Some("gone/project".into()) };
    app.restore(Stored { settings: Settings { tabs, ..Settings::default() }, ..Stored::default() });
    assert_eq!((app.tabs.open(), app.tabs.active()), (&[ORCHARD.to_owned()][..], ALL_PROJECTS));
}

#[test]
fn a_waiting_tab_says_why_it_is_empty() {
    let mut page = Page::scene("tabs-waiting", true);
    assert!(page.has("tab-waits") && page.under("tab-waits").contains("harbour"));
    page.click("tab-close");
    assert!(!page.has("tab-waits") && !page.rt.state.tabs.open().contains(&id_of(HARBOUR)));
}

#[test]
fn a_screen_that_the_service_lacks_is_hidden_and_explained() {
    let mut page = tabs();
    let rail = page.under("rail");
    assert!(!rail.contains("PRs") && !rail.contains("Repos") && !rail.contains("Query") && rail.contains("Sprint"), "{rail}");
    page.cmd(Key::Command('3'));
    assert!(page.under("tab-gap").contains("Jira has no pull requests"));
    page.click("tab-gap-work");
    assert_eq!(page.rt.state.screen, Screen::Work);
    choose(&mut page, &id_of(HARBOUR));
    let rail = page.under("rail");
    assert!(rail.contains("PRs") && !rail.contains("Query"), "{rail}");
    choose(&mut page, ORCHARD);
    assert!(page.under("rail").contains("Query"));
}

fn no_raw_organization(page: &Page, at: &str) {
    for e in page.all().iter().filter(|e| e.key.as_deref() != Some("account")) {
        for text in [&e.text, &e.label].into_iter().flatten().filter(|t| !t.contains("@example.com on ")) {
            assert!(!["github:", "gitlab:", "jira:"].iter().any(|raw| text.contains(raw)), "{at}: {text}");
        }
    }
}

#[test]
fn a_raw_organization_never_shows() {
    let mut page = tabs();
    for id in [ALL_PROJECTS.to_owned(), id_of(HARBOUR), id_of(SIGNAL), id_of(WEB)] {
        choose(&mut page, &id);
        for screen in [Screen::Home, Screen::Work, Screen::PrList, Screen::Sprint, Screen::Board, Screen::Repos] {
            page.rt.update(|s, _| s.go(screen));
            page.settle();
            no_raw_organization(&page, &format!("{id} {screen:?}"));
        }
        page.rt.update(|s, _| {
            s.go(Screen::Work);
            s.open_menu = Some("filter-org");
        });
        page.settle();
        no_raw_organization(&page, &format!("{id} filter"));
        page.rt.update(|s, _| {
            s.open_menu = None;
            let at = s.visible.iter().copied().find(|&i| s.items[i].org.contains(':')).unwrap_or(s.visible[0]);
            s.open_item(at);
        });
        page.settle();
        no_raw_organization(&page, &format!("{id} item"));
        if id != id_of(WEB) {
            page.rt.update(|s, _| {
                s.go(Screen::PrList);
                let at =
                    (0..s.prs.len()).find(|&i| id == ALL_PROJECTS && s.prs[i].org.contains(':') || id.starts_with(&s.prs[i].org)).unwrap();
                let key = s.pr_key(at);
                s.open_pr_key(&key);
            });
            page.settle();
            no_raw_organization(&page, &format!("{id} pull request"));
        }
    }
}

#[test]
fn a_service_without_hours_shows_no_plan() {
    let page = Page::scene("tabs-sprint", true);
    assert!(page.has("sprint-count") && !page.has("sprint-hours") && !page.has("sprint-missing"));
    assert!(!page.says("Remaining") && page.says("WEB-118"));
    let page = Page::scene("tabs-item", true);
    assert!(page.under("item-id").contains("WEB-121"));
    for name in ["Remaining", "Estimate", "Start date", "Area", "Acceptance criteria", "Repro steps"] {
        assert!(!page.says(name), "{name}");
    }
}

#[test]
fn the_columns_button_counts_only_what_the_service_has() {
    let mut page = Page::scene("tabs-sprint", true);
    page.click("sprint-columns");
    assert!(!page.says("Remaining") && !page.says("Estimate") && page.says("Assigned to"));
    let jira = page.rt.state.table_visible_count(Screen::Sprint);
    choose(&mut page, ORCHARD);
    assert_eq!(page.rt.state.table_visible_count(Screen::Sprint), jira + 4);
}

#[test]
fn files_are_offered_only_where_they_can_be_sent() {
    let mut page = Page::scene("tabs-item", true);
    assert!(!page.has("file-attach") && !page.has("file-paste") && !page.says("Paste a screenshot"));
    assert!(!page.says("rev 1"), "Jira has no revision number");
    page.rt.update(|s, _| s.attach_paths(&["/no/such.png".into()]));
    let said = page.rt.state.notice.clone().unwrap_or_default();
    assert!(said.contains("cannot send files or pictures to Jira") && page.rt.state.plan.is_none(), "{said}");
    let page = Page::scene("item", true);
    assert!(page.has("file-attach") && page.says("rev "));
}

#[test]
fn the_strip_has_tab_roles_names_and_the_state() {
    let page = tabs();
    let list = page.all().into_iter().find(|e| e.role == "tablist").expect("no tab list");
    assert!(list.label.is_some());
    for at in 0..=5 {
        let tab = page.get(&format!("project-tabs-tab-{at}")).unwrap();
        assert_eq!((tab.role, tab.focusable || at != 5), ("tab", true));
        assert!(tab.label.as_deref().or(tab.text.as_deref()).is_some_and(|l| !l.is_empty()), "tab {at} has no name");
    }
    let label = page.get("project-tabs-tab-3").unwrap().label.unwrap();
    assert!(label.contains("birch-demo/harbour") && label.contains("GitHub") && label.contains("3 to review"), "{label}");
    let close = page.get("project-tabs-close-5").unwrap();
    assert!(close.label.unwrap().contains("WEB"));
    // The close button is at the right end of its tab.
    let tab = page.get("project-tabs-tab-5").unwrap().rect;
    assert!(close.rect[0] > tab[0] + tab[2] / 2.0 && close.rect[0] + close.rect[2] <= tab[0] + tab[2]);
}

#[test]
fn the_tabs_share_the_width_then_scroll_to_the_active_one() {
    for (size, scale) in [((1440.0, 900.0), 100), ((1100.0, 720.0), 100), ((1100.0, 720.0), 125), ((1440.0, 900.0), 150)] {
        let mut page = Page::scene_at("tabs-many", true, size);
        page.set_scale(scale);
        let count = page.rt.state.tabs.open().len();
        for at in [count, 1, 5] {
            let id = page.rt.state.tabs.open()[at - 1].clone();
            choose(&mut page, &id);
            page.settle();
            let (tab, all, add) = (
                page.get(&format!("project-tabs-tab-{at}")).unwrap().rect,
                page.get("project-tabs-tab-0").unwrap().rect,
                page.get("project").unwrap().rect,
            );
            assert!(
                tab[0] >= all[0] + all[2] - 1.0 && tab[0] + tab[2] <= add[0] + 1.0,
                "{size:?} {scale}% tab {at}: {tab:?} {all:?} {add:?}"
            );
        }
        let widths: Vec<f32> = (1..=count).filter_map(|n| page.get(&format!("project-tabs-tab-{n}"))).map(|e| e.rect[2]).collect();
        assert!(widths.iter().all(|w| (w - widths[0]).abs() < 1.0), "{widths:?}");
        assert!(page.overflows().is_empty(), "{size:?} {scale}%: {:?}", page.overflows());
    }
}
