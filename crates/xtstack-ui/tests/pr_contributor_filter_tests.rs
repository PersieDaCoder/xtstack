mod support;

use std::sync::{Arc, Mutex};

use rune::{Key, Mods};
use support::Page;
use xtstack_core::data::read_dispatch::{Data, Read};
use xtstack_ui::app::{App, Mode, Screen, Tab, pr_has_status};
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

fn close_menu(page: &mut Page) {
    page.press(Key::Escape, Mods::default());
}

fn cleared_live_app() -> App {
    let mut snapshot = demo::snapshot();
    for pr in &mut snapshot.pull_requests {
        pr.main_contributor.clear();
        pr.main_contributor_commits = 0;
        pr.contributors_loaded = false;
    }
    let mut app = App::empty(Mode::Live);
    app.receive(snapshot);
    app.keyring.book = demo::book();
    app.keyring.loaded = true;
    app.screen = Screen::PrList;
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

#[test]
fn rows_show_a_main_contributor_avatar_beside_the_name() {
    let mut page = Page::scene_at("inbox-active", true, (2000.0, 900.0));
    page.rt.update(|s, _| s.set_table_column(Screen::PrList, "contributor", true));
    page.settle();
    let at = page
        .rt
        .state
        .pr_visible
        .iter()
        .copied()
        .find(|&i| {
            let pr = &page.rt.state.prs[i];
            pr.contributors_loaded && !pr.main_contributor.is_empty()
        })
        .expect("no row with a main contributor");
    let key = page.rt.state.pr_key(at);
    let root = page.get(&key).unwrap().path;
    let cell = page
        .all()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("contributor") && e.path.starts_with(&format!("{root}/")))
        .expect("row has no main contributor");
    let parts: Vec<_> = page.all().into_iter().filter(|e| e.path.starts_with(&format!("{}/", cell.path))).collect();
    let name = &page.rt.state.prs[at].main_contributor;
    let label = parts.iter().find(|e| e.text.as_deref() == Some(name)).expect("the name is not beside the avatar");
    let avatar = parts.iter().find(|e| e.rect[2] >= 16.0 && e.rect[3] >= 16.0 && e.rect[0] + e.rect[2] <= label.rect[0] + 0.5);
    assert!(avatar.is_some(), "no avatar before the name: {:?}", label.rect);

    let calm = page
        .rt
        .state
        .pr_visible
        .iter()
        .copied()
        .find(|&i| !page.rt.state.prs[i].contributors_loaded || page.rt.state.prs[i].main_contributor.is_empty());
    if let Some(index) = calm {
        let root = page.get(&page.rt.state.pr_key(index)).unwrap().path;
        assert!(
            !page.all().iter().any(|e| e.key.as_deref() == Some("contributor") && e.path.starts_with(&format!("{root}/"))),
            "a row without a known contributor still renders an avatar"
        );
    }
}

#[test]
fn live_inbox_requests_avatars_for_main_contributors() {
    ASKED.lock().unwrap().clear();
    let mut page = Page::new(live_app, true);
    page.rt.update(|s, tx| s.show(Screen::PrList, tx));
    page.settle();
    let asked = ASKED.lock().unwrap();
    let wanted: Vec<String> = asked
        .iter()
        .filter_map(|(_, read)| match read {
            Read::Avatar { wanted, .. } => Some(wanted.clone()),
            _ => None,
        })
        .collect();
    assert!(wanted.iter().any(|name| name == "Kim Example"), "main contributor avatar was not requested: {wanted:?}");
    assert!(wanted.iter().any(|name| name == "Sam Sample"), "main contributor avatar was not requested: {wanted:?}");
}

#[test]
fn main_contributor_filter_narrows_rows_and_clears() {
    let mut page = Page::scene("inbox-active", true);
    let total = page.rt.state.pr_visible.len();
    let target = "Kim Example";
    assert!(
        page.rt.state.prs.iter().any(|pr| pr.contributors_loaded && pr.main_contributor == target),
        "demo has no Kim Example contributor"
    );
    assert!(page.rt.state.prs.iter().any(|pr| pr.main_contributor != target), "demo needs a non-matching contributor");

    page.click("pr-contributor");
    let focused = page.focused().expect("contributor search field is not focused");
    assert_eq!(focused.role, "combobox");
    assert_eq!(focused.label.as_deref(), Some("Search contributors"));
    page.typed("Kim");
    let option = page
        .all()
        .into_iter()
        .find(|e| e.role == "option" && e.label.as_deref() == Some(target) && !e.disabled)
        .unwrap_or_else(|| panic!("typing Kim did not show contributor {target}"));
    page.click(&option.key.expect("contributor option has no key"));
    assert!(page.rt.state.pr_contributors.contains(target));
    assert!(page.rt.state.pr_contributor_pick.is_open(), "multi-select should stay open for another contributor");
    close_menu(&mut page);
    assert!(!page.rt.state.pr_visible.is_empty());
    assert!(
        page.rt.state.pr_visible.iter().all(|&i| page.rt.state.prs[i].main_contributor == target),
        "contributor filter kept a row with another main contributor"
    );
    assert!(page.rt.state.pr_visible.len() < total, "contributor filter matched every row");
    assert!(page.under("pr-filters").contains(target), "{}", page.under("pr-filters"));
    assert!(page.has("pr-clear-filters"));
    assert!(
        page.get("pr-contributor").unwrap().label.as_deref().is_some_and(|l| l.contains(target)),
        "{:?}",
        page.get("pr-contributor").unwrap().label
    );

    page.click("pr-clear-filters");
    assert!(page.rt.state.pr_contributors.is_empty() && page.rt.state.pr_statuses.is_empty() && !page.rt.state.pr_filtered());
    assert_eq!(page.rt.state.pr_visible.len(), total, "Clear filters did not restore every row");

    page.click("tab-mine");
    assert!(page.has("pr-contributor"), "Mine should offer the main contributor filter");
    assert!(page.has("pr-status"), "Mine should offer the PR status filter");
    assert!(!page.has("pr-creator"), "Mine still hides the redundant creator filter");
    assert!(page.under("pr-filters").contains("All contributors") && page.under("pr-filters").contains("All statuses"));
}

#[test]
fn status_filter_toggles_multiple_choices_and_or_matches() {
    let mut page = Page::scene("inbox-active", true);
    let draft_count = page.rt.state.pr_status_count("Draft");
    let conflict_count = page.rt.state.pr_status_count("Merge conflicts");
    assert!(draft_count > 0 && conflict_count > 0, "demo needs draft and conflict rows: {draft_count} {conflict_count}");

    page.click("pr-status");
    let menu = page.under("pr-status-menu-menu");
    for status in ["Draft", "Auto-complete", "Merge conflicts"] {
        assert!(menu.contains(status), "Active status menu misses {status}: {menu}");
    }
    for status in ["Completed", "Abandoned"] {
        assert!(!menu.contains(status), "Active status menu offers impossible status {status}: {menu}");
    }
    assert!(
        page.get("pr-status-draft").unwrap().label.as_deref().is_some_and(|l| l.starts_with(&format!("Draft ({draft_count})"))),
        "{:?}",
        page.get("pr-status-draft").unwrap().label
    );

    page.click("pr-status-draft");
    assert!(page.rt.state.pr_statuses.contains("Draft"));
    assert_eq!(page.rt.state.pr_visible.len(), draft_count);
    assert!(page.rt.state.pr_visible.iter().all(|&i| pr_has_status(&page.rt.state.prs[i], "Draft")));
    assert!(page.under("pr-filters").contains("Draft"), "{}", page.under("pr-filters"));

    page.click("pr-status-merge-conflicts");
    assert!(page.rt.state.pr_statuses.contains("Draft") && page.rt.state.pr_statuses.contains("Merge conflicts"));
    let expected = draft_count + conflict_count
        - page.rt.state.prs.iter().filter(|pr| pr_has_status(pr, "Draft") && pr_has_status(pr, "Merge conflicts")).count();
    assert_eq!(page.rt.state.pr_visible.len(), expected, "multi-select should OR the chosen statuses");
    assert!(page.rt.state.pr_visible.iter().all(|&i| {
        let pr = &page.rt.state.prs[i];
        pr_has_status(pr, "Draft") || pr_has_status(pr, "Merge conflicts")
    }));
    assert!(page.under("pr-filters").contains("Status: 2"), "{}", page.under("pr-filters"));

    page.click("pr-status-auto-complete");
    assert!(page.rt.state.pr_statuses.len() == 3);
    assert!(page.rt.state.pr_visible.iter().all(|&i| {
        let pr = &page.rt.state.prs[i];
        pr_has_status(pr, "Draft") || pr_has_status(pr, "Merge conflicts") || pr_has_status(pr, "Auto-complete")
    }));

    close_menu(&mut page);
    assert!(page.rt.state.open_menu.is_none(), "Escape should close the status menu");

    page.click("tab-completed");
    assert!(page.rt.state.tab == Tab::Completed);
    assert!(page.rt.state.pr_statuses.is_empty(), "Active-only statuses should clear on the Completed tab");
    page.click("pr-status");
    let menu = page.under("pr-status-menu-menu");
    assert!(menu.contains("Completed"), "Completed tab misses Completed: {menu}");
    for status in ["Draft", "Auto-complete", "Merge conflicts", "Abandoned"] {
        assert!(!menu.contains(status), "Completed tab offers {status}: {menu}");
    }
    page.click("pr-status-completed");
    assert!(page.rt.state.pr_statuses.contains("Completed"));
    assert!(page.rt.state.pr_visible.iter().all(|&i| pr_has_status(&page.rt.state.prs[i], "Completed")));
    assert!(!page.rt.state.pr_visible.is_empty());
    close_menu(&mut page);

    page.click("tab-active");
    assert!(page.rt.state.pr_statuses.is_empty(), "Completed-only status should clear on the Active tab");
    assert!(!page.has("pr-clear-filters"), "no filters should remain after the tab switch");

    page.click("pr-status");
    page.click("pr-status-all");
    assert!(page.rt.state.pr_statuses.is_empty(), "All statuses did not clear the status filter");
    assert!(page.rt.state.open_menu.is_none());
}

#[test]
fn status_filter_empty_state_and_narrow_layouts() {
    let mut page = Page::scene("inbox-active", true);
    let mut empty = None;
    'outer: for name in page.rt.state.pr_contributor_choices() {
        for repo in page.rt.state.pr_repo_choices() {
            for status in ["Draft", "Auto-complete", "Merge conflicts"] {
                let hit = page.rt.state.prs.iter().any(|pr| {
                    pr.status == xtstack_core::model::PrStatus::Active
                        && pr.main_contributor == name
                        && pr.repo == repo
                        && pr_has_status(pr, status)
                });
                if !hit {
                    empty = Some((name, repo, status));
                    break 'outer;
                }
            }
        }
    }
    let (target, repo, status) = empty.expect("demo needs an empty contributor/repository/status combination");
    page.rt.update(move |s, _| {
        s.set_pr_contributor(Some(target));
        s.set_pr_repo(Some(repo));
        s.set_pr_status(Some(status.into()));
    });
    page.settle();
    assert!(!page.rt.state.pr_contributors.is_empty() && !page.rt.state.pr_repos.is_empty() && page.rt.state.pr_statuses.len() == 1);
    assert!(page.rt.state.pr_visible.is_empty(), "expected no rows for that contributor, repository and status");
    assert!(page.says("No pull requests match"));
    assert!(page.has("pr-clear-filters"));
    page.click("pr-clear-filters");
    assert!(page.rt.state.pr_contributors.is_empty() && page.rt.state.pr_repos.is_empty() && page.rt.state.pr_statuses.is_empty());
    assert!(!page.rt.state.pr_visible.is_empty());

    for scene in ["inbox-contributor", "inbox-status"] {
        for scale in [100, 110, 125] {
            let mut page = Page::scene_at(scene, true, (1100.0, 640.0));
            page.set_scale(scale);
            let root = page.get("kit-root").unwrap().rect;
            for key in ["pr-repo", "pr-creator", "pr-contributor", "pr-status", "pr-search", "pr-clear-filters"] {
                let e = page.get(key).unwrap_or_else(|| panic!("{scene} {scale}%: no {key}"));
                assert!(
                    e.rect[0] >= root[0] && e.rect[0] + e.rect[2] <= root[0] + root[2] + 0.5,
                    "{scene} {scale}%: {key} {:?} outside {root:?}",
                    e.rect
                );
            }
            assert!(page.overflows().is_empty(), "{scene} {scale}%: {:?}", page.overflows());
        }
    }

    let mut menu = Page::scene_at("inbox-status-menu", true, (1100.0, 640.0));
    menu.set_scale(125);
    let root = menu.get("kit-root").unwrap().rect;
    let draft = menu.get("pr-status-draft").expect("status menu did not open");
    assert!(
        draft.rect[0] >= root[0] && draft.rect[0] + draft.rect[2] <= root[0] + root[2] + 0.5,
        "status menu item left the window: {:?}",
        draft.rect
    );
}

#[test]
fn contributor_filter_does_not_block_the_completed_backfill() {
    ASKED.lock().unwrap().clear();
    let mut page = Page::new(cleared_live_app, true);
    page.rt.update(|s, _| {
        s.dash.data = Some(xtstack_core::home::home_data::HomeData::default());
        s.set_tab(Tab::Completed);
        s.set_pr_contributor(Some("Kim Example".into()));
        s.go(Screen::PrList);
    });
    page.settle();
    assert!(page.rt.state.pr_visible.is_empty(), "unloaded completed rows cannot match a contributor yet");
    assert!(answer_contributors(&mut page), "the contributor filter blocked the completed backfill");
    assert!(
        page.rt.state.prs.iter().filter(|pr| pr.status == xtstack_core::model::PrStatus::Completed).all(|pr| pr.contributors_loaded),
        "not every completed row was backfilled"
    );
    assert!(!page.rt.state.pr_visible.is_empty(), "completed rows with Kim Example should appear after backfill");
    assert!(page.rt.state.pr_visible.iter().all(|&i| page.rt.state.prs[i].main_contributor == "Kim Example"));
    assert!(page.rt.state.pr_contributors.contains("Kim Example"), "a valid contributor filter was cleared by the backfill");
}
