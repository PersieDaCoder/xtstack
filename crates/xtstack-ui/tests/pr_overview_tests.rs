mod support;

use support::Page;
use xtstack_ui::app::{PrPage, Screen};

#[test]
fn opening_a_pull_request_starts_on_overview_every_time() {
    let mut page = Page::scene("inbox", true);
    let first = page.rt.state.pr_key(page.rt.state.pr_visible[0]);
    page.click(&first);
    assert_eq!(page.rt.state.screen, Screen::PrReview);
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
    assert_eq!(page.rt.state.screen, Screen::PrReview);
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
    assert!(
        !page.all().iter().any(|e| e.key.as_deref().is_some_and(|key| key.starts_with("thread-"))),
        "threads are still rendered in Files"
    );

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
