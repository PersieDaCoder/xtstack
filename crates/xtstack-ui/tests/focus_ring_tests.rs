mod support;

use rune::{Key, Mods};
use support::Page;
use xtstack_ui::app::{App, Screen, row_id};

/// Opening a screen moves keyboard focus there without painting Rune's focus ring.
fn assert_focused_without_ring(page: &Page, expected: &str, what: &str) {
    let focused = page.focused().unwrap_or_else(|| panic!("{what}: nothing has keyboard focus"));
    assert_eq!(focused.key.as_deref(), Some(expected), "{what}: focus is on {:?}, not {expected:?}", focused.key);
    assert!(!focused.focus_visible, "{what}: the focus ring is visible around {expected:?} ({:?})", focused.path);
}

/// The first Home row is keyed after its subject, which the demo data may reorder.
fn assert_home_row_focused_without_ring(page: &Page, what: &str) -> String {
    let focused = page.focused().unwrap_or_else(|| panic!("{what}: nothing has keyboard focus"));
    let key = focused.key.clone().unwrap_or_default();
    assert!(key.starts_with("row-"), "{what}: focus is on {key:?}, not a Home row ({:?})", focused.path);
    assert!(!focused.focus_visible, "{what}: the focus ring is visible around the Home row {key:?} ({:?})", focused.path);
    key
}

fn assert_row_focused_with_ring(page: &Page, what: &str) -> String {
    let focused = page.focused().unwrap_or_else(|| panic!("{what}: nothing has keyboard focus"));
    let key = focused.key.clone().unwrap_or_default();
    assert!(key.starts_with("row-"), "{what}: focus is on {key:?}, not a Home row ({:?})", focused.path);
    assert!(focused.focus_visible, "{what}: keyboard focus does not show a ring on the Home row {key:?}");
    key
}

#[test]
fn startup_and_programmatic_screen_opens_leave_no_ring() {
    // The demo app's real `on_ready` hook: `handle.update(|s, tx| s.show(Screen::Home, tx))`.
    // No key brought the open, so the Home row takes keyboard focus without a ring.
    let app = rune::App::new(xtstack_ui::spec(App::demo));
    let handle = app.handle();
    let mut rt = app
        .on_ready(move |_| {
            handle.update(|s: &mut App, tx| s.show(Screen::Home, tx));
        })
        .headless_runtime_with_on_ready(xtstack_ui::SIZE, rune::Env::new(true, 1.0));
    for _ in 0..40 {
        rt.frame(1.0 / 60.0);
    }
    let page = Page { rt };
    assert_home_row_focused_without_ring(&page, "startup Home");

    // `focus_screen` is also called from background work and pointer handlers with the same
    // ringless transaction; the whole table must not light up.
    for (screen, expected, what) in [
        (Screen::Work, "table", "startup Work"),
        (Screen::PrList, "table", "startup PR list"),
        (Screen::Sprint, "choose-project-0", "startup Sprint without a project"),
        (Screen::Query, "choose-project-0", "startup Query without a project"),
    ] {
        let mut page = Page::new(App::demo, true);
        page.rt.update(|s, tx| s.show(screen, tx));
        page.settle();
        assert_focused_without_ring(&page, expected, what);
    }

    // With a project picked, Sprint lands on the table and Query on its Run control.
    let mut page = Page::scene("project-work", true);
    page.rt.update(|s, tx| s.show(Screen::Sprint, tx));
    page.settle();
    assert_focused_without_ring(&page, "table", "startup Sprint with a project");
    let mut page = Page::scene("project-work", true);
    page.rt.update(|s, tx| s.show(Screen::Query, tx));
    page.settle();
    assert_focused_without_ring(&page, "query-run", "startup Query with a project");

    // Opening Review programmatically focuses its file-diff document without framing the pane.
    let mut page = Page::scene("review", true);
    page.rt.update(|s, tx| s.show(Screen::PrReview, tx));
    page.settle();
    assert_focused_without_ring(&page, "diff", "startup Review");
}

#[test]
fn pointer_screen_opens_leave_no_ring_on_the_table_list_or_row() {
    // PR list opened by clicking the rail: the list itself has focus, without the stray ring.
    let mut page = Page::scene("work", true);
    page.click("rail-prs");
    assert_eq!(page.rt.state.screen, Screen::PrList);
    assert_focused_without_ring(&page, "table", "clicking rail PRs");

    // Work opened by clicking the rail.
    let mut page = Page::scene("inbox", true);
    page.click("rail-work");
    assert_eq!(page.rt.state.screen, Screen::Work);
    assert_focused_without_ring(&page, "table", "clicking rail Work");

    // Home opened by clicking the rail: the first row takes focus without a ring.
    let mut page = Page::scene("inbox", true);
    page.click("rail-home");
    assert_eq!(page.rt.state.screen, Screen::Home);
    assert_home_row_focused_without_ring(&page, "clicking rail Home");

    // A click on a Home summary chip jumps to its row without lighting the row. Which chip
    // moves the chosen row depends on the demo data, so try the jump chips in order.
    let mut page = Page::scene("home", true);
    let candidates: Vec<String> = page
        .all()
        .into_iter()
        .filter_map(|e| e.key)
        .filter(|key| key.starts_with("home-cause-") || (key.starts_with("home-step-") && key != "home-step-0"))
        .collect();
    let mut moved = false;
    for key in candidates {
        let before = page.rt.state.dash.chosen.clone();
        page.click(&key);
        if page.rt.state.dash.chosen == before {
            continue;
        }
        let after = assert_home_row_focused_without_ring(&page, &format!("clicking Home summary chip {key}"));
        assert_eq!(page.rt.state.dash.chosen.as_deref(), after.strip_prefix("row-"));
        moved = true;
        break;
    }
    assert!(moved, "no Home summary chip moved the chosen row");

    // Sprint and Query without a project focus their project chooser, not a framed table.
    let mut page = Page::scene("work", true);
    page.click("rail-sprint");
    assert_eq!(page.rt.state.screen, Screen::Sprint);
    assert_focused_without_ring(&page, "choose-project-0", "clicking rail Sprint without a project");

    let mut page = Page::scene("work", true);
    page.click("rail-query");
    assert_eq!(page.rt.state.screen, Screen::Query);
    assert_focused_without_ring(&page, "choose-project-0", "clicking rail Query without a project");

    // With a project, Sprint focuses the table and Query focuses Run; neither shows a ring.
    let mut page = Page::scene("project-work", true);
    page.click("rail-sprint");
    assert_eq!(page.rt.state.screen, Screen::Sprint);
    assert_focused_without_ring(&page, "table", "clicking rail Sprint with a project");

    let mut page = Page::scene("project-work", true);
    page.click("rail-query");
    assert_eq!(page.rt.state.screen, Screen::Query);
    assert_focused_without_ring(&page, "query-run", "clicking rail Query with a project");
}

#[test]
fn pointer_opened_reviews_do_not_frame_the_overview_document() {
    // Click a PR row in the inbox: Review opens with focus on its overview, no ring around it.
    let mut page = Page::scene("inbox", true);
    let index = page.rt.state.pr_visible[0];
    let key = page.rt.state.pr_key(index);
    page.click(&key);
    assert_eq!(page.rt.state.screen, Screen::PrReview);
    assert_focused_without_ring(&page, "pr-overview", "clicking an inbox PR row");

    // A PR row on Home opens the same way.
    let mut page = Page::scene("home", true);
    let row = page
        .rt
        .state
        .dash
        .view
        .groups
        .iter()
        .flat_map(|g| &g.rows)
        .find(|r| matches!(r.target, xtstack_core::home::home_view_model::Target::Pr(_)))
        .map(|r| format!("row-{}", row_id(r)))
        .expect("the Home demo has a pull request row");
    assert!(page.has(&row), "the Home PR row {row:?} is not showing");
    page.click(&row);
    assert_eq!(page.rt.state.screen, Screen::PrReview);
    assert_focused_without_ring(&page, "pr-overview", "clicking a Home PR row");
}

#[test]
fn keyboard_shortcuts_and_navigation_still_show_the_focus_ring() {
    // Cmd+2 Work: keyboard open shows the ring on the table.
    let mut page = Page::scene("inbox", true);
    page.cmd(Key::Command('2'));
    let focused = page.focused().expect("Cmd+2: nothing focused");
    assert_eq!(focused.key.as_deref(), Some("table"));
    assert!(focused.focus_visible, "Cmd+2 Work: keyboard focus does not show a ring");

    // Cmd+3 PR list: keyboard open shows the ring on the list.
    let mut page = Page::scene("work", true);
    page.cmd(Key::Command('3'));
    let focused = page.focused().expect("Cmd+3: nothing focused");
    assert_eq!(focused.key.as_deref(), Some("table"));
    assert!(focused.focus_visible, "Cmd+3 PR list: keyboard focus does not show a ring");

    // Cmd+1 Home: keyboard open shows the ring on the first row.
    let mut page = Page::scene("work", true);
    page.cmd(Key::Command('1'));
    assert_row_focused_with_ring(&page, "Cmd+1 Home");

    // Cmd+4/Cmd+5 without a project focus the project chooser with a ring, and choosing a
    // project from the keyboard keeps the ring on the table (layout_014 checks the keys).
    let mut page = Page::scene("work", true);
    page.cmd(Key::Command('4'));
    let focused = page.focused().expect("Cmd+4: nothing focused");
    assert_eq!(focused.key.as_deref(), Some("choose-project-0"));
    assert!(focused.focus_visible, "Cmd+4 Sprint chooser: keyboard focus does not show a ring");
    page.press(Key::Text(" ".into()), Mods::default());
    assert_eq!(page.rt.state.screen, Screen::Sprint);
    assert_eq!(page.focused().and_then(|e| e.key), Some("table".into()));
    assert!(
        page.focused().expect("Sprint table after Space").focus_visible,
        "Sprint table after choosing a project by keyboard does not show a ring"
    );

    let mut page = Page::scene("work", true);
    page.cmd(Key::Command('5'));
    let focused = page.focused().expect("Cmd+5: nothing focused");
    assert_eq!(focused.key.as_deref(), Some("choose-project-0"));
    assert!(focused.focus_visible, "Cmd+5 Query chooser: keyboard focus does not show a ring");

    // A pointer-opened Work table has no ring, then Tab moves keyboard focus on with a ring.
    let mut page = Page::scene("inbox", true);
    page.click("rail-work");
    assert_focused_without_ring(&page, "table", "pointer Work before Tab");
    page.press(Key::Tab, Mods::default());
    let focused = page.focused().expect("Tab after pointer Work: nothing focused");
    assert_ne!(focused.key.as_deref(), Some("table"), "Tab did not move focus off the table");
    assert!(focused.focus_visible, "Tab after pointer Work: keyboard focus does not show a ring");

    // Arrow navigation on Home lights the row after a pointer-open without a ring.
    let mut page = Page::scene("inbox", true);
    page.click("rail-home");
    let first = assert_home_row_focused_without_ring(&page, "pointer Home before Down");
    page.press(Key::Down, Mods::default());
    let next = assert_row_focused_with_ring(&page, "Down after pointer Home");
    assert_ne!(first, next, "Down did not move the focused Home row");
}
