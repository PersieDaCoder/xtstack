mod support;

use rune::{Key, Mods, TextEdit};
use support::Page;
use xtstack_ui::app::Tab;

#[test]
fn pull_request_list_is_ado_like_and_has_no_abandoned_tab() {
    let mut page = Page::scene("inbox", true);
    assert!(page.has("inbox-head") && page.under("inbox-head").contains("Pull requests"));
    assert!(page.has("inbox-tabs"));
    assert!(!page.has("pr-group") && !page.says("Created by me"), "the tab already groups the list; the duplicate group row must be gone");
    assert!(!page.has("new-pull") && !page.has("open-review"), "the PR list header has no text action buttons");
    for name in ["Mine", "Active", "Completed"] {
        assert!(page.says(name), "missing tab {name}");
    }
    let tabs = page.under("inbox-tabs");
    assert!(!tabs.contains("To review") && !tabs.contains("Follow-up"), "{tabs}");
    assert!(!page.says("Abandoned"), "the Abandoned tab must stay out of the pull request screen");
    for key in ["tab-mine", "tab-active", "tab-completed"] {
        let tab = page.get(key).unwrap_or_else(|| panic!("missing {key}"));
        assert_eq!(tab.role, "tab");
    }
    page.click("tab-active");
    assert!(page.rt.state.pr_visible.iter().all(|&i| page.rt.state.prs[i].status == xtstack_core::model::PrStatus::Active));
    page.click("tab-completed");
    assert!(!page.rt.state.pr_visible.is_empty());
    assert!(page.rt.state.pr_visible.iter().all(|&i| page.rt.state.prs[i].status == xtstack_core::model::PrStatus::Completed));
    page.click("tab-mine");
    assert!(page.rt.state.pr_visible.iter().all(|&i| page.rt.state.holds_mine(&page.rt.state.prs[i])));
    for name in ["ID", "Title", "Repository", "Author", "Status", "Threads", "Updated"] {
        assert!(
            page.all().iter().any(|e| e.role == "columnheader" && e.label.iter().chain(&e.text).any(|t| t.eq_ignore_ascii_case(name))),
            "no column header {name}"
        );
    }

    let state = &page.rt.state;
    let index = state.pr_visible[0];
    let pr = &state.prs[index];
    let key = state.pr_key(index);
    let row = page.get(&key).unwrap_or_else(|| panic!("no row {key}"));
    assert!(row.rect[3] >= xtstack_ui::theme::ROW_H, "the row is not comfortable to click: {:?}", row.rect);
    let text = page.under(&key);
    assert!(text.contains(&pr.title) && text.contains(&pr.author) && text.contains(&pr.repo), "{text}");
}

#[test]
fn pull_requests_can_be_filtered_by_repository_and_creator() {
    let mut page = Page::scene("inbox", true);
    page.click("tab-active");
    let repos = page.rt.state.pr_repo_choices();
    assert!(repos.len() >= 2, "demo needs several repositories: {repos:?}");
    let repo = repos[0].clone();
    page.click("pr-repo");
    let focused = page.focused().expect("repository search field is not focused");
    assert!(focused.role == "combobox" && focused.label.as_deref() == Some("Search repositories"), "{focused:?}");
    let stub = repo.split('-').next().unwrap_or(&repo);
    page.typed(stub);
    let option = page
        .all()
        .into_iter()
        .find(|e| e.role == "option" && e.label.as_deref() == Some(repo.as_str()) && !e.disabled)
        .unwrap_or_else(|| panic!("typing {stub:?} did not show repository {repo:?}"));
    let key = option.key.expect("matching repository has no key");
    page.click(&key);
    assert!(page.rt.state.pr_repos.contains(repo.as_str()));
    assert!(page.rt.state.pr_repo_pick.is_open(), "multi-select should stay open for another repository");
    page.press(Key::Escape, Mods::default());
    assert!(!page.rt.state.pr_repo_pick.is_open());
    assert!(!page.rt.state.pr_visible.is_empty());
    assert!(page.rt.state.pr_visible.iter().all(|&i| page.rt.state.prs[i].repo == repo));
    assert!(page.under("pr-filters").contains(&repo));

    let creator = page
        .rt
        .state
        .prs
        .iter()
        .find(|pr| pr.repo == repo && page.rt.state.in_tab(pr, Tab::Active))
        .map(|pr| pr.author.clone())
        .expect("no pull request in the chosen repository");
    page.click("pr-creator");
    let focused = page.focused().expect("creator search field is not focused");
    assert!(focused.role == "combobox" && focused.label.as_deref() == Some("Search creators"), "{focused:?}");
    let stub = creator.split_whitespace().next().unwrap_or(&creator);
    page.typed(stub);
    let option = page
        .all()
        .into_iter()
        .find(|e| e.role == "option" && e.label.as_deref() == Some(creator.as_str()) && !e.disabled)
        .unwrap_or_else(|| panic!("typing {stub:?} did not show creator {creator:?}"));
    let key = option.key.expect("matching creator has no key");
    page.click(&key);
    assert!(page.rt.state.pr_creators.contains(creator.as_str()));
    assert!(page.rt.state.pr_creator_pick.is_open(), "multi-select should stay open for another creator");
    page.press(Key::Escape, Mods::default());
    assert!(!page.rt.state.pr_visible.is_empty());
    assert!(page.rt.state.pr_visible.iter().all(|&i| {
        let pr = &page.rt.state.prs[i];
        pr.repo == repo && pr.author == creator
    }));
    assert!(page.under("pr-filters").contains(&repo) && page.under("pr-filters").contains(&creator));

    page.rt.update(|s, _| {
        s.pr_search = TextEdit::new("zzzz-no-such-pull-request");
        s.refilter_prs();
    });
    page.settle();
    assert!(page.says("No pull requests match"));
    assert!(page.rt.state.pr_visible.is_empty());
    let clear = page.get("pr-clear-filters").expect("filters should stay clearable");
    assert_eq!(clear.role, "button");
    assert_eq!(clear.label.as_deref(), Some("Clear filters"));
    assert_eq!(page.under("pr-clear-filters").trim(), "", "Clear filters should be an icon, not a text button");
    page.click("pr-clear-filters");
    assert!(page.rt.state.pr_repos.is_empty() && page.rt.state.pr_creators.is_empty() && !page.rt.state.pr_filtered());
    assert!(!page.has("pr-clear-filters"));
}

#[test]
fn pull_requests_are_sorted_by_latest_update_and_show_last_updated() {
    let mut page = Page::scene("inbox-active", true);
    let state = &page.rt.state;
    let updated: Vec<i64> = state.pr_visible.iter().map(|&i| xtstack_core::dates::millis(state.prs[i].last_updated()).unwrap()).collect();
    assert!(updated.windows(2).all(|pair| pair[0] >= pair[1]), "PRs are not newest-updated first: {updated:?}");
    let at = state
        .pr_visible
        .iter()
        .copied()
        .find(|&i| state.prs[i].required || state.prs[i].conflicts)
        .expect("no demo pull request with a flag");
    let key = state.pr_key(at);
    let row = page.under(&key);
    for tag in ["Required", "New push", "CHECKS QUEUED"] {
        assert!(!row.contains(tag), "status tag {tag:?} is still on the row: {row}");
    }
    assert!(!row.lines().any(|line| line.ends_with(" d")), "the age is still shown: {row}");

    page.rt.update(|s, _| {
        s.prs[at].created = "2026-12-01T09:00:00Z".into();
        s.prs[at].updated = "2026-12-24T09:00:00Z".into();
        s.refilter_prs();
    });
    page.settle();
    let row_text = page.under(&key);
    assert!(row_text.contains("Yesterday"), "{row_text}");
    assert!(!row_text.contains("24 d"), "{row_text}");
}

#[test]
fn pull_request_rows_distinguish_unresolved_from_resolved_comments() {
    let mut page = Page::scene("inbox-active", true);
    let at = page
        .rt
        .state
        .pr_visible
        .iter()
        .copied()
        .find(|&i| {
            let pr = &page.rt.state.prs[i];
            pr.threads_loaded && pr.open_threads > 0
        })
        .expect("no active pull request with unresolved comments");
    let key = page.rt.state.pr_key(at);
    let open = page.rt.state.prs[at].open_threads;
    let row = page.under(&key);
    assert!(row.contains(&format!("{open} unresolved")), "unresolved comments are not named: {row}");
    let badge = page
        .all()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("threads") && e.help.is_some() && e.path.starts_with(page.get(&key).unwrap().path.as_str()))
        .expect("no comment state indicator");
    assert!(badge.help.as_deref().is_some_and(|h| h.contains("unresolved comment")), "{:?}", badge.help);

    page.rt.update(|s, _| {
        s.prs[at].open_threads = 0;
        s.refilter_prs();
    });
    page.settle();
    let row = page.under(&key);
    assert!(row.contains("Resolved"), "resolved comments are not named: {row}");
    assert!(!row.contains("0 unresolved"), "{row}");
    let badge = page
        .all()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("threads") && e.help.is_some() && e.path.starts_with(page.get(&key).unwrap().path.as_str()))
        .expect("no resolved comment indicator");
    assert_eq!(badge.help.as_deref(), Some("All comment threads are resolved"));

    page.rt.update(|s, _| {
        s.prs[at].threads_loaded = false;
        s.refilter_prs();
    });
    page.settle();
    let root = page.get(&key).unwrap().path;
    assert!(
        !page.all().iter().any(|e| e.key.as_deref() == Some("threads") && e.help.is_some() && e.path.starts_with(&root)),
        "unknown comment state must not claim Resolved"
    );
}

#[test]
fn mine_hides_the_creator_filter_and_switching_tabs_clears_it() {
    let mut page = Page::scene("inbox", true);
    assert!(page.has("pr-repo") && page.has("pr-search"));
    assert!(!page.has("pr-creator"), "Mine already means my pull requests; the creator filter is redundant");
    assert!(page.under("pr-controls").contains("All repositories"));
    page.click("tab-active");
    assert!(page.has("pr-creator"));
    assert!(page.get("pr-filters").unwrap().path.starts_with(&page.get("pr-controls").unwrap().path));
    assert!(page.get("pr-search").unwrap().path.starts_with(&page.get("pr-controls").unwrap().path));
    page.rt.update(|s, _| s.set_pr_creator(Some("Sam Sample".into())));
    page.settle();
    assert!(page.rt.state.pr_creators.contains("Sam Sample"));
    page.click("tab-mine");
    assert!(!page.has("pr-creator"));
    assert!(page.rt.state.pr_creators.is_empty(), "a hidden creator filter must not keep filtering Mine");
}

#[test]
fn the_status_column_names_every_pull_request_status() {
    let mut page = Page::scene("inbox-active", true);
    let state = &page.rt.state;
    let draft = state.pr_visible.iter().copied().find(|&i| state.prs[i].draft).expect("no draft pull request");
    let auto = state
        .pr_visible
        .iter()
        .copied()
        .find(|&i| state.prs[i].auto_complete && !state.prs[i].draft)
        .expect("no auto-complete pull request");
    let normal =
        state.pr_visible.iter().copied().find(|&i| !state.prs[i].draft && !state.prs[i].auto_complete).expect("no ordinary pull request");
    for (index, badge) in [(draft, "DRAFT"), (auto, "AUTO-COMPLETE"), (normal, "ACTIVE")] {
        let row = page.under(&page.rt.state.pr_key(index)).to_uppercase();
        assert!(row.contains(badge), "no {badge} badge: {row}");
    }

    page.click("tab-completed");
    let row = page.under(&page.rt.state.pr_key(page.rt.state.pr_visible[0])).to_uppercase();
    assert!(row.contains("COMPLETED"), "Completed needs a visible status badge: {row}");
}
