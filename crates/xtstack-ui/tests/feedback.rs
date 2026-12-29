mod support;

use rune::{Key, Mods};
use support::Page;

fn click_option(page: &mut Page, name: &str) {
    let option = page
        .all()
        .into_iter()
        .find(|e| e.role == "option" && e.label.as_deref() == Some(name) && !e.disabled)
        .unwrap_or_else(|| panic!("no option {name:?}"));
    let key = option.key.expect("option has no key");
    page.click(&key);
}

#[test]
fn new_item_buttons_and_shortcut_are_gone_everywhere() {
    for scene in ["home", "work", "work-selected", "sprint", "sprint-taskboard", "query", "inbox", "review", "item", "accounts"] {
        let page = Page::scene(scene, true);
        assert!(!page.has("new-item"), "{scene} still has the New item button");
        assert!(!page.says("New item"), "{scene} still shows New item text");
    }
    let mut page = Page::scene("work", true);
    page.cmd(Key::Text("n".into()));
    assert!(page.rt.state.create.is_none(), "Cmd+N still opens New item");
    page.cmd(Key::Command('k'));
    assert!(!page.under("palette-dialog").contains("New item"));
}

#[test]
fn work_filter_finds_tasks_by_assignee_and_tag() {
    let mut page = Page::demo();
    page.rt.update(|s, _| {
        s.items[0].assigned_to = "Huy Ly".into();
        s.items[0].tags = "sxp-int-graph-v2".into();
        s.items[0].title = "Graph v2 | Notices".into();
        s.open_work_filter();
        s.work_filter.assignees = vec!["Huy Ly".into()];
    });
    page.settle();
    assert!(page.has("filter-panel") && page.has("task-assignee") && page.has("task-tag") && page.has("filter-state"));
    page.click("task-filter-apply");
    assert!(page.rt.state.work_filter.keys.as_ref().is_some_and(|k| k.len() == 1));
    assert_eq!(page.rt.state.visible.len(), 1);
    assert_eq!(page.rt.state.items[page.rt.state.visible[0]].assigned_to, "Huy Ly");
    assert!(page.under("task-filter-summary").contains("Assigned to Huy Ly"));
    assert!(page.under("work-list").contains("Graph v2 | Notices"));
    assert!(page.overflows().is_empty(), "{:?}", page.overflows());

    page.click("clear-filters");
    assert!(page.rt.state.work_filter.keys.is_none() && page.rt.state.work_filter.active.is_none());
    assert!(page.rt.state.visible.len() > 1);

    page.rt.update(|s, _| {
        s.open_work_filter();
        s.work_filter.assignees.clear();
        s.work_filter.tags = vec!["sxp-int-graph-v2".into()];
    });
    page.settle();
    page.click("task-filter-apply");
    assert_eq!(page.rt.state.visible.len(), 1);
    assert_eq!(page.rt.state.items[page.rt.state.visible[0]].tags, "sxp-int-graph-v2");
    assert!(page.under("task-filter-summary").contains("Tags sxp-int-graph-v2"));
}

#[test]
fn sprint_is_always_everyone_and_filters_status_columns() {
    let mut page = Page::scene("sprint-taskboard", true);
    assert!(!page.has("sprint-people") && !page.has("people-mine") && !page.has("people-everyone"));
    let state = &page.rt.state;
    assert!(state.board.everyone, "the sprint is not everyone");
    let lanes = state.board_lanes();
    let all = state.board_columns();
    assert_eq!(lanes, all);
    assert!(lanes.iter().all(|s| !state.column_cards(s).is_empty()), "{lanes:?}");
    let shown_lanes: Vec<_> = page.all().into_iter().filter_map(|e| e.key).filter_map(|k| k.strip_prefix("lane-").map(str::to_owned)).collect();
    assert_eq!(shown_lanes.len(), lanes.len());

    let chosen = lanes[0].clone();
    let idx = all.iter().position(|s| s == &chosen).unwrap();
    page.click("sprint-status");
    page.click(&format!("status-{idx}"));
    assert_eq!(page.rt.state.board_lanes(), vec![chosen.clone()]);
    let shown_lanes: Vec<_> = page.all().into_iter().filter_map(|e| e.key).filter_map(|k| k.strip_prefix("lane-").map(str::to_owned)).collect();
    assert_eq!(shown_lanes, vec![chosen]);
    page.click("status-all");
    assert!(page.rt.state.board.states.is_empty());
}


#[test]
fn work_list_shows_who_each_item_is_assigned_to() {
    let page = Page::scene("work", true);
    assert!(page.get("assignee").is_some(), "no ASSIGNEE column");
    assert!(page.under("work-list").contains("Sam Sample") && page.under("work-list").contains("Robin Demo"));
}

#[test]
fn assigned_to_is_a_search_people_dropdown_without_the_missing_plan_button() {
    let mut page = Page::demo();
    page.click("task-filter");
    assert!(page.has("task-assignee") && !page.has("filter-missing") && !page.says("Missing plan"));
}


#[test]
fn assigned_to_searches_people_as_you_type() {
    let mut page = Page::demo();
    page.click("task-filter");
    page.click("task-assignee");
    let focused = page.focused().expect("people search field is not focused");
    assert!(focused.role == "combobox" && focused.label.as_deref() == Some("Search people"), "{focused:?}");
    page.typed("Al");
    let option = page
        .all()
        .into_iter()
        .find(|e| e.role == "option" && e.label.as_deref() == Some("Alex Demo") && !e.disabled)
        .expect("typing did not show the matching person");
    let key = option.key.expect("matching option has no key");
    page.click(&key);
    assert_eq!(page.rt.state.work_filter.assignees, vec!["Alex Demo".to_owned()]);
    assert!(page.rt.state.work_filter.assignee_pick.is_open(), "choosing a person closed the multi-select picker");
    assert!(page.rt.state.work_filter.active.is_none(), "choosing a person applied before Apply");
    assert!(page.under("task-assignee").contains("Assigned to: Alex Demo"), "{}", page.under("task-assignee"));
    page.click("task-filter-apply");
    assert!(page.rt.state.work_filter.active.as_deref().is_some_and(|a| a.contains("Alex Demo")));
}

#[test]
fn work_filter_selects_two_people_and_two_tags_at_once() {
    let mut page = Page::demo();
    page.rt.update(|s, _| {
        s.items[0].assigned_to = "Alex Demo".into();
        s.items[0].tags = "alpha-tag".into();
        s.items[0].title = "Multi filter Alpha".into();
        s.items[1].assigned_to = "Robin Demo".into();
        s.items[1].tags = "beta-tag".into();
        s.items[1].title = "Multi filter Beta".into();
        s.open_work_filter();
    });
    page.settle();

    page.click("task-assignee");
    page.typed("Alex");
    click_option(&mut page, "Alex Demo");
    assert_eq!(page.rt.state.work_filter.assignees, vec!["Alex Demo".to_owned()]);
    assert!(page.rt.state.work_filter.assignee_pick.is_open());
    for _ in 0..4 {
        page.press(Key::Backspace, Mods::default());
    }
    page.typed("Robin");
    click_option(&mut page, "Robin Demo");
    assert_eq!(page.rt.state.work_filter.assignees, vec!["Alex Demo".to_owned(), "Robin Demo".to_owned()]);
    assert!(page.rt.state.work_filter.assignee_pick.is_open());
    assert!(page.under("task-assignee").contains("Assigned to: 2"), "{}", page.under("task-assignee"));
    page.press(Key::Escape, Mods::default());
    assert!(!page.rt.state.work_filter.assignee_pick.is_open());
    assert!(page.rt.state.work_filter.open, "Escape closed the filter panel instead of the people picker");

    page.click("task-tag");
    page.typed("alpha");
    click_option(&mut page, "alpha-tag");
    assert_eq!(page.rt.state.work_filter.tags, vec!["alpha-tag".to_owned()]);
    assert!(page.rt.state.work_filter.tag_pick.is_open());
    for _ in 0..5 {
        page.press(Key::Backspace, Mods::default());
    }
    page.typed("beta");
    click_option(&mut page, "beta-tag");
    assert_eq!(page.rt.state.work_filter.tags, vec!["alpha-tag".to_owned(), "beta-tag".to_owned()]);
    assert!(page.rt.state.work_filter.tag_pick.is_open());
    assert!(page.under("task-tag").contains("Tags: 2"), "{}", page.under("task-tag"));

    // Apply works in one click while the tag picker is still open.
    page.click("task-filter-apply");
    let state = &page.rt.state;
    assert!(!state.work_filter.running);
    let visible: Vec<&str> = state.visible.iter().map(|&i| state.items[i].title.as_str()).collect();
    assert!(visible.contains(&"Multi filter Alpha") && visible.contains(&"Multi filter Beta"), "{visible:?}");
    assert!(
        state.visible.iter().all(|&i| {
            let item = &state.items[i];
            matches!(item.assigned_to.as_str(), "Alex Demo" | "Robin Demo") && (item.tags.contains("alpha-tag") || item.tags.contains("beta-tag"))
        }),
        "an item outside both OR groups survived"
    );
    let summary = page.under("task-filter-summary");
    assert!(summary.contains("Assigned to Alex Demo, Robin Demo"), "{summary}");
    assert!(summary.contains("Tags alpha-tag, beta-tag"), "{summary}");

    page.click("clear-filters");
    assert!(page.rt.state.work_filter.assignees.is_empty() && page.rt.state.work_filter.tags.is_empty());
    assert!(page.rt.state.work_filter.active.is_none());
}

#[test]
fn work_filter_multi_select_toggles_options_and_clear_all_resets() {
    let mut page = Page::demo();
    page.click("task-filter");
    page.click("task-assignee");
    click_option(&mut page, "Alex Demo");
    assert_eq!(page.rt.state.work_filter.assignees, vec!["Alex Demo".to_owned()]);
    click_option(&mut page, "Alex Demo");
    assert!(page.rt.state.work_filter.assignees.is_empty(), "clicking a selected person did not deselect them");
    assert!(page.rt.state.work_filter.assignee_pick.is_open());
    click_option(&mut page, "Alex Demo");
    click_option(&mut page, "Robin Demo");
    assert_eq!(page.rt.state.work_filter.assignees.len(), 2);
    assert!(page.under("task-assignee").contains("Assigned to: 2"));
    page.press(Key::Escape, Mods::default());

    page.click("task-tag");
    click_option(&mut page, "BE");
    click_option(&mut page, "BE");
    assert!(page.rt.state.work_filter.tags.is_empty(), "clicking a selected tag did not deselect it");
    assert!(page.rt.state.work_filter.tag_pick.is_open());
    click_option(&mut page, "BE");
    click_option(&mut page, "FE");
    assert_eq!(page.rt.state.work_filter.tags, vec!["BE".to_owned(), "FE".to_owned()]);
    assert!(page.under("task-tag").contains("Tags: 2"));
    page.press(Key::Escape, Mods::default());
    assert!(!page.rt.state.work_filter.tag_pick.is_open());
    assert!(page.rt.state.work_filter.open, "Escape closed the filter panel instead of the tag picker");

    page.click("task-tag");
    page.click("filter-clear");
    assert!(page.rt.state.work_filter.assignees.is_empty());
    assert!(page.rt.state.work_filter.tags.is_empty());
    assert!(!page.rt.state.work_filter.assignee_pick.is_open() && !page.rt.state.work_filter.tag_pick.is_open());
    assert!(page.under("task-assignee").contains("Assigned to") && !page.under("task-assignee").contains("Assigned to:"));
    assert!(page.under("task-tag").contains("Tags") && !page.under("task-tag").contains("Tags:"));
}
