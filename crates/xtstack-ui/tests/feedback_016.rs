mod support;

use rune::{Key, Mods, TextEdit};
use support::Page;
use xtstack_ui::app::{App, Mode, PrPage, Screen, Stored, Tab};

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
    let at = state.pr_visible.iter().copied().find(|&i| state.prs[i].required || state.prs[i].conflicts).expect("no demo pull request with a flag");
    let key = state.pr_key(at);
    let row = page.under(&key);
    assert!(row.contains("Updated"), "{row}");
    for tag in ["Required", "Conflicts", "Draft", "NEW PUSH", "CHECKS QUEUED"] {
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
    assert!(row_text.contains("Updated Yesterday"), "{row_text}");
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
        .find(|e| e.key.as_deref() == Some("threads") && e.path.starts_with(page.get(&key).unwrap().path.as_str()))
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
        .find(|e| e.key.as_deref() == Some("threads") && e.path.starts_with(page.get(&key).unwrap().path.as_str()))
        .expect("no resolved comment indicator");
    assert_eq!(badge.help.as_deref(), Some("All comment threads are resolved"));

    page.rt.update(|s, _| {
        s.prs[at].threads_loaded = false;
        s.refilter_prs();
    });
    page.settle();
    let root = page.get(&key).unwrap().path;
    assert!(!page.all().iter().any(|e| e.key.as_deref() == Some("threads") && e.path.starts_with(&root)), "unknown comment state must not claim Resolved");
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
fn pull_request_statuses_tint_the_row_and_show_a_status_badge() {
    let mut page = Page::scene("inbox-active", true);
    let state = &page.rt.state;
    let draft = state.pr_visible.iter().copied().find(|&i| state.prs[i].draft).expect("no draft pull request");
    let auto = state.pr_visible.iter().copied().find(|&i| state.prs[i].auto_complete && !state.prs[i].draft).expect("no auto-complete pull request");
    let normal = state.pr_visible.iter().copied().find(|&i| !state.prs[i].draft && !state.prs[i].auto_complete).expect("no ordinary pull request");
    let (draft, auto, normal) = (state.pr_key(draft), state.pr_key(auto), state.pr_key(normal));
    let plain_fill = page.get(&normal).unwrap().fill.hex();
    assert!(page.under(&normal).to_uppercase().contains("ACTIVE"), "the ordinary row needs a visible ACTIVE badge: {}", page.under(&normal));
    for (key, status, help, badge) in [(&draft, "Draft", "Draft pull request", "DRAFT"), (&auto, "Auto-complete", "Auto-complete pull request", "AUTO-COMPLETE")] {
        let row = page.get(key).unwrap();
        assert_ne!(row.fill.hex(), plain_fill, "{status} must slightly tint its row");
        assert_eq!(row.help.as_deref(), Some(help));
        assert!(page.under(key).to_uppercase().contains(badge), "{status} needs a visible status badge: {}", page.under(key));
    }
    assert_ne!(page.get(&draft).unwrap().fill.hex(), page.get(&auto).unwrap().fill.hex());

    page.click("tab-completed");
    let done = page.rt.state.pr_visible[0];
    let key = page.rt.state.pr_key(done);
    let row = page.get(&key).unwrap();
    assert_eq!(row.help.as_deref(), Some("Completed pull request"));
    assert_ne!(row.fill.hex(), plain_fill);
    assert!(page.under(&key).to_uppercase().contains("COMPLETED"), "Completed needs a visible status badge: {}", page.under(&key));
}

#[test]
fn opening_a_pull_request_starts_on_overview_every_time() {
    let mut page = Page::scene("inbox", true);
    let first = page.rt.state.pr_key(page.rt.state.pr_visible[0]);
    page.click(&first);
    assert_eq!(page.rt.state.screen, Screen::Review);
    assert_eq!(page.rt.state.pulls.page, PrPage::Overview);
    assert!(page.has("pr-overview") && page.has("page-overview"));
    page.click("page-files");
    assert_eq!(page.rt.state.pulls.page, PrPage::Files);
    let second = page
        .rt
        .state
        .pr_visible
        .iter()
        .map(|&i| page.rt.state.pr_key(i))
        .find(|key| key != &first)
        .expect("only one pull request in the demo");
    page.rt.update(move |s, _| s.open_pr_key(&second));
    page.settle();
    assert_eq!(page.rt.state.screen, Screen::Review);
    assert_eq!(page.rt.state.pulls.page, PrPage::Overview);
    assert!(page.has("pr-overview"));
}

#[test]
fn overview_uses_a_reviewer_sidebar_and_shows_real_thread_comments() {
    let page = Page::scene("pr-overview", true);
    let main = page.get("pr-main").unwrap().rect;
    let sidebar = page.get("pr-sidebar").unwrap().rect;
    let reviewers = page.get("pr-reviewers").unwrap().rect;
    let description = page.get("pr-description").unwrap().rect;
    assert!((description[2] - main[2]).abs() <= 1.0, "description does not use the main column: {description:?} inside {main:?}");
    assert!((reviewers[2] - sidebar[2]).abs() <= 1.0, "reviewers do not fill the sidebar: {reviewers:?} inside {sidebar:?}");
    assert!(sidebar[2] < main[2] / 2.0, "reviewer sidebar is not slim: {sidebar:?}");
    assert!(main[0] + main[2] <= sidebar[0], "main and sidebar overlap");
    let meta = page.under("pr-meta");
    let creator = page.rt.state.pulls.overview.as_ref().unwrap().creator.name.clone();
    assert!(meta.contains(&creator), "creator is missing from metadata: {meta}");
    assert!(page.has("pr-comments") && page.has("thread-1"));
    let comments = page.under("pr-comments");
    assert!(comments.contains("Can this limit come from the shared settings?"), "{comments}");
    assert!(comments.contains("Yes, I will move it."), "{comments}");
    assert!(comments.contains("Sam Sample") && comments.contains("Kim Example"), "{comments}");
    assert!(!page.has("pr-checks") && !page.has("pr-pushes") && !page.has("pr-commits"));
}

#[test]
fn files_has_no_threads_and_activity_holds_builds_pushes_and_commits() {
    let page = Page::scene("review", true);
    assert!(page.has("tree-pane") && page.has("diff-pane"));
    assert!(!page.has("thread-pane") && !page.has("pr-comments") && !page.has("inline-t1"));
    assert!(!page.all().iter().any(|e| e.key.as_deref().is_some_and(|key| key.starts_with("thread-"))), "threads are still rendered in Files");

    let mut page = Page::scene("pr-overview", true);
    assert!(page.has("page-overview") && page.has("page-files") && page.has("page-activity"));
    assert!(!page.has("pr-checks") && !page.has("pr-pushes") && !page.has("pr-commits"));
    page.click("page-activity");
    assert_eq!(page.rt.state.pulls.page, PrPage::Activity);
    assert!(page.has("pr-activity") && page.has("pr-checks") && page.has("pr-pushes") && page.has("pr-commits"));
    let builds = page.under("pr-checks");
    assert!(builds.contains("demo-web-checks") && builds.contains("demo-api-checks"), "{builds}");
    assert!(!builds.contains("Minimum number of reviewers"), "non-build policy line is still shown: {builds}");
    assert!(!builds.contains("Work item linking"), "non-build policy line is still shown: {builds}");
    assert!(page.under("pr-pushes").contains("Push 3"));
    assert!(page.under("pr-commits").contains("DEMO commit 4"));
    assert!(!page.has("pr-comments") && !page.has("pr-main"));
    page.click("page-overview");
    assert!(page.has("pr-comments") && page.has("pr-sidebar") && !page.has("pr-activity"));
}

#[test]
fn settings_start_at_100_percent_with_the_sidebar_open_and_switch_theme() {
    let app = App::demo();
    assert_eq!(app.scale(), 100);
    assert_eq!(app.rail_w(), 144.0);
    assert!(app.dash.settings.sidebar_open);
    assert!(app.theme.is_none(), "a fresh install follows the system theme until one is chosen");

    let mut page = Page::demo();
    assert_eq!(page.get("rail").unwrap().rect[2], 144.0);
    page.click("settings-open");
    assert!(page.has("theme-dark") && page.has("theme-light"));
    page.click("theme-light");
    assert_eq!(page.rt.state.theme, Some(false));
    assert_eq!(page.rt.state.dash.settings.dark, Some(false));
    assert!(page.has("settings-body"));
    page.click("theme-dark");
    assert_eq!(page.rt.state.theme, Some(true));
    assert_eq!(page.rt.state.dash.settings.dark, Some(true));

    let mut next = App::empty(Mode::Live);
    next.restore(Stored { settings: page.rt.state.dash.settings.clone(), ..Stored::default() });
    assert_eq!(next.theme, Some(true));
    assert_eq!(next.scale(), 100);
    assert!(next.dash.settings.sidebar_open);

    let mut narrow = App::demo();
    narrow.set_scale(80);
    narrow.toggle_sidebar();
    assert_eq!((narrow.scale(), narrow.rail_w()), (80, 48.0));
    assert!(!narrow.dash.settings.sidebar_open);
}
