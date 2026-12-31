mod support;

use std::collections::BTreeSet;

use rune::{Key, Mods};
use support::Page;
use xtstack_ui::app::{Facet, Tab};

fn choose(page: &mut Page, label: &str) {
    let option = page
        .all()
        .into_iter()
        .find(|e| e.role == "option" && e.label.as_deref() == Some(label) && !e.disabled)
        .unwrap_or_else(|| panic!("option {label:?} is not showing"));
    page.click(&option.key.expect("option has no key"));
}

fn active_rows(page: &Page) -> BTreeSet<(u32, String)> {
    page.rt
        .state
        .pr_visible
        .iter()
        .map(|&i| {
            let pr = &page.rt.state.prs[i];
            (pr.id, pr.repo.clone())
        })
        .collect()
}

#[test]
fn pr_filters_select_several_repositories_creators_and_contributors() {
    let mut page = Page::scene("inbox-active", true);
    let total = page.rt.state.pr_visible.len();

    // Two repositories at once.
    page.click("pr-repo");
    page.typed("demo");
    choose(&mut page, "web-demo");
    assert_eq!(page.rt.state.pr_repos.len(), 1);
    assert!(page.rt.state.pr_repo_pick.is_open(), "choosing one repository must keep the picker open for more");
    choose(&mut page, "api-demo");
    assert_eq!(page.rt.state.pr_repos, BTreeSet::from(["web-demo".into(), "api-demo".into()]));
    assert!(page.rt.state.pr_repo_pick.is_open());
    assert!(!page.rt.state.pr_visible.is_empty());
    assert!(page.rt.state.pr_visible.iter().all(|&i| matches!(page.rt.state.prs[i].repo.as_str(), "web-demo" | "api-demo")));
    assert!(page.rt.state.pr_visible.iter().any(|&i| page.rt.state.prs[i].repo == "web-demo"));
    assert!(page.rt.state.pr_visible.iter().any(|&i| page.rt.state.prs[i].repo == "api-demo"));
    assert!(page.under("pr-filters").contains("2 repositories"), "{}", page.under("pr-filters"));
    assert_eq!(page.get("pr-repo").unwrap().label.as_deref(), Some("Filter by repository: 2 repositories"));
    page.press(Key::Escape, Mods::default());
    assert!(!page.rt.state.pr_repo_pick.is_open());
    page.click("pr-clear-filters");
    assert!(page.rt.state.pr_repos.is_empty());
    assert_eq!(page.rt.state.pr_visible.len(), total);

    // Two creators at once.
    page.click("pr-creator");
    page.typed("Sam");
    choose(&mut page, "Sam Sample");
    assert!(page.rt.state.pr_creators.contains("Sam Sample"));
    assert!(page.rt.state.pr_creator_pick.is_open());
    page.press(Key::Escape, Mods::default());
    page.click("pr-creator");
    page.typed("Kim");
    choose(&mut page, "Kim Example");
    assert_eq!(page.rt.state.pr_creators, BTreeSet::from(["Sam Sample".into(), "Kim Example".into()]));
    assert!(page.rt.state.pr_visible.iter().all(|&i| matches!(page.rt.state.prs[i].author.as_str(), "Sam Sample" | "Kim Example")));
    assert!(page.rt.state.pr_visible.iter().any(|&i| page.rt.state.prs[i].author == "Sam Sample"));
    assert!(page.rt.state.pr_visible.iter().any(|&i| page.rt.state.prs[i].author == "Kim Example"));
    assert!(page.under("pr-filters").contains("2 creators"), "{}", page.under("pr-filters"));
    page.press(Key::Escape, Mods::default());
    page.click("pr-clear-filters");

    // Two main contributors at once (OR inside contributor).
    page.click("pr-contributor");
    page.typed("Kim");
    choose(&mut page, "Kim Example");
    assert!(page.rt.state.pr_contributors.contains("Kim Example"));
    assert!(page.rt.state.pr_contributor_pick.is_open());
    page.press(Key::Escape, Mods::default());
    page.click("pr-contributor");
    page.typed("Robin");
    choose(&mut page, "Robin Demo");
    assert_eq!(page.rt.state.pr_contributors, BTreeSet::from(["Kim Example".into(), "Robin Demo".into()]));
    assert!(
        page.rt.state.pr_visible.iter().all(|&i| matches!(page.rt.state.prs[i].main_contributor.as_str(), "Kim Example" | "Robin Demo"))
    );
    assert!(page.rt.state.pr_visible.iter().any(|&i| page.rt.state.prs[i].main_contributor == "Kim Example"));
    assert!(page.rt.state.pr_visible.iter().any(|&i| page.rt.state.prs[i].main_contributor == "Robin Demo"));
    assert!(page.under("pr-filters").contains("2 contributors"), "{}", page.under("pr-filters"));
    page.press(Key::Escape, Mods::default());
    page.click("pr-clear-filters");

    // AND across filter kinds: two repositories AND one creator.
    let state = &page.rt.state;
    let creators = state.pr_creator_choices();
    let chosen = creators
        .iter()
        .find(|creator| {
            let rows: Vec<_> = state.prs.iter().filter(|pr| pr.repo == "web-demo" || pr.repo == "api-demo").collect();
            rows.iter().any(|pr| pr.repo == "web-demo" && pr.author == **creator)
                && rows.iter().any(|pr| pr.repo == "api-demo" && pr.author == **creator)
        })
        .or_else(|| {
            creators
                .iter()
                .find(|creator| state.prs.iter().any(|pr| (pr.repo == "web-demo" || pr.repo == "api-demo") && pr.author == **creator))
        })
        .cloned()
        .expect("demo needs a creator in the selected repositories");
    page.rt.update(|s, _| {
        s.toggle_pr_repo("web-demo");
        s.toggle_pr_repo("api-demo");
        s.toggle_pr_creator(&chosen);
    });
    page.settle();
    let expected: BTreeSet<(u32, String)> = page
        .rt
        .state
        .prs
        .iter()
        .filter(|pr| {
            pr.status == xtstack_core::model::PrStatus::Active
                && matches!(pr.repo.as_str(), "web-demo" | "api-demo")
                && pr.author == chosen
                && page.rt.state.in_tab(pr, Tab::Active)
        })
        .map(|pr| (pr.id, pr.repo.clone()))
        .collect();
    assert!(!expected.is_empty());
    assert_eq!(active_rows(&page), expected, "filters of different kinds must combine with AND");
    assert!(page.rt.state.pr_visible.iter().all(|&i| {
        let pr = &page.rt.state.prs[i];
        matches!(pr.repo.as_str(), "web-demo" | "api-demo") && pr.author == chosen
    }));
    page.click("pr-clear-filters");
    assert!(page.rt.state.pr_repos.is_empty() && page.rt.state.pr_creators.is_empty() && page.rt.state.pr_contributors.is_empty());
    assert_eq!(page.rt.state.pr_visible.len(), total);
}

#[test]
fn work_filter_facets_select_several_options_at_once() {
    let mut page = Page::scene("work", true);
    let state = &page.rt.state;
    let mut counts = std::collections::BTreeMap::new();
    for &index in &state.visible {
        *counts.entry(state.items[index].state.clone()).or_insert(0usize) += 1;
    }
    let choices = state.choices(Facet::State);
    let picked: Vec<(usize, String)> = choices
        .iter()
        .enumerate()
        .filter(|(_, state)| counts.get(*state).copied().unwrap_or(0) > 0)
        .take(2)
        .map(|(index, state)| (index, state.clone()))
        .collect();
    assert_eq!(picked.len(), 2, "demo needs two populated states: {counts:?}");
    let (first, second) = (picked[0].1.clone(), picked[1].1.clone());

    page.click("task-filter");
    page.click("filter-state");
    page.click(&format!("choice{}", picked[0].0));
    assert!(page.rt.state.open_menu.as_deref() == Some("filter-state"), "multi-select facet should stay open");
    page.click(&format!("choice{}", picked[1].0));
    page.press(Key::Escape, Mods::default());
    let state = &page.rt.state;
    assert_eq!(state.filters.get(&Facet::State), Some(&BTreeSet::from([first.clone(), second.clone()])));
    let shown: BTreeSet<String> = state.visible.iter().map(|&i| state.items[i].state.clone()).collect();
    assert_eq!(shown, BTreeSet::from([first, second]), "OR inside the state facet");
    assert!(!state.visible.is_empty());
    page.click("clear-filters");
    assert!(page.rt.state.filters.is_empty());
}

#[test]
fn sprint_status_filter_selects_several_columns_at_once() {
    let mut page = Page::scene("sprint-taskboard", true);
    let columns = page.rt.state.board_columns();
    assert!(columns.len() >= 2, "demo needs at least two board states");
    let chosen = vec![columns[0].clone(), columns[1].clone()];
    page.click("sprint-status");
    page.click("status-0");
    assert_eq!(page.rt.state.board_lanes(), vec![columns[0].clone()]);
    page.click("status-1");
    assert_eq!(page.rt.state.board.states, BTreeSet::from([columns[0].clone(), columns[1].clone()]));
    assert_eq!(page.rt.state.board_lanes(), chosen, "selecting two statuses keeps both lanes");
    assert!(page.rt.state.open_menu.as_deref() == Some("sprint-status"), "multi-select status menu should stay open");
    page.press(Key::Escape, Mods::default());
    page.click("sprint-status");
    page.click("status-all");
    assert!(page.rt.state.board.states.is_empty());
    assert_eq!(page.rt.state.board_lanes(), columns);
}
