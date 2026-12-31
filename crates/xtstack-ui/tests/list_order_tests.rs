mod support;

use rune::TextEdit;
use support::Page;
use xtstack_core::dates::millis;
use xtstack_core::home::home_view_model::Target;
use xtstack_ui::app::Row;

fn newest_first(times: &[i64]) -> bool {
    times.windows(2).all(|pair| pair[0] >= pair[1])
}

fn changed(item: &xtstack_core::model::WorkItem) -> i64 {
    millis(&item.changed).unwrap_or_default()
}

/// Rows are a parent/child tree (Sprint backlog, tree Query results): roots and each sibling
/// group must be newest-changed first while children stay under their parent.
fn assert_tree_newest_first(page: &Page, rows: &[Row], context: &str) {
    let state = &page.rt.state;
    let roots: Vec<usize> = rows.iter().filter(|r| r.depth == 0).map(|r| r.index).collect();
    let times: Vec<i64> = roots.iter().map(|&i| changed(&state.items[i])).collect();
    assert!(newest_first(&times), "{context}: roots are not newest-changed first: {times:?}");
    let mut at = 0;
    while at < rows.len() {
        if rows[at].depth != 0 {
            at += 1;
            continue;
        }
        let end = rows[at + 1..].iter().position(|r| r.depth == 0).map_or(rows.len(), |offset| at + 1 + offset);
        let children: Vec<usize> = rows[at + 1..end].iter().filter(|r| r.depth == 1).map(|r| r.index).collect();
        let times: Vec<i64> = children.iter().map(|&i| changed(&state.items[i])).collect();
        assert!(newest_first(&times), "{context}: children of row {} are not newest-changed first: {times:?}", rows[at].index);
        at = end;
    }
}

fn assert_pr_order(page: &Page, context: &str) {
    let state = &page.rt.state;
    let times: Vec<i64> = state.pr_visible.iter().map(|&i| millis(state.prs[i].last_updated()).unwrap_or_default()).collect();
    assert!(newest_first(&times), "{context}: PRs are not newest-updated first: {times:?}");
}

#[test]
fn inbox_orders_by_latest_update_in_every_tab_search_and_typed_ids() {
    for scene in ["inbox", "inbox-mine", "inbox-active", "inbox-completed"] {
        let page = Page::scene(scene, true);
        assert!(!page.rt.state.pr_visible.is_empty(), "{scene} has no rows");
        assert_pr_order(&page, scene);
    }

    // A PR whose updated date is made older must fall to the bottom, proving `updated` is the key
    // rather than creation order or the source array order.
    let mut page = Page::scene("inbox-active", true);
    let first = page.rt.state.pr_visible[0];
    page.rt.update(|s, _| {
        s.prs[first].updated = "2026-01-01T00:00:00Z".into();
        s.refilter_prs();
    });
    assert_pr_order(&page, "inbox-active after changing updated");
    assert_eq!(page.rt.state.pr_visible.last().copied(), Some(first), "the oldest-updated PR did not move to the end");

    // Free-text search keeps the same order.
    let mut page = Page::scene("inbox-active", true);
    page.rt.update(|s, _| {
        s.pr_search = TextEdit::new("demo");
        s.refilter_prs();
    });
    assert!(page.rt.state.pr_visible.len() > 1, "search should match several demo PRs");
    assert_pr_order(&page, "inbox search");

    // Two typed IDs arrive from oldest to newest: the newer-updated row must still come first.
    let mut page = Page::scene("inbox-active", true);
    let (older, newer) = {
        let state = &page.rt.state;
        let mut loaded = state.pr_visible.clone();
        loaded.sort_by_key(|&i| millis(state.prs[i].last_updated()).unwrap_or_default());
        (loaded[0], *loaded.last().unwrap())
    };
    let (older_id, newer_id) = (page.rt.state.prs[older].id, page.rt.state.prs[newer].id);
    page.rt.update(|s, _| {
        s.pr_search = TextEdit::new(format!("{older_id} {newer_id}"));
        s.refilter_prs();
    });
    let state = &page.rt.state;
    assert!(state.pr_visible.contains(&older) && state.pr_visible.contains(&newer), "typed IDs did not match both loaded PRs");
    assert_eq!(state.pr_visible.first().copied(), Some(newer), "typed IDs kept their input order instead of newest-updated first");
    assert_pr_order(&page, "typed IDs");
}

#[test]
fn work_list_defaults_to_latest_changed_first() {
    let mut page = Page::scene("work", true);
    assert!(!page.rt.state.visible.is_empty());
    let times: Vec<i64> = page.rt.state.visible.iter().map(|&i| changed(&page.rt.state.items[i])).collect();
    assert!(newest_first(&times), "Work is not newest-changed first: {times:?}");

    let first = page.rt.state.visible[0];
    page.rt.update(|s, _| {
        s.items[first].changed = "2026-01-01T00:00:00Z".into();
        s.refilter();
    });
    let state = &page.rt.state;
    let times: Vec<i64> = state.visible.iter().map(|&i| changed(&state.items[i])).collect();
    assert!(newest_first(&times), "Work lost its newest-changed order: {times:?}");
    assert_eq!(state.visible.last().copied(), Some(first), "the oldest-changed item did not move to the end");
}

#[test]
fn sprint_backlog_and_taskboard_order_by_latest_change() {
    let mut page = Page::scene("sprint", true);
    page.rt.update(|s, _| {
        for (i, item) in s.items.iter_mut().enumerate() {
            item.changed = if i % 2 == 0 { "2026-12-26T12:00:00Z" } else { "2026-12-20T12:00:00Z" }.into();
        }
        // Rebuild the board with the new timestamps (toggle the missing filter out and back).
        s.toggle_board_missing();
        s.toggle_board_missing();
    });
    page.settle();
    let state = &page.rt.state;
    assert!(!state.board.rows.is_empty());
    assert_tree_newest_first(&page, &state.board.rows, "sprint backlog");

    let mut lanes_with_cards = 0;
    for lane in state.board_lanes() {
        let cards = state.column_cards(&lane);
        if cards.is_empty() {
            continue;
        }
        lanes_with_cards += 1;
        let times: Vec<i64> = cards.iter().map(|&i| changed(&state.items[i])).collect();
        assert!(newest_first(&times), "taskboard lane {lane} is not newest-changed first: {times:?}");
    }
    assert!(lanes_with_cards > 0, "the taskboard has no cards");

    // The most recently changed card in a lane must sit at the top of that lane.
    let lane = page
        .rt
        .state
        .board_lanes()
        .into_iter()
        .find(|lane| page.rt.state.column_cards(lane).len() > 1)
        .expect("no taskboard lane has more than one card");
    let target = page.rt.state.column_cards(&lane)[1];
    page.rt.update(|s, _| {
        s.items[target].changed = "2026-12-30T12:00:00Z".into();
        s.toggle_board_missing();
        s.toggle_board_missing();
    });
    page.settle();
    assert_eq!(page.rt.state.column_cards(&lane).first().copied(), Some(target), "the newest-changed card is not first in lane {lane}");
    assert_tree_newest_first(&page, &page.rt.state.board.rows, "sprint backlog after moving one card");
}

#[test]
fn query_results_default_to_latest_changed_first() {
    let mut page = Page::scene("query-results", true);
    assert!(!page.rt.state.queries.rows.is_empty());
    let key = page.rt.state.item_key(page.rt.state.queries.rows[0].index);
    page.rt.update(|s, _| {
        for (i, item) in s.items.iter_mut().enumerate() {
            item.changed = if i % 2 == 0 { "2026-12-26T12:00:00Z" } else { "2026-12-20T12:00:00Z" }.into();
        }
        // toggle_result rebuilds the result table without choosing an explicit column sort,
        // so this exercises the default order.
        s.toggle_result(&key, true);
    });
    page.settle();
    let rows = &page.rt.state.queries.rows;
    assert!(!rows.is_empty());
    assert_tree_newest_first(&page, rows, "query results");
}

#[test]
fn home_groups_and_waiting_sort_by_latest_update_newest_first() {
    let page = Page::scene("home", true);
    let state = &page.rt.state;
    let mut groups = 0;
    for group in &state.dash.view.groups {
        groups += 1;
        let times: Vec<i64> = group.rows.iter().map(|row| millis(row.updated.as_deref().unwrap_or_default()).unwrap_or_default()).collect();
        assert!(newest_first(&times), "Home group {:?} is not newest-updated first: {times:?}", group.kind);
        assert!(
            group.rows.iter().all(|row| row.updated.as_deref().is_some_and(|when| !when.is_empty())),
            "Home group {:?} has a row without an updated timestamp",
            group.kind
        );
    }
    assert!(groups >= 3, "Home should have several populated groups in the demo");

    let waiting: Vec<i64> = state
        .dash
        .view
        .waiting
        .iter()
        .map(|key| {
            state
                .prs
                .iter()
                .find(|pr| pr.org == key.place.org && pr.id == key.id && pr.repo == key.repo)
                .and_then(|pr| millis(pr.last_updated()))
                .unwrap_or_default()
        })
        .collect();
    assert!(newest_first(&waiting), "Waiting for others is not newest-updated first: {waiting:?}");

    // All Home PR rows carry the PR's own latest update, and all work-item rows the item's changed date.
    for group in &state.dash.view.groups {
        for row in &group.rows {
            match &row.target {
                Target::Pr(key) => {
                    let pr = state
                        .prs
                        .iter()
                        .find(|pr| pr.org == key.place.org && pr.id == key.id && pr.repo == key.repo)
                        .expect("Home PR row has no loaded PR");
                    assert_eq!(row.updated.as_deref(), Some(pr.last_updated()), "Home PR row does not use the PR's latest update");
                }
                Target::Item(item) => {
                    assert!(row.updated.as_deref().is_some_and(|when| !when.is_empty()), "Home item row {} has no changed date", item.id);
                }
            }
        }
    }
}
