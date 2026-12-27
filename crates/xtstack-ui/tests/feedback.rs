mod support;

use rune::{Key, TextEdit};
use support::Page;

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
        s.work_filter.assignee = TextEdit::new("Huy Ly");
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
        s.work_filter.assignee = TextEdit::new("");
        s.work_filter.tag = TextEdit::new("sxp-int-graph-v2");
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
    assert_eq!(page.rt.state.work_filter.assignee.text, "Alex Demo");
    assert!(page.rt.state.work_filter.active.as_deref().is_some_and(|a| a.contains("Alex Demo")));
}
