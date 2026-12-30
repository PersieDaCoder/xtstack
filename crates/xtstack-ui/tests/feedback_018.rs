mod support;

use std::sync::{Arc, Mutex};

use rune::TextEdit;
use support::Page;
use xtstack_core::live::{Data, Read};
use xtstack_core::model::{PrStatus, Snapshot};
use xtstack_ui::app::{App, Mode, Screen, Tab};
use xtstack_ui::demo;

static ASKED: Mutex<Vec<(u32, Read)>> = Mutex::new(Vec::new());

fn cleared_snapshot() -> Snapshot {
    let mut snapshot = demo::snapshot();
    for pr in &mut snapshot.pull_requests {
        pr.main_contributor.clear();
        pr.main_contributor_commits = 0;
        pr.contributors_loaded = false;
    }
    snapshot
}

fn live_app() -> App {
    let mut app = App::empty(Mode::Live);
    app.receive(cleared_snapshot());
    app.keyring.book = demo::book();
    app.keyring.loaded = true;
    app.screen = Screen::Inbox;
    app.library.reader = Some(Arc::new(|ticket, read| ASKED.lock().unwrap().push((ticket, read))));
    app
}

fn answer_contributors(page: &mut Page) -> bool {
    let mut asked = ASKED.lock().unwrap();
    let Some(at) = asked.iter().position(|(_, read)| matches!(read, Read::Contributors(_))) else { return false };
    let (ticket, Read::Contributors(keys)) = asked.remove(at) else { unreachable!() };
    drop(asked);
    let results: Vec<_> = keys
        .into_iter()
        .map(|key| {
            let found = page
                .rt
                .state
                .prs
                .iter()
                .find(|pr| pr.id == key.id && pr.org == key.place.org && pr.repo == key.repo)
                .map(|pr| (demo::demo_contributor(pr.id, &pr.author), 3));
            (key, Ok(found))
        })
        .collect();
    page.rt.update(|s, tx| s.receive_read(ticket, Ok(Data::Contributors(results)), tx));
    page.settle();
    true
}

fn answer_overview(page: &mut Page, overview: Box<xtstack_core::model::PrOverview>) -> bool {
    let mut asked = ASKED.lock().unwrap();
    let Some(at) = asked.iter().position(|(_, read)| matches!(read, Read::Overview(_))) else { return false };
    let (ticket, _) = asked.remove(at);
    drop(asked);
    page.rt.update(|s, tx| s.receive_read(ticket, Ok(Data::Overview(overview)), tx));
    page.settle();
    true
}

#[test]
fn inbox_rows_name_the_main_contributor() {
    let page = Page::scene("inbox-active", true);
    let (mut distinct, mut same) = (0, 0);
    let mut with_commits = 0;
    for &index in &page.rt.state.pr_visible {
        let pr = &page.rt.state.prs[index];
        if !pr.contributors_loaded || pr.main_contributor.trim().is_empty() {
            continue;
        }
        let key = page.rt.state.pr_key(index);
        let row = page.under(&key);
        assert!(row.contains(&pr.main_contributor), "row for PR {} hides main contributor {}: {row}", pr.id, pr.main_contributor);
        assert!(row.to_lowercase().contains("main contributor"), "row for PR {} does not name the role: {row}", pr.id);
        assert!(row.contains(&format!("main contributor: {}", pr.main_contributor)), "main contributor is not named uniformly: {row}");
        if pr.main_contributor.eq_ignore_ascii_case(&pr.author) {
            same += 1;
        } else {
            distinct += 1;
        }
        let root = page.get(&key).unwrap().path;
        if let Some(element) = page
            .all()
            .into_iter()
            .find(|e| e.path.starts_with(&format!("{root}/")) && e.help.as_deref().is_some_and(|h| h.contains("Main contributor:")))
        {
            with_commits += 1;
            assert!(element.help.as_deref().is_some_and(|h| h.contains("commits")), "{:?}", element.help);
        }
    }
    assert!(distinct > 0, "demo should include rows whose main contributor is not the creator");
    assert!(same > 0, "demo should include rows whose main contributor is the creator");
    assert!(with_commits > 0, "rows should explain the commit count in their help text");
}

#[test]
fn contributors_are_hidden_until_known_and_for_prs_without_commits() {
    let mut page = Page::scene("inbox-active", true);
    let at = page
        .rt
        .state
        .pr_visible
        .iter()
        .copied()
        .find(|&i| {
            let pr = &page.rt.state.prs[i];
            pr.contributors_loaded && !pr.main_contributor.is_empty() && !pr.main_contributor.eq_ignore_ascii_case(&pr.author)
        })
        .expect("no demo pull request with a distinct contributor");
    let key = page.rt.state.pr_key(at);
    let name = page.rt.state.prs[at].main_contributor.clone();
    assert!(page.under(&key).contains(&name));

    page.rt.update(|s, _| s.prs[at].contributors_loaded = false);
    page.settle();
    let row = page.under(&key);
    assert!(!row.to_lowercase().contains("main contributor"), "unloaded contributor still shows a label: {row}");
    assert!(!row.contains(&name), "unloaded contributor leaks a stale name: {row}");

    page.rt.update(|s, _| {
        s.prs[at].contributors_loaded = true;
        s.prs[at].main_contributor.clear();
        s.prs[at].main_contributor_commits = 0;
    });
    page.settle();
    let row = page.under(&key);
    assert!(!row.to_lowercase().contains("main contributor"), "a pull request with no commits should not claim a contributor: {row}");

    page.rt.update(|s, _| {
        s.prs[at].main_contributor = name.clone();
        s.prs[at].main_contributor_commits = 1;
    });
    page.settle();
    assert!(page.under(&key).contains(&format!("main contributor: {name}")), "{}", page.under(&key));
}

#[test]
fn home_contributors_backfill_live_rows_after_a_snapshot() {
    let demo_app = App::demo();
    let (_, home_data) = demo::home(&demo_app);
    let watched = home_data
        .prs
        .iter()
        .find(|w| w.pr.contributors_loaded && !w.pr.main_contributor.is_empty() && !w.pr.main_contributor.eq_ignore_ascii_case(&w.pr.author))
        .expect("demo home needs a watched PR with a distinct contributor")
        .clone();
    let mut page = Page::new(live_app, true);
    let snapshot = cleared_snapshot();
    page.rt.update(move |s, _| {
        s.dash.data = Some(home_data);
        s.receive(snapshot);
        s.set_tab(Tab::Active);
        s.go(Screen::Inbox);
    });
    page.settle();
    let at = page
        .rt
        .state
        .prs
        .iter()
        .position(|pr| pr.id == watched.pr.id && pr.org == watched.pr.org && pr.repo == watched.pr.repo)
        .expect("the watched PR is missing from the list");
    let pr = &page.rt.state.prs[at];
    assert!(pr.contributors_loaded, "Home did not mark the contributor as loaded");
    assert_eq!(pr.main_contributor, watched.pr.main_contributor, "Home did not backfill the main contributor");
    assert_eq!(pr.main_contributor_commits, watched.pr.main_contributor_commits);
    let key = page.rt.state.pr_key(at);
    let row = page.under(&key);
    assert!(row.contains(&watched.pr.main_contributor), "row did not pick up the Home contributor: {row}");
    assert!(row.contains("main contributor"), "{row}");
}

#[test]
fn opening_a_pr_copies_the_overview_main_contributor_to_its_row() {
    ASKED.lock().unwrap().clear();
    let mut page = Page::new(live_app, true);
    let at = page
        .rt
        .state
        .prs
        .iter()
        .position(|pr| pr.status == PrStatus::Active && pr.main_contributor.is_empty())
        .expect("cleared snapshot needs an active pull request");
    let key = page.rt.state.pr_key(at);
    page.rt.update(|s, _| {
        s.set_tab(Tab::Active);
        s.go(Screen::Inbox);
        s.open_pr_key(&key);
    });
    page.settle();
    let pr_key = page.rt.state.open_pr.as_ref().expect("pull request did not open").key();
    let Ok(Data::Overview(mut overview)) = demo::read(&page.rt.state, &Read::Overview(pr_key)) else { panic!("demo overview did not build") };
    overview.pr.main_contributor = "Kim Example".into();
    overview.pr.main_contributor_commits = 7;
    overview.pr.contributors_loaded = true;
    assert!(answer_overview(&mut page, overview), "opening the pull request did not ask for its overview");
    assert_eq!(page.rt.state.open_pr.as_ref().map(|p| p.main_contributor.as_str()), Some("Kim Example"));
    assert_eq!(page.rt.state.prs[at].main_contributor, "Kim Example");
    assert_eq!(page.rt.state.prs[at].main_contributor_commits, 7);
    assert!(page.rt.state.prs[at].contributors_loaded);

    page.rt.update(|s, _| s.go(Screen::Inbox));
    page.settle();
    assert!(page.under(&key).contains("Kim Example"), "row did not pick up the overview contributor: {}", page.under(&key));
    assert!(page.under(&key).contains("main contributor"), "{}", page.under(&key));
}

#[test]
fn pr_search_matches_the_main_contributor() {
    let mut page = Page::scene("inbox-active", true);
    let target = page
        .rt
        .state
        .prs
        .iter()
        .find(|pr| pr.status == PrStatus::Active && pr.contributors_loaded && pr.main_contributor == "Kim Example" && pr.author != "Kim Example")
        .cloned()
        .expect("demo needs a PR whose main contributor is Kim Example");
    page.rt.update(|s, _| {
        s.pr_search = TextEdit::new("Kim Example");
        s.refilter_prs();
    });
    page.settle();
    let target_index = page.rt.state.prs.iter().position(|pr| pr.id == target.id && pr.org == target.org && pr.repo == target.repo).unwrap();
    assert!(page.rt.state.pr_visible.contains(&target_index), "search did not match the main contributor");
    let key = page.rt.state.pr_key(target_index);
    assert!(page.under(&key).contains("main contributor: Kim Example"), "{}", page.under(&key));
}

#[test]
fn contributor_text_fits_narrow_windows_and_large_text() {
    for scale in [100, 110, 125] {
        let mut page = Page::scene_at("inbox-active", true, (1100.0, 640.0));
        page.set_scale(scale);
        let at = page
            .rt
            .state
            .pr_visible
            .iter()
            .copied()
            .find(|&i| {
                let pr = &page.rt.state.prs[i];
                pr.contributors_loaded && !pr.main_contributor.is_empty() && !pr.main_contributor.eq_ignore_ascii_case(&pr.author)
            })
            .expect("no PR with a distinct contributor");
        let key = page.rt.state.pr_key(at);
        let row = page.under(&key);
        assert!(row.to_lowercase().contains("main contributor"), "{scale}%: row lost the contributor label: {row}");
        assert!(page.overflows().is_empty(), "{scale}%: {:?}", page.overflows());
    }
    let mut page = Page::scene_at("inbox-completed", true, (1100.0, 640.0));
    page.set_scale(125);
    let at = page.rt.state.pr_visible.first().copied().expect("no completed PRs");
    let row = page.under(&page.rt.state.pr_key(at));
    assert!(row.to_lowercase().contains("main contributor"), "completed row lost the contributor label: {row}");
    assert!(page.overflows().is_empty(), "completed at 125%: {:?}", page.overflows());
}

#[test]
fn completed_rows_without_home_coverage_are_backfilled_lazily_and_survive_refresh() {
    ASKED.lock().unwrap().clear();
    let mut page = Page::new(live_app, true);
    page.rt.update(|s, _| {
        // Home has loaded but covers only recent completed rows.
        s.dash.data = Some(xtstack_core::home::HomeData::default());
        s.set_tab(Tab::Completed);
        s.go(Screen::Inbox);
    });
    page.settle();
    assert!(!page.rt.state.pr_visible.is_empty(), "demo needs completed rows");
    assert!(page.rt.state.pr_visible.iter().all(|&i| !page.rt.state.prs[i].contributors_loaded));
    assert!(answer_contributors(&mut page), "completed rows did not ask for their contributors");
    assert!(page.rt.state.pr_visible.iter().all(|&i| page.rt.state.prs[i].contributors_loaded), "not every completed row was backfilled");
    let at = page.rt.state.pr_visible[0];
    let pr = page.rt.state.prs[at].clone();
    let expected = demo::demo_contributor(pr.id, &pr.author);
    assert_eq!(pr.main_contributor, expected);
    assert_eq!(pr.main_contributor_commits, 3);
    let key = page.rt.state.pr_key(at);
    let row = page.under(&key);
    assert!(row.contains(&format!("main contributor: {expected}")), "completed row did not show the backfilled contributor: {row}");

    // A periodic snapshot refresh must not blank the rows that were already read.
    let snapshot = cleared_snapshot();
    page.rt.update(move |s, _| s.receive(snapshot));
    page.settle();
    assert!(page.rt.state.prs[at].contributors_loaded, "a snapshot refresh lost the completed contributor");
    assert_eq!(page.rt.state.prs[at].main_contributor, expected);
    assert!(page.under(&key).contains(&expected), "{}", page.under(&key));
}

#[test]
fn home_arriving_after_the_snapshot_replaces_an_older_loaded_contributor() {
    let demo_app = App::demo();
    let (_, home_data) = demo::home(&demo_app);
    let watched = home_data
        .prs
        .iter()
        .find(|w| w.pr.contributors_loaded && !w.pr.main_contributor.is_empty() && !w.pr.main_contributor.eq_ignore_ascii_case(&w.pr.author))
        .expect("demo home needs a watched PR with a distinct contributor")
        .clone();
    let mut page = Page::new(live_app, true);
    let mut snapshot = cleared_snapshot();
    // The phone-book snapshot already has an older contributor loaded for the row.
    for pr in &mut snapshot.pull_requests {
        if pr.id == watched.pr.id && pr.org == watched.pr.org && pr.repo == watched.pr.repo {
            pr.main_contributor = "Old Name".into();
            pr.main_contributor_commits = 1;
            pr.contributors_loaded = true;
        }
    }
    page.rt.update(move |s, _| {
        s.receive(snapshot);
        s.set_tab(Tab::Active);
        s.go(Screen::Inbox);
    });
    page.settle();
    let at = page.rt.state.prs.iter().position(|pr| pr.id == watched.pr.id && pr.org == watched.pr.org && pr.repo == watched.pr.repo).unwrap();
    let key = page.rt.state.pr_key(at);
    assert!(page.under(&key).contains("Old Name"), "{}", page.under(&key));

    page.rt.update(move |s, _| {
        s.dash.data = Some(home_data);
        s.receive(cleared_snapshot());
    });
    page.settle();
    assert_eq!(page.rt.state.prs[at].main_contributor, watched.pr.main_contributor);
    assert_eq!(page.rt.state.prs[at].main_contributor_commits, watched.pr.main_contributor_commits);
    let row = page.under(&key);
    assert!(row.contains(&format!("main contributor: {}", watched.pr.main_contributor)), "{row}");
    assert!(!row.contains("Old Name"), "stale contributor is still shown: {row}");
}
