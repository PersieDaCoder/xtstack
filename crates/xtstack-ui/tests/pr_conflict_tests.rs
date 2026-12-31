mod support;

use std::sync::{Arc, Mutex};

use support::Page;
use xtstack_core::data::read_dispatch::{Data, Read};
use xtstack_core::model::{PrConflict, PrConflicts, PrOverview};
use xtstack_ui::app::{App, Mode, PrPage, Screen, Tab};
use xtstack_ui::demo;

static ASKED: Mutex<Vec<(u32, Read)>> = Mutex::new(Vec::new());

fn live_app() -> App {
    let mut app = App::empty(Mode::Live);
    app.receive(demo::snapshot());
    app.keyring.book = demo::book();
    app.keyring.loaded = true;
    app.screen = Screen::PrList;
    app.library.reader = Some(Arc::new(|ticket, read| ASKED.lock().unwrap().push((ticket, read))));
    app
}

fn answer_overview(page: &mut Page, overview: Box<PrOverview>) -> bool {
    let mut asked = ASKED.lock().unwrap();
    let Some(at) = asked.iter().position(|(_, read)| matches!(read, Read::Overview(_))) else { return false };
    let (ticket, _) = asked.remove(at);
    drop(asked);
    page.rt.update(|s, tx| s.receive_read(ticket, Ok(Data::Overview(overview)), tx));
    page.settle();
    true
}

fn reach(page: &mut Page, key: &str) {
    page.rt.update(|_, tx| tx.scroll_into_view(key.to_owned()));
    page.settle();
    page.click(key);
}

fn open_pr(page: &mut Page, fit: impl Fn(&xtstack_core::model::PullRequest) -> bool) {
    page.rt.update(|s, _| {
        s.go(Screen::PrList);
        s.set_tab(Tab::Active);
        let at = s
            .pr_visible
            .iter()
            .copied()
            .find(|&i| fit(&s.prs[i]))
            .unwrap_or_else(|| s.prs.iter().position(|pr| fit(pr)).expect("no matching demo pull request"));
        let key = s.pr_key(at);
        s.open_pr_key(&key);
        s.show_page(PrPage::Overview);
    });
    page.settle();
}

#[test]
fn conflicted_rows_say_merge_conflicts_even_when_comments_are_resolved() {
    // Tall, because the table draws only the rows that show.
    let page = Page::scene_at("inbox-active", true, (xtstack_ui::SIZE.0, 9000.0));
    let at = page
        .rt
        .state
        .pr_visible
        .iter()
        .copied()
        .find(|&i| {
            let pr = &page.rt.state.prs[i];
            pr.conflicts && pr.threads_loaded && pr.open_threads == 0
        })
        .expect("demo needs a conflicted pull request with resolved comments");
    let key = page.rt.state.pr_key(at);
    let row = page.under(&key);
    assert!(row.contains("Merge conflicts"), "conflicts are still invisible on the row: {row}");
    assert!(row.contains("Resolved"), "comment resolution should still be named: {row}");
    let root = page.get(&key).unwrap().path;
    let badge = page
        .all()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("conflicts") && e.path.starts_with(&root))
        .expect("no merge-conflict indicator on the row");
    assert_eq!(badge.rect[0] >= 0.0 && badge.rect[2] > 0.0, true, "conflict indicator is not visible: {:?}", badge.rect);
    assert!(
        badge.help.as_deref().is_some_and(|h| h.contains("merge conflicts") && h.contains("cannot merge")),
        "conflict indicator does not explain itself: {:?}",
        badge.help
    );

    let calm = page
        .rt
        .state
        .pr_visible
        .iter()
        .copied()
        .find(|&i| !page.rt.state.prs[i].conflicts && page.rt.state.prs[i].threads_loaded)
        .expect("no ordinary demo pull request");
    assert!(!page.under(&page.rt.state.pr_key(calm)).contains("Merge conflicts"), "ordinary rows must not claim conflicts");

    let draft = page
        .rt
        .state
        .pr_visible
        .iter()
        .copied()
        .find(|&i| {
            let pr = &page.rt.state.prs[i];
            pr.conflicts && pr.draft
        })
        .expect("demo needs a draft pull request with conflicts");
    assert!(page.under(&page.rt.state.pr_key(draft)).contains("Merge conflicts"), "draft rows must still show conflicts");
}

#[test]
fn conflict_overview_explains_the_blocker_lists_files_and_links_out() {
    let mut page = Page::scene("pr-conflict-overview", true);
    let overview = page.rt.state.pulls.overview.as_ref().expect("no overview").clone();
    assert_eq!(page.under("pr-status").trim(), "Merge conflicts");
    assert!(page.has("pr-conflict-panel"), "overview has no conflict panel");
    let panel = page.under("pr-conflict-panel");
    assert!(panel.contains("9 files conflict with develop"), "count is missing: {panel}");
    assert!(panel.contains("cannot merge"), "blocker is not explained: {panel}");
    assert!(panel.contains(&overview.pr.source_branch) && panel.contains("push"), "next step is missing: {panel}");
    assert!(panel.contains("web/src/routes/reports.tsx"), "conflicting file is missing: {panel}");
    assert!(panel.contains("Edited in both branches"), "conflict kind is missing: {panel}");
    assert!(panel.contains("Show all 9 files"), "full conflict list has no way to open: {panel}");
    assert!(page.has("conflict-file-4") && !page.has("conflict-file-5"), "the list should start with five files");
    assert!(page.has("pr-conflicts-open"), "no way to open the pull request in Azure DevOps");
    assert!(page.under("review-head").contains("Merge conflicts"), "{}", page.under("review-head"));
    assert!(page.under("review-head").contains("9 files"), "the header does not name the conflict count: {}", page.under("review-head"));

    reach(&mut page, "pr-conflicts-toggle");
    assert!(page.has("conflict-file-8"), "Show all did not reveal the remaining files");
    assert!(page.under("pr-conflict-panel").contains("Show fewer"), "{}", page.under("pr-conflict-panel"));
    assert!(page.under("pr-conflict-panel").contains("agent/tests/test_export.py"));

    reach(&mut page, "pr-conflicts-toggle");
    assert!(!page.has("conflict-file-5"), "Show fewer did not collapse the list");

    page.rt.update(|s, _| s.show_page(PrPage::Files));
    page.settle();
    assert!(page.under("review-head").contains("Merge conflicts") && page.under("review-head").contains("9 files"));

    page.rt.update(|s, _| s.show_page(PrPage::Overview));
    page.settle();
    reach(&mut page, "pr-conflicts-open");
    assert!(
        page.rt.state.notice.as_deref().is_some_and(|n| n.contains("DEMO")),
        "demo open should explain that no page opened: {:?}",
        page.rt.state.notice
    );
}

#[test]
fn draft_and_conflict_are_both_clear_and_offer_publish() {
    let page = Page::scene("pr-draft-conflict-overview", true);
    assert!(page.rt.state.pulls.overview.as_ref().is_some_and(|o| o.pr.draft && o.merge == "conflicts"));
    assert_eq!(page.under("pr-status").trim(), "Merge conflicts", "Draft must not hide the merge blocker");
    assert!(page.has("pr-draft-chip"), "draft state is hidden once Merge conflicts is primary");
    assert!(page.under("pr-state").contains("Draft"), "{}", page.under("pr-state"));
    let panel = page.under("pr-conflict-panel");
    assert!(panel.contains("also a draft") && panel.contains("Publish"), "draft guidance is missing: {panel}");
    assert!(page.has("pr-draft"), "the Publish action should stay available");
    assert!(!page.has("pr-complete"), "Complete must not be offered on a draft");
}

#[test]
fn ordinary_overview_has_no_conflict_callout_or_draft_chip() {
    let mut page = Page::scene("inbox-active", true);
    open_pr(&mut page, |pr| !pr.conflicts && !pr.draft);
    assert!(!page.has("pr-conflict-panel"));
    assert!(!page.has("pr-draft-chip"));
    assert!(!page.under("review-head").contains("Merge conflicts"));
    assert!(page.has("pr-status"));
}

#[test]
fn conflict_overview_still_explains_when_the_file_list_is_unknown() {
    let mut page = Page::scene("pr-conflict-overview", true);
    page.rt.update(|s, _| {
        if let Some(overview) = s.pulls.overview.as_mut() {
            overview.conflicts = PrConflicts::default();
        }
    });
    page.settle();
    let panel = page.under("pr-conflict-panel");
    assert!(panel.contains("Merge conflicts"), "generic blocker heading is missing: {panel}");
    assert!(!panel.contains("0 files"), "unknown conflict count must not read as zero files: {panel}");
    assert!(panel.contains("cannot merge") && panel.contains("push"), "next step is missing: {panel}");
    assert_eq!(page.under("pr-status").trim(), "Merge conflicts");
    assert!(!page.has("pr-conflict-files") && !page.has("pr-conflicts-toggle"));
    assert!(page.has("pr-conflicts-open"));
    assert!(page.under("review-head").contains("Merge conflicts"));
}

#[test]
fn conflict_callout_fits_narrow_windows_and_larger_text() {
    for scale in [100, 125] {
        let mut page = Page::scene_at("pr-conflict-overview", true, (1100.0, 640.0));
        page.set_scale(scale);
        assert!(page.has("pr-conflict-panel"), "{scale}%: conflict panel missing");
        assert!(page.overflows().is_empty(), "{scale}%: {:?}", page.overflows());
    }
    for scale in [100, 125] {
        let mut page = Page::scene_at("pr-draft-conflict-overview", true, (1100.0, 640.0));
        page.set_scale(scale);
        assert!(page.has("pr-conflict-panel"), "{scale}%: conflict panel missing");
        assert!(page.overflows().is_empty(), "{scale}%: {:?}", page.overflows());
    }
}

#[test]
fn resolving_conflicts_clears_the_overview_even_if_the_pr_flag_is_stale() {
    let mut page = Page::scene("pr-conflict-overview", true);
    page.rt.update(|s, _| {
        if let Some(overview) = s.pulls.overview.as_mut() {
            overview.merge = "succeeded".into();
        }
    });
    page.settle();
    assert!(!page.has("pr-conflict-panel"), "stale pr.conflicts kept the callout");
    assert!(!page.has("pr-conflicts"), "stale pr.conflicts kept the header warning");
    assert!(!page.under("pr-status").contains("Merge conflicts"), "{}", page.under("pr-status"));
}

#[test]
fn capped_conflict_lists_explain_the_cap_and_the_toggle() {
    let mut page = Page::scene("pr-conflict-overview", true);
    let files: Vec<PrConflict> = (0..500).map(|i| PrConflict { path: format!("src/module-{i:03}.ts"), kind: "editEdit".into() }).collect();
    page.rt.update(move |s, _| {
        if let Some(overview) = s.pulls.overview.as_mut() {
            overview.conflicts = PrConflicts { total: 600, files };
        }
    });
    page.settle();
    assert!(page.has("conflict-file-4") && !page.has("conflict-file-5"));
    let panel = page.under("pr-conflict-panel");
    assert!(panel.contains("Only the first 500 of 600 conflicting files could be read"), "{panel}");
    assert!(panel.contains("Show all 500 listed files"), "{panel}");
    assert!(!panel.contains("Show all 600 files"), "the toggle must not promise files that were not read: {panel}");

    reach(&mut page, "pr-conflicts-toggle");
    assert!(page.has("conflict-file-499"), "expanding the capped list did not show the read files");
    let panel = page.under("pr-conflict-panel");
    assert!(panel.contains("Show fewer"), "no way to collapse after expanding: {panel}");
    assert!(panel.contains("Only the first 500 of 600 conflicting files could be read"), "{panel}");
}

#[test]
fn a_long_target_branch_wraps_inside_the_conflict_callout() {
    let mut page = Page::scene_at("pr-conflict-overview", true, (1100.0, 640.0));
    page.rt.update(|s, _| {
        if let Some(overview) = s.pulls.overview.as_mut() {
            overview.pr.target_branch = "release/2026/quarter-four-attendance-export-and-weekly-email-reports".into();
        }
    });
    page.set_scale(125);
    assert!(page.has("pr-conflict-panel") && page.has("pr-conflict-heading"));
    assert!(page.overflows().is_empty(), "{:?}", page.overflows());
}

#[test]
fn an_overview_with_conflicts_updates_the_list_and_a_resolved_one_clears_it() {
    ASKED.lock().unwrap().clear();
    let mut page = Page::new(live_app, true);
    let at = page
        .rt
        .state
        .prs
        .iter()
        .position(|pr| pr.status == xtstack_core::model::PrStatus::Active && pr.conflicts && !pr.draft)
        .expect("demo needs a non-draft conflicted pull request");
    let key = page.rt.state.pr_key(at);
    page.rt.update(|s, _| {
        s.prs[at].conflicts = false;
        s.set_tab(Tab::Active);
        s.go(Screen::PrList);
        s.open_pr_key(&key);
    });
    page.settle();

    let pr_key = page.rt.state.open_pr.as_ref().expect("pull request did not open").key();
    let Ok(Data::Overview(mut overview)) = demo::read(&page.rt.state, &Read::Overview(pr_key)) else {
        panic!("demo overview did not build")
    };
    overview.merge = "conflicts".into();
    overview.pr.conflicts = true;
    overview.conflicts = PrConflicts { total: 1, files: vec![PrConflict { path: "src/conflict.ts".into(), kind: "editEdit".into() }] };
    assert!(answer_overview(&mut page, overview), "opening the pull request did not ask for its overview");
    assert!(page.rt.state.prs[at].conflicts, "an overview with conflicts did not update the list row");
    assert!(page.rt.state.open_pr.as_ref().is_some_and(|pr| pr.conflicts));
    assert!(page.has("pr-conflict-panel") && page.has("pr-conflicts"));

    page.rt.update(|s, _| s.go(Screen::PrList));
    page.settle();
    assert!(page.under(&key).contains("Merge conflicts"), "list row missed the conflict discovered by the overview: {}", page.under(&key));

    page.rt.update(|s, _| s.need_overview());
    page.settle();
    let pr_key = page.rt.state.open_pr.as_ref().expect("pull request did not stay open").key();
    let Ok(Data::Overview(mut resolved)) = demo::read(&page.rt.state, &Read::Overview(pr_key)) else {
        panic!("demo overview did not build")
    };
    resolved.merge = "succeeded".into();
    resolved.pr.conflicts = true;
    resolved.conflicts = PrConflicts::default();
    assert!(answer_overview(&mut page, resolved), "refreshing the overview did not ask for it");
    assert!(!page.rt.state.prs[at].conflicts, "a resolved overview did not clear the list flag");
    assert!(!page.under(&key).contains("Merge conflicts"), "list row kept the stale conflict badge: {}", page.under(&key));

    page.rt.update(|s, _| s.go(Screen::PrReview));
    page.settle();
    assert!(!page.has("pr-conflict-panel") && !page.has("pr-conflicts"), "resolved conflicts still show in the review header/overview");
}
