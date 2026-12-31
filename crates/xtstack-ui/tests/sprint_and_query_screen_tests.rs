mod support;

use std::sync::{Arc, Mutex};

use rune::{Key, Mods, TextEdit};
use support::Page;
use xtstack_core::data::read_dispatch::{Reply, Request};
use xtstack_core::model::{Hours, ItemSet, SprintPlan};
use xtstack_core::storage::store::LocalQuery;
use xtstack_ui::app::{App, CREATE_TITLE, Mode, Pane, Screen};
use xtstack_ui::demo;

const SMALL: (f32, f32) = (1100.0, 640.0);

fn text(page: &mut Page, key: &str) {
    page.press(Key::Text(key.into()), Mods::default());
}

fn width(page: &Page, key: &str) -> f32 {
    page.get(key).unwrap_or_else(|| panic!("no {key}")).rect[2]
}

fn drag(page: &mut Page, from: (f32, f32), to: (f32, f32)) {
    page.rt.pointer_down(from.0, from.1);
    for step in 1..=12 {
        let part = step as f32 / 12.0;
        page.rt.pointer_move(from.0 + (to.0 - from.0) * part, from.1 + (to.1 - from.1) * part);
        page.rt.frame(1.0 / 60.0);
    }
    page.rt.pointer_up(to.0, to.1);
    page.settle();
}

fn middle(page: &Page, key: &str) -> (f32, f32) {
    let [x, y, w, h] = page.get(key).unwrap_or_else(|| panic!("no {key}")).rect;
    (x + w / 2.0, y + h / 2.0)
}

#[test]
fn the_rail_has_only_screens_that_work() {
    let mut page = Page::demo();
    let screens: Vec<String> = page.all().into_iter().filter_map(|e| e.key).filter(|key| key.starts_with("rail-")).collect();
    assert_eq!(screens, ["rail-home", "rail-work", "rail-prs", "rail-sprint", "rail-query", "rail-board", "rail-repos", "rail-runs"]);
    for (key, screen) in [("rail-board", Screen::Board), ("rail-repos", Screen::Repos), ("rail-query", Screen::Query)] {
        page.click(key);
        assert_eq!(page.rt.state.screen, screen, "{key}");
    }
    assert!(page.has("settings-open") && page.has("sidebar-accounts") && page.has("sidebar-keys"));
    page.click("sidebar-toggle");
    assert_eq!(page.under("rail"), "");
    assert!(!page.says("Not in this prototype"));
}

#[test]
fn dividers_drag_step_by_key_and_reset() {
    for (scene, handle, pane, sign) in [
        ("work-selected", "split-preview-handle", "detail", -1.0),
        ("item", "split-side-handle", "item-side-summit-demo/1001", -1.0),
        ("review", "split-files-handle", "tree-pane", 1.0),
        ("query", "split-saved-handle", "query-saved", 1.0),
    ] {
        let mut page = Page::scene(scene, true);
        let before = width(&page, pane);
        let from = middle(&page, handle);
        drag(&mut page, from, (from.0 + 40.0 * sign, from.1));
        assert!((width(&page, pane) - before - 40.0).abs() < 3.0, "{handle}: {before} to {}", width(&page, pane));
        let from = middle(&page, handle);
        drag(&mut page, from, (from.0 - 2000.0 * sign, from.1));
        assert!(width(&page, pane) >= 150.0, "{handle} closed the pane");
        let at = middle(&page, handle);
        for _ in 0..2 {
            page.rt.pointer_down(at.0, at.1);
            page.rt.pointer_up(at.0, at.1);
        }
        page.settle();
        assert!((width(&page, pane) - before).abs() < 1.5, "{handle} did not reset: {}", width(&page, pane));
        page.rt.update(move |_, tx| tx.focus(handle, true));
        page.settle();
        page.press(if sign > 0.0 { Key::Right } else { Key::Left }, Mods::default());
        assert!(width(&page, pane) > before, "{handle} does not move by key");
    }
}

#[test]
fn a_dragged_width_stays_for_the_session() {
    let mut page = Page::scene("work-selected", true);
    page.rt.update(|s, _| s.widths.set(Pane::Preview, Some(500.0)));
    page.cmd(Key::Command('3'));
    page.cmd(Key::Command('2'));
    assert!((width(&page, "detail") - 500.0).abs() < 1.5);
}

#[test]
fn the_list_is_complete_at_the_smallest_size() {
    for scene in ["work-selected", "work-filtered", "work-edited"] {
        let mut page = Page::scene_at(scene, true, SMALL);
        let list = page.get("work-list").unwrap().rect;
        let edge = list[0] + list[2] + 0.5;
        page.click("task-filter");
        assert!(page.has("filter-panel"), "{scene}: no filter panel");
        for key in ["search", "task-filter", "filter-sprint", "filter-state"] {
            let e = page.get(key).unwrap_or_else(|| panic!("{scene}: no {key}"));
            assert!(e.rect[0] >= list[0] && e.rect[0] + e.rect[2] <= edge, "{scene}: {key} is cut {:?}", e.rect);
        }
        if scene == "work-filtered" {
            let clear = page.get("clear-filters").unwrap().rect;
            assert!(clear[0] + clear[2] <= edge, "{clear:?}");
        }
        let last = if page.rt.state.missing_plan { "Missing" } else { "Changed" };
        let changed = page.all().into_iter().find(|e| e.text.as_deref() == Some(last)).unwrap_or_else(|| panic!("no {last} column")).rect;
        assert!(changed[0] + changed[2] <= edge, "{scene}: {changed:?}");
        if page.rt.state.selected.is_none() {
            continue;
        }
        let pane = page.get("detail").unwrap().rect;
        for key in ["review-changes", "more-actions", "open-item"] {
            let e = page.get(key).unwrap_or_else(|| panic!("{scene}: no {key}")).rect;
            assert!(e[0] >= pane[0] && e[0] + e[2] <= pane[0] + pane[2] + 0.5, "{scene}: {key} is cut {e:?}");
        }
    }
}

#[test]
fn the_sprint_screen_shows_the_current_sprint_and_its_totals() {
    let mut page = Page::scene("sprint-mine", true);
    assert!(page.under("sprint-picker").contains("Sprint 42"));
    assert_eq!(page.under("sprint-dates"), "14 Dec \u{2013} 01 Jan");
    assert!(page.under("sprint-left").contains("work days left"));
    assert!(!page.has("sprint-people") && !page.has("people-mine") && !page.has("people-everyone"));
    let state = &page.rt.state;
    assert!(state.board.everyone && state.board.totals.items > 20);
    let open: Vec<_> = state.board.rows.iter().map(|r| &state.items[r.index]).filter(|i| i.state != "Closed").collect();
    let hours: f64 = open.iter().filter_map(|i| i.remaining_work).map(|h| h.get()).sum();
    assert_eq!(state.board.totals.remaining, hours);
    assert!(page.under("sprint-hours").contains(&format!("{hours} h")));
    page.click("sprint-missing");
    let state = &page.rt.state;
    assert!(!state.board.rows.is_empty() && state.board.rows.len() < 27);
    assert!(page.says("Missing"));
}

#[test]
fn the_sprint_picker_and_the_team_picker_change_the_items() {
    let mut page = Page::scene("sprint", true);
    let now = page.rt.state.board.rows.clone();
    text(&mut page, "[");
    assert!(page.under("sprint-picker").contains("Sprint 41"));
    assert_ne!(page.rt.state.board.rows, now);
    page.click("sprint-next");
    assert_eq!(page.rt.state.board.rows, now);
    page.click("team-picker");
    page.click("team-picker-1");
    assert_ne!(page.rt.state.board.plan.team.as_deref(), Some("Orchard Team"));
}

#[test]
fn a_story_folds_and_the_item_opens_and_returns_to_the_sprint() {
    let mut page = Page::scene("sprint", true);
    let all = page.rt.state.board.rows.len();
    let at = page.rt.state.board.rows.iter().position(|r| r.open == Some(true)).unwrap();
    let key = page.rt.state.item_key(page.rt.state.board.rows[at].index);
    page.rt.update(|s, _| s.toggle_row(&key, false));
    page.settle();
    assert!(page.rt.state.board.rows.len() < all);
    page.click(&key);
    assert_eq!(page.focused().and_then(|e| e.key), None, "Enter must not press a control of the top row");
    page.press(Key::Enter, Mods::default());
    assert_eq!((page.rt.state.screen, page.rt.state.open_menu), (Screen::Item, None));
    page.press(Key::Escape, Mods::default());
    assert_eq!((page.rt.state.screen, page.rt.state.selected.as_deref()), (Screen::Sprint, Some(key.as_str())));
}

#[test]
fn a_dragged_card_is_an_unsent_state_change_that_goes_through_review() {
    let mut page = Page::scene("sprint-taskboard", true);
    let index = page.rt.state.column_cards("New")[0];
    let (key, before) = (page.rt.state.item_key(index), page.rt.state.items[index].clone());
    let from = middle(&page, &format!("card-{key}"));
    let to = middle(&page, "lane-Active");
    drag(&mut page, from, to);
    assert_eq!(page.rt.state.items[index], before);
    assert_eq!(page.rt.state.shown_state(index), "Active");
    assert!(page.rt.state.column_cards("Active").contains(&index));
    page.click("review-changes");
    let dialog = page.under("review-dialog");
    assert!(dialog.contains("New\nActive") && dialog.contains(&format!("Writing as {} to {}", before.account, before.org)), "{dialog}");
    page.cmd(Key::Enter);
    assert_eq!(page.rt.state.items[index].state, "Active");
    assert!(page.under("notice").contains("nothing was sent"));
}

#[test]
fn a_card_cannot_skip_to_a_state_that_ado_refuses() {
    let mut page = Page::scene("sprint-taskboard", true);
    let index = page.rt.state.column_cards("New")[0];
    page.rt.update(|s, _| s.move_card(index, "Closed"));
    page.settle();
    assert_eq!(page.rt.state.shown_state(index), "New");
    assert!(page.under("notice").contains("cannot go from New to Closed"));
}

#[test]
fn cards_move_by_keyboard() {
    let mut page = Page::scene("sprint-taskboard", true);
    let index = page.rt.state.column_cards("New")[0];
    page.rt.update(|s, tx| {
        s.select_item(index);
        s.focus_screen(tx);
    });
    page.settle();
    page.press(Key::Right, Mods { shift: true, ..Mods::default() });
    assert_eq!(page.rt.state.shown_state(index), "Active");
    page.press(Key::Down, Mods::default());
    assert_ne!(page.rt.state.selected_index(), Some(index));
    page.press(Key::Enter, Mods::default());
    assert_eq!(page.rt.state.screen, Screen::Item);
    page.press(Key::Escape, Mods::default());
    assert_eq!(page.rt.state.screen, Screen::Sprint);
}

#[test]
fn a_live_sprint_asks_for_sprints_then_items_and_shows_what_failed() {
    let mut page = Page::new(
        || {
            let mut app = App::empty(Mode::Live);
            app.receive(demo::snapshot());
            app.choose_project("north-demo/Orchard");
            app
        },
        true,
    );
    let asked: Arc<Mutex<Vec<(u32, Request)>>> = Arc::default();
    let log = asked.clone();
    page.rt.update(move |s, _| s.asker = Some(Arc::new(move |ticket, request| log.lock().unwrap().push((ticket, request)))));
    page.click("rail-sprint");
    assert!(page.says("Reading the sprint"));
    let (ticket, request) = asked.lock().unwrap()[0].clone();
    assert!(matches!(request, Request::Sprints { .. }));
    let (items, today) = (demo::snapshot().work_items, demo::today());
    let Ok(Reply::Sprints(plan)) = demo::answer(&items, today, &request) else { panic!("no plan") };
    let plan = SprintPlan { notes: vec!["DEMO: list teams failed: scope Project and Team (read)".into()], ..plan };
    page.rt.update(|s, _| {
        s.today = today;
        s.answer(ticket, Ok(Reply::Sprints(plan)));
    });
    page.settle();
    let (ticket, request) = asked.lock().unwrap()[1].clone();
    assert!(matches!(request, Request::SprintItems { .. }));
    page.rt.update(|s, _| s.answer(ticket - 1, Ok(Reply::Items(ItemSet::default()))));
    let reply = demo::answer(&items, today, &request);
    page.rt.update(|s, _| s.answer(ticket, reply));
    page.settle();
    assert!(page.rt.state.board.rows.len() > 20);
    assert!(page.under("sprint-notes").contains("Project and Team (read)"));
    let index = page.rt.state.board.cards[0];
    page.rt.update(|s, _| s.move_card(index, "Closed"));
    page.settle();
    assert!(page.under("notice").contains("read-only") && page.rt.state.edited_keys().is_empty());
}

#[test]
fn a_saved_query_runs_and_its_result_opens() {
    let mut page = Page::scene("query", true);
    page.click("server/open-tasks");
    assert!(!page.rt.state.queries.rows.is_empty() && page.rt.state.queries.name.text == "My open tasks");
    let state = &page.rt.state;
    assert!(state.queries.rows.iter().all(|r| state.items[r.index].kind == "Task" && state.is_me(&state.items[r.index].assigned_to)));
    page.rt.update(|s, tx| s.focus_screen(tx));
    page.settle();
    assert!(page.has("detail"));
    page.press(Key::Enter, Mods::default());
    assert_eq!(page.rt.state.screen, Screen::Item);
    page.press(Key::Escape, Mods::default());
    assert_eq!(page.rt.state.screen, Screen::Query);
}

#[test]
fn rows_and_text_are_two_views_of_one_query() {
    let mut page = Page::scene("query", true);
    page.click("clause-add");
    let last = page.rt.state.queries.clauses.len() - 1;
    page.click(&format!("clause-field-{last}"));
    page.click("field-state");
    page.click(&format!("clause-value-{last}"));
    page.typed("Active");
    assert!(page.rt.state.queries.text.text.contains("[System.State] = 'Active'"), "{}", page.rt.state.queries.text.text);
    page.cmd(Key::Enter);
    let state = &page.rt.state;
    assert!(!state.queries.rows.is_empty() && state.queries.rows.iter().all(|r| state.items[r.index].state == "Active"));
    page.click("mode-text");
    page.rt.update(|s, _| {
        s.queries.text = TextEdit::new("SELECT [System.Id], [System.Title] FROM WorkItems WHERE [System.State] = 'New'");
        s.queries.text_changed();
    });
    page.settle();
    assert!(page.has("query-stale"));
    page.click("mode-rows");
    assert_eq!(page.rt.state.queries.clauses.len(), 1);
    assert_eq!(page.rt.state.queries.clauses[0].value.text, "New");
}

#[test]
fn text_that_the_rows_cannot_show_still_runs_and_is_not_changed() {
    let mut page = Page::scene("query-text-only", true);
    let before = page.rt.state.queries.text.text.clone();
    assert!(page.has("query-text-only") && !page.has("clause-0"));
    page.click("query-run");
    assert_eq!(page.rt.state.queries.text.text, before);
}

#[test]
fn a_tree_query_shows_parents_with_children() {
    let page = Page::scene("query-tree", true);
    assert!(page.rt.state.queries.rows.iter().any(|r| r.depth > 0) && page.rt.state.queries.rows.iter().any(|r| r.open == Some(true)));
}

#[test]
fn save_keeps_the_query_on_this_mac_only() {
    let mut page = Page::scene("query", true);
    let kept: Arc<Mutex<Vec<LocalQuery>>> = Arc::default();
    let log = kept.clone();
    page.rt.update(move |s, _| {
        s.queries.saver = Some(Arc::new(move |all: &[LocalQuery]| {
            *log.lock().unwrap() = all.to_vec();
            Ok(())
        }));
    });
    assert!(page.disabled("query-save"));
    page.click("query-name");
    page.typed("My list");
    page.click("query-save");
    assert_eq!(kept.lock().unwrap()[0].name, "My list");
    assert!(page.under("notice").contains("Azure DevOps was not changed") && page.has("local/My list"));
    page.click("query-remove");
    assert!(kept.lock().unwrap().is_empty());
}

#[test]
fn the_saved_tree_is_searchable() {
    let mut page = Page::scene("query", true);
    page.click("query-search");
    page.typed("urgent");
    assert!(page.has("server/urgent") && !page.has("server/open-tasks"));
}

#[test]
fn columns_change_the_table() {
    let mut page = Page::scene("query-results", true);
    page.rt.update(|s, _| s.selected = None);
    page.click("query-columns");
    page.click("column-tags");
    page.press(Key::Escape, Mods::default());
    assert!(page.has("System.Tags"));
}

#[test]
fn a_new_item_needs_a_title_and_a_description_and_sends_nothing() {
    let mut page = Page::scene("project-work", true);
    let place = page.rt.state.place().unwrap();
    let before = page.rt.state.items.clone();
    page.rt.update(|s, tx| s.start_new_item(tx));
    page.settle();
    assert!(page.under("creating-as").contains(&place.account) && page.under("creating-as").contains(&place.project));
    assert!(page.rt.state.create.as_ref().unwrap().description.text.contains("Done when:"));
    page.cmd(Key::Enter);
    assert!(!page.has("create-confirm"));
    page.typed("Add a button");
    assert!(page.under("create-problem").contains("description"));
    page.click("create-description");
    page.cmd(Key::Down);
    page.typed("Nothing");
    page.cmd(Key::Enter);
    let dialog = page.under("create-review-dialog");
    assert!(dialog.contains(&format!("Writing as {} to {}", place.account, place.org)) && dialog.contains("sends nothing"), "{dialog}");
    assert!(dialog.to_lowercase().contains("create task"));
    let focused = page.all().into_iter().find(|e| e.focused).map(|e| e.key);
    assert_eq!(focused, Some(Some("create-back".into())));
    page.press(Key::Enter, Mods::default());
    assert!(page.has("create-review-dialog") && page.rt.state.notice.is_none(), "plain Enter must not send");
    page.press(Key::Text(" ".into()), Mods::default());
    assert!(page.has("create-dialog"));
    page.cmd(Key::Enter);
    page.cmd(Key::Enter);
    assert!(page.rt.state.create.is_none() && page.under("notice").contains("nothing was sent"));
    assert_eq!(page.rt.state.items, before);
    page.rt.update(|s, tx| s.start_new_item(tx));
    page.settle();
    assert_eq!(page.rt.state.create.as_ref().unwrap().title.text, "Add a button");
}

#[test]
fn a_story_has_its_own_template() {
    let mut page = Page::scene("create", true);
    page.click("create-kind");
    page.click("create-kind-0");
    let form = page.rt.state.create.as_ref().unwrap();
    assert!(form.kind == "User Story" && form.description.text.contains("I want") && form.criteria.text.contains("Given"));
    assert!(page.has("create-criteria"));
}

#[test]
fn all_projects_asks_for_the_project_first() {
    let mut page = Page::scene("create-all-projects", true);
    page.typed("Title");
    assert!(page.under("create-problem").contains("Choose a project"));
    page.click("create-project");
    page.click("create-project-1");
    let place = page.rt.state.create.as_ref().unwrap().place.clone().unwrap();
    assert!(page.under("creating-as").contains(&place.account) && !place.account.is_empty());
    assert!(page.rt.state.project.is_none());
}

#[test]
fn add_task_takes_parent_sprint_and_area_from_the_story() {
    let mut page = Page::scene("sprint", true);
    let index = page.rt.state.board.rows.iter().map(|r| r.index).find(|&i| page.rt.state.items[i].kind != "Task").unwrap();
    page.rt.update(|s, tx| {
        s.select_item(index);
        s.focus_screen(tx);
    });
    page.settle();
    text(&mut page, "a");
    let state = &page.rt.state;
    let (story, form) = (&state.items[index], state.create.as_ref().unwrap());
    assert_eq!((form.kind, state.create_parent()), ("Task", Some(index)));
    assert_eq!((state.create_sprint(), state.create_area()), (story.iteration.clone(), story.area.clone()));
    assert!(state.is_me(&state.create_assignee()));
    page.typed("Unfinished");
    assert_eq!(page.rt.state.create.as_ref().unwrap().title.text, "Unfinished", "{CREATE_TITLE} has no focus");
    page.press(Key::Escape, Mods::default());
    page.press(Key::Escape, Mods::default());
    assert!(page.rt.state.create.is_none());
    page.click("add-task");
    assert_eq!(page.rt.state.create.as_ref().unwrap().title.text, "Unfinished");
}

#[test]
fn a_live_create_stops_at_the_review() {
    let mut page = Page::new(
        || {
            let mut app = App::empty(Mode::Live);
            app.receive(demo::snapshot());
            app.choose_project("north-demo/Orchard");
            app
        },
        true,
    );
    page.rt.update(|s, tx| s.start_new_item(tx));
    page.settle();
    page.typed("Add a button");
    page.rt.update(|s, _| s.create.as_mut().unwrap().description = TextEdit::new("Goal: test"));
    page.cmd(Key::Enter);
    assert!(page.disabled("create-confirm") && page.under("create-note").contains("sends nothing"));
    page.cmd(Key::Enter);
    assert!(page.rt.state.create.is_some());
}

#[test]
fn hours_and_dates_take_short_forms() {
    let mut page = Page::scene("work-selected", true);
    page.click("edit-remaining");
    page.cmd(Key::Command('a'));
    page.typed("1,5");
    page.click("edit-finish");
    page.cmd(Key::Command('a'));
    page.typed("+3");
    page.press(Key::Tab, Mods::default());
    let draft = page.rt.state.draft.as_ref().unwrap();
    assert_eq!((Hours::parse(&draft.remaining.text), draft.finish.text.as_str()), (Hours::new(1.5), "2026-12-28"));
    page.click("edit-start");
    page.cmd(Key::Command('a'));
    page.typed("soon");
    assert!(page.under("edit-start-problem").contains("Enter a date") && page.disabled("review-changes"));
}

#[test]
fn an_empty_remaining_takes_the_estimate_with_tab() {
    let mut page = Page::scene("work-selected", true);
    page.rt.update(|s, _| {
        let draft = s.draft.as_mut().unwrap();
        draft.remaining = TextEdit::new("");
        draft.estimate = TextEdit::new("8");
    });
    page.click("edit-remaining");
    page.press(Key::Tab, Mods::default());
    assert_eq!(page.rt.state.draft.as_ref().unwrap().remaining.text, "8");
}

#[test]
fn the_size_starts_at_100_percent_and_the_gear_changes_it() {
    assert_eq!(xtstack_ui::app::App::demo().scale(), 100);
    let mut page = support::Page::demo();
    page.click("settings-open");
    page.click("scale-125");
    page.rt.update(|s, _| assert_eq!(s.scale(), 125));
}

#[test]
fn a_review_from_home_has_no_home_button() {
    let mut page = support::Page::demo();
    page.rt.update(|s, tx| s.show(xtstack_ui::app::Screen::Home, tx));
    page.settle();
    page.press(rune::Key::Enter, rune::Mods::default());
    page.rt.update(|s, _| assert!(s.from_home && s.screen == xtstack_ui::app::Screen::PrReview));
    assert!(page.has("pr-title") && !page.has("back") && !page.has("palette-open"));
}
