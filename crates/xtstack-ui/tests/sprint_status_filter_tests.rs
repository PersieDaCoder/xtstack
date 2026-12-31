mod support;

use support::Page;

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
    let shown_lanes: Vec<_> =
        page.all().into_iter().filter_map(|e| e.key).filter_map(|k| k.strip_prefix("lane-").map(str::to_owned)).collect();
    assert_eq!(shown_lanes.len(), lanes.len());

    let chosen = lanes[0].clone();
    let idx = all.iter().position(|s| s == &chosen).unwrap();
    page.click("sprint-status");
    page.click(&format!("status-{idx}"));
    assert_eq!(page.rt.state.board_lanes(), vec![chosen.clone()]);
    let shown_lanes: Vec<_> =
        page.all().into_iter().filter_map(|e| e.key).filter_map(|k| k.strip_prefix("lane-").map(str::to_owned)).collect();
    assert_eq!(shown_lanes, vec![chosen]);
    page.click("status-all");
    assert!(page.rt.state.board.states.is_empty());
}

#[test]
fn taskboard_status_filter_persists_across_views_and_sprints() {
    let mut page = Page::scene("sprint-taskboard", true);
    let all = page.rt.state.board_columns();
    let chosen = all[0].clone();
    let idx = all.iter().position(|s| *s == chosen).unwrap();
    page.click("sprint-status");
    page.click(&format!("status-{idx}"));
    assert_eq!(page.rt.state.board_lanes(), vec![chosen.clone()]);

    page.click("view-backlog");
    page.click("view-taskboard");
    assert_eq!(page.rt.state.board_lanes(), vec![chosen.clone()]);

    let before = page.rt.state.board.current().cloned().expect("no sprint");
    let current = page.rt.state.board.sprint.unwrap();
    let next = if current + 1 < page.rt.state.board.plan.sprints.len() { current + 1 } else { current.saturating_sub(1) };
    page.rt.update(|s, _| s.step_sprint(next > current));
    page.settle();
    assert_ne!(page.rt.state.board.current(), Some(&before));
    assert_eq!(page.rt.state.board_lanes(), vec![chosen.clone()]);

    page.click("sprint-status");
    page.click("status-all");
    assert!(page.rt.state.board.states.is_empty());
    assert_eq!(page.rt.state.board_lanes(), page.rt.state.board_columns());
}

#[test]
fn sprint_error_hides_stale_totals_and_controls() {
    let page = Page::scene("sprint-error", true);
    assert!(page.has("sprint-error") && page.has("sprint-retry"));
    for key in
        ["sprint-totals", "sprint-head", "sprint-count", "sprint-hours", "sprint-missing", "sprint-picker", "sprint-status", "sprint-view"]
    {
        assert!(!page.has(key), "sprint error still shows {key}");
    }
    let all = page.all().into_iter().filter_map(|e| e.text).collect::<Vec<_>>().join("\n");
    assert!(!all.contains("h remaining") && !all.contains("with a missing plan") && !all.contains(" work days left"), "{all}");
}
