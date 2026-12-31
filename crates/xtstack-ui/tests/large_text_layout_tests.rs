mod support;

use rune::{Key, Mods};
use support::Page;
use xtstack_ui::app::{App, Draft, Mode, Screen};
use xtstack_ui::demo;

const SMALL: (f32, f32) = (1100.0, 640.0);

fn inside(outer: [f32; 4], inner: [f32; 4]) -> bool {
    inner[0] >= outer[0] - 0.5
        && inner[1] >= outer[1] - 0.5
        && inner[0] + inner[2] <= outer[0] + outer[2] + 0.5
        && inner[1] + inner[3] <= outer[1] + outer[3] + 0.5
}

fn scene_at_scale(name: &str, size: (f32, f32), scale: u16) -> Page {
    let mut page = Page::scene_at(name, true, size);
    page.set_scale(scale);
    page
}

#[test]
fn home_needs_you_chips_stay_inside_the_hero_at_every_text_size() {
    for scale in [80, 100, 110, 125] {
        for scene in ["home", "home-project", "home-empty"] {
            let page = scene_at_scale(scene, SMALL, scale);
            let hero = page.get("home-hero").unwrap().rect;
            for e in page.all() {
                let key = e.key.as_deref().unwrap_or_default();
                if key.starts_with("home-cause-") || key == "home-elsewhere" {
                    assert!(inside(hero, e.rect), "{scene} at {scale}%: {key} {:?} outside hero {hero:?}", e.rect);
                }
            }
            assert!(page.overflows().is_empty(), "{scene} at {scale}%: {:?}", page.overflows());
        }
        let mut page = Page::sized(App::demo, true, SMALL);
        page.set_scale(scale);
        page.cmd(Key::Command('1'));
        let hero = page.get("home-hero").unwrap().rect;
        for e in page.all() {
            let key = e.key.as_deref().unwrap_or_default();
            if key.starts_with("home-cause-") || key == "home-elsewhere" {
                assert!(inside(hero, e.rect), "sidebar open at {scale}%: {key} {:?} outside hero {hero:?}", e.rect);
            }
        }
        assert!(page.overflows().is_empty(), "sidebar open at {scale}%: {:?}", page.overflows());
    }
}

#[test]
fn inbox_toolbar_and_search_hint_fit_with_large_text() {
    for scene in ["inbox", "inbox-mine", "inbox-active", "inbox-completed", "inbox-search"] {
        for scale in [100, 110, 125] {
            let page = scene_at_scale(scene, SMALL, scale);
            let root = page.get("kit-root").unwrap().rect;
            for key in ["inbox-tabs", "pr-search", "inbox-head"] {
                let e = page.get(key).unwrap_or_else(|| panic!("{scene} {scale}%: no {key}"));
                assert!(inside(root, e.rect), "{scene} {scale}%: {key} {:?} outside window {root:?}", e.rect);
            }
            assert!(page.overflows().is_empty(), "{scene} {scale}%: {:?}", page.overflows());
        }
    }
}

#[test]
fn query_controls_and_count_are_visible_at_large_text() {
    for scene in ["query-results", "query-saved", "query-group"] {
        for scale in [80, 100, 110, 125] {
            let page = scene_at_scale(scene, (1440.0, 900.0), scale);
            let root = page.get("kit-root").unwrap().rect;
            let count = page.get("query-count").unwrap_or_else(|| panic!("{scene} {scale}%: no count"));
            assert!(inside(root, count.rect), "{scene} {scale}%: count {:?} outside window {root:?}", count.rect);
            assert!(page.overflows().is_empty(), "{scene} {scale}%: {:?}", page.overflows());
        }
    }
    for scale in [110, 125] {
        let page = scene_at_scale("query-results", SMALL, scale);
        let main = page.get("query-main").unwrap().rect;
        let mode = page.get("query-mode").unwrap();
        assert!(inside(main, mode.rect), "query mode {:?} outside {main:?}", mode.rect);
        let root = page.get("kit-root").unwrap().rect;
        assert!(inside(root, page.get("query-count").unwrap().rect));
        assert!(page.overflows().is_empty(), "{:?}", page.overflows());
    }
}

#[test]
fn accounts_and_add_account_fit_with_large_text() {
    for scale in [110, 125] {
        for scene in ["accounts", "accounts-expiring", "accounts-imported", "accounts-route"] {
            let page = scene_at_scale(scene, SMALL, scale);
            let list = page.get("accounts-list").unwrap().rect;
            for e in page.all() {
                if e.key.as_deref().is_some_and(|k| k.starts_with("drop-")) {
                    assert!(inside(list, e.rect), "{scene} {scale}%: drop button {:?} outside {list:?}", e.rect);
                }
            }
            assert!(page.overflows().is_empty(), "{scene} {scale}%: {:?}", page.overflows());
        }
        for scene in ["add-summary", "add-scopes"] {
            let page = scene_at_scale(scene, SMALL, scale);
            assert!(page.overflows().is_empty(), "{scene} {scale}%: {:?}", page.overflows());
            let root = page.get("kit-root").unwrap().rect;
            for e in page.all() {
                if e.role == "button" && e.key.as_deref().is_some_and(|k| k.starts_with("route-")) {
                    assert!(inside(root, e.rect), "{scene} {scale}%: route picker {:?} outside window", e.rect);
                }
            }
        }
    }
}

#[test]
fn review_actions_and_thread_buttons_fit_at_large_text() {
    let mut page = scene_at_scale("review-thread", (1280.0, 800.0), 100);
    assert!(page.overflows().is_empty(), "{:?}", page.overflows());
    assert!(!page.has("thread-pane"), "threads moved out of Files");
    let comments = page.get("pr-comments").unwrap().rect;
    let id = page.rt.state.threads.iter().find(|t| t.line.is_none()).unwrap().id;
    for key in ["overview-comment".to_owned(), format!("thread-status-{id}"), format!("thread-quick-{id}"), format!("reply-{id}")] {
        let e = page.get(&key).unwrap_or_else(|| panic!("no {key}"));
        assert!(inside(comments, e.rect), "{key} {:?} outside comments {comments:?}", e.rect);
    }
    for scale in [110, 125] {
        for scene in ["review", "review-draft", "review-panes-hidden", "review-new-push-file"] {
            let page = scene_at_scale(scene, SMALL, scale);
            let root = page.get("kit-root").unwrap().rect;
            for key in ["vote", "submit-review"] {
                let e = page.get(key).unwrap_or_else(|| panic!("{scene} {scale}%: no {key}"));
                assert!(inside(root, e.rect), "{scene} {scale}%: {key} {:?} outside window {root:?}", e.rect);
            }
            assert!(page.overflows().is_empty(), "{scene} {scale}%: {:?}", page.overflows());
        }
    }
    let _ = &mut page;
}

#[test]
fn a_vote_keeps_both_branches_visible() {
    let mut page = scene_at_scale("review", SMALL, 80);
    page.click("vote");
    page.click("vote1");
    let branch = page.get("pr-branches").expect("no branch line");
    let text = branch.text.clone().unwrap_or_default();
    let pr = page.rt.state.open_pr.as_ref().unwrap();
    assert!(text.contains(&pr.source_branch) && text.contains(&pr.target_branch), "{text}");
    let head = page.get("review-head").unwrap().rect;
    assert!(inside(head, branch.rect), "{:?} outside {head:?}", branch.rect);
    assert!(page.overflows().is_empty(), "{:?}", page.overflows());
    let vote = page.get("vote").unwrap();
    assert!(inside(head, vote.rect));
    assert!(page.overflows().is_empty(), "{:?}", page.overflows());
}

#[test]
fn sprint_header_keeps_every_control_inside_the_window() {
    for scale in [80, 100, 110, 125] {
        let page = scene_at_scale("sprint-selected", SMALL, scale);
        let head = page.get("sprint-head").unwrap().rect;
        for key in ["team-picker", "sprint-previous", "sprint-picker", "sprint-next", "sprint-status", "view-backlog", "view-taskboard"] {
            let e = page.get(key).unwrap_or_else(|| panic!("{scale}%: no {key}"));
            assert!(inside(head, e.rect), "{scale}%: {key} {:?} outside {head:?}", e.rect);
        }
        assert!(page.overflows().is_empty(), "{scale}%: {:?}", page.overflows());
    }
}

#[test]
fn project_switcher_and_pickers_have_keys_and_show_keyboard_focus() {
    let mut page = Page::scene("work", true);
    for e in page.all() {
        if e.focusable {
            assert!(e.key.is_some(), "focusable control has no key: {} {:?}", e.role, e.label);
        }
    }
    let mut found = false;
    for _ in 0..60 {
        page.press(Key::Tab, Mods::default());
        if let Some(e) = page.focused()
            && e.key.as_deref() == Some("project")
        {
            assert!(e.focus_visible, "project switcher has no focus indicator");
            assert_eq!(e.label.as_deref(), Some("Open a project in a tab"));
            found = true;
            break;
        }
    }
    assert!(found, "Tab never reached the project switcher");
    for scene in ["item", "create", "bulk"] {
        let page = Page::scene(scene, true);
        assert!(page.all().iter().filter(|e| e.focusable).all(|e| e.key.is_some()), "{scene} has a focusable control without a key");
    }
}

#[test]
fn sprint_and_query_put_focus_on_choose_project_or_their_content() {
    let mut page = Page::scene("work", true);
    page.cmd(Key::Command('4'));
    let f = page.focused().expect("nothing focused on sprint");
    assert_eq!(f.key.as_deref(), Some("choose-project-0"));
    assert!(f.focus_visible);
    page.press(Key::Text(" ".into()), Mods::default());
    assert_eq!(page.rt.state.screen, Screen::Sprint);
    assert!(page.rt.state.project.is_some());
    assert_eq!(page.focused().map(|e| e.key), Some(Some("table".into())));

    let mut page = Page::scene("work", true);
    page.cmd(Key::Command('5'));
    let f = page.focused().expect("nothing focused on query");
    assert_eq!(f.key.as_deref(), Some("choose-project-0"));
    assert!(f.focus_visible);

    let mut page = Page::scene("project-work", true);
    page.cmd(Key::Command('3'));
    page.cmd(Key::Command('5'));
    let f = page.focused().expect("nothing focused on query with a project");
    assert_ne!(f.key.as_deref(), Some("account"));
    assert!(
        f.key.as_deref() == Some("query-run") || f.key.as_deref() == Some("query-search") || f.key.as_deref() == Some("table"),
        "{:?} {:?}",
        f.key,
        f.path
    );

    let mut page = Page::scene("project-work", true);
    page.cmd(Key::Command('3'));
    page.cmd(Key::Command('4'));
    let f = page.focused().expect("nothing focused on sprint with a project");
    assert_ne!(f.key.as_deref(), Some("account"));
    assert!(page.rt.state.screen == Screen::Sprint);
}

#[test]
fn wide_windows_use_the_room_and_empty_item_sections_are_compact() {
    let page = Page::scene_at("item", true, (1710.0, 1112.0));
    let main = page.all().into_iter().find(|e| e.key.as_deref().is_some_and(|k| k.starts_with("item-main-"))).unwrap();
    let inside_main = main.rect[2] - 32.0;
    let reading = page.get("description").unwrap().rect;
    assert!((reading[2] - inside_main).abs() <= 1.0, "item reading text leaves space unused: {reading:?} inside {:?}", main.rect);
    let history = page.get("item-history").unwrap().rect;
    assert!((history[2] - inside_main).abs() <= 1.0, "item history leaves space unused: {history:?} inside {:?}", main.rect);
    assert!(page.get("item-files").unwrap().rect[3] <= 36.0, "empty files section is tall: {:?}", page.get("item-files").unwrap().rect);

    let page = Page::scene_at("pr-overview", true, (1710.0, 1112.0));
    let pane = page.get("pr-overview").unwrap().rect;
    let main = page.get("pr-main").unwrap().rect;
    let overview = page.get("pr-description").unwrap().rect;
    assert!((overview[2] - main[2]).abs() <= 1.0, "PR overview text leaves space unused: {overview:?} inside {main:?}");
    let sidebar = page.get("pr-sidebar").unwrap().rect;
    assert!(sidebar[2] >= 200.0 && sidebar[2] <= 260.0, "reviewer sidebar is not slim: {sidebar:?}");
    let reviewers = page.get("pr-reviewers").unwrap().rect;
    assert!((reviewers[2] - sidebar[2]).abs() <= 1.0, "reviewers do not fill the sidebar: {reviewers:?} inside {sidebar:?}");
    assert!(main[0] + main[2] <= sidebar[0], "main text runs under the reviewer sidebar: {main:?} {sidebar:?}");
    assert!(inside(pane, sidebar), "reviewer sidebar leaves the overview: {sidebar:?} inside {pane:?}");

    let mut page = Page::scene("item", true);
    page.rt.update(|s, _| {
        let i = s.selected_index().unwrap();
        s.items[i].description_html = String::new();
        s.items[i].acceptance_html = String::new();
        s.draft = Some(Draft::new(&s.items[i]));
    });
    page.settle();
    assert!(page.get("description").unwrap().rect[3] < 80.0, "{:?}", page.get("description").unwrap().rect);
    assert!(page.get("criteria").unwrap().rect[3] < 80.0, "{:?}", page.get("criteria").unwrap().rect);

    let mut live = Page::new(
        || {
            let mut app = App::empty(Mode::Live);
            app.receive(demo::snapshot());
            app.screen = Screen::Work;
            app
        },
        true,
    );
    live.rt.update(|s, _| {
        s.items[5].description_html = "<div><br></div>".into();
        s.items[5].acceptance_html = String::new();
        s.open_item(5);
    });
    live.settle();
    assert!(live.under("description").contains("No text."));
    assert!(live.get("description").unwrap().rect[3] <= 30.0, "{:?}", live.get("description").unwrap().rect);
}

#[test]
fn home_fresh_count_never_overlaps_the_wrapped_chips() {
    for scale in [80, 100, 110, 125] {
        for scene in ["home", "home-project", "home-empty"] {
            let page = scene_at_scale(scene, SMALL, scale);
            let Some(fresh) = page.get("home-fresh") else { continue };
            let bottom = fresh.rect[1] + fresh.rect[3];
            for e in page.all() {
                let key = e.key.as_deref().unwrap_or_default();
                if key.starts_with("home-cause-") || key == "home-elsewhere" {
                    assert!(bottom <= e.rect[1] + 0.5, "{scene} {scale}%: fresh {fresh:?} overlaps {key} {:?}", e.rect);
                }
            }
        }
    }
}

#[test]
fn inbox_keeps_the_updated_column_visible_and_preserves_the_search_hint() {
    let page = scene_at_scale("inbox", SMALL, 100);
    assert!(
        page.get("inbox-bar").unwrap().rect[3] <= 56.0,
        "100% toolbar should stay on one row: {:?}",
        page.get("inbox-bar").unwrap().rect
    );
    assert!(page.get("pr-search").unwrap().rect[2] >= 200.0, "search gets too little room: {:?}", page.get("pr-search").unwrap().rect);
    for scale in [110, 125] {
        for scene in ["inbox", "inbox-mine", "inbox-active", "inbox-completed"] {
            let page = scene_at_scale(scene, SMALL, scale);
            let root = page.get("kit-root").unwrap().rect;
            let updated = page.get("updated").unwrap_or_else(|| panic!("{scene} {scale}%: no updated"));
            assert!(inside(root, updated.rect), "{scene} {scale}%: updated {:?} outside {root:?}", updated.rect);
            let bar = page.get("inbox-bar").unwrap();
            assert!(inside(root, bar.rect), "{scene} {scale}%: bar {:?} outside {root:?}", bar.rect);
            assert!(page.overflows().is_empty(), "{scene} {scale}%: {:?}", page.overflows());
        }
    }
}

#[test]
fn query_collapses_after_a_run_and_footer_stays_inside() {
    let mut page = scene_at_scale("query-results", SMALL, 125);
    assert!(page.has("query-summary") && page.has("query-edit"), "a finished query should collapse to its summary");
    assert!(!page.has("clause-add"), "collapsed query still shows the whole clause editor");
    assert!(
        page.get("query-results").unwrap().rect[3] > 300.0,
        "results do not get the room: {:?}",
        page.get("query-results").unwrap().rect
    );
    let foot = page.get("query-foot").unwrap().rect;
    for key in ["query-count", "query-dropped"] {
        let e = page.get(key).unwrap_or_else(|| panic!("no {key}"));
        assert!(inside(foot, e.rect), "{key} {:?} outside footer {foot:?}", e.rect);
    }
    let account = page.get("account").expect("query footer has the account chip");
    assert!(inside(foot, account.rect), "account {:?} outside footer {foot:?}", account.rect);
    assert!(page.overflows().is_empty(), "{:?}", page.overflows());
    page.click("query-edit");
    assert!(page.has("clause-add"), "Edit query does not reopen the rows");
    assert!(!page.has("query-summary"));
    assert!(page.overflows().is_empty(), "{:?}", page.overflows());

    let wide = scene_at_scale("query-results", (1440.0, 900.0), 100);
    let account = wide.get("account").expect("wide query footer has the account chip");
    let foot = wide.get("query-foot").unwrap().rect;
    assert!(inside(foot, account.rect), "account {:?} outside footer {foot:?}", account.rect);
    assert!(wide.overflows().is_empty(), "{:?}", wide.overflows());
}

#[test]
fn review_header_keeps_title_branches_and_vote_at_100_percent() {
    for scale in [100, 110, 125] {
        for scene in ["review", "review-draft"] {
            let page = scene_at_scale(scene, SMALL, scale);
            let head = page.get("review-head").unwrap().rect;
            let title = page.get("pr-title").unwrap();
            assert!(inside(head, title.rect), "{scene} {scale}%: title {:?} outside head {head:?}", title.rect);
            assert!(title.rect[2] > 220.0, "{scene} {scale}%: title squeezed to {:?}", title.rect);
            let branches = page.get("pr-branches").unwrap();
            assert!(inside(head, branches.rect), "{scene} {scale}%: branches {:?} outside head {head:?}", branches.rect);
            assert!(branches.rect[2] > 220.0, "{scene} {scale}%: branches squeezed to {:?}", branches.rect);
            let vote = page.get("vote").unwrap();
            assert!(inside(head, vote.rect), "{scene} {scale}%: vote {:?} outside head {head:?}", vote.rect);
            let badge = page.get("pr-badge").unwrap_or_else(|| panic!("{scene} {scale}%: no status badge"));
            assert!(inside(head, badge.rect), "{scene} {scale}%: status badge {:?} outside head {head:?}", badge.rect);
            assert!(page.overflows().is_empty(), "{scene} {scale}%: {:?}", page.overflows());
        }
    }
}

#[test]
fn pull_request_status_and_auto_complete_controls_fit_the_smallest_window() {
    for scale in [100, 125] {
        for scene in ["pr-overview", "pr-draft-overview", "pr-auto-complete", "pr-completed", "pr-abandoned"] {
            let page = scene_at_scale(scene, SMALL, scale);
            for key in ["pr-badge", "pr-auto", "pr-auto-state"] {
                assert!(page.get(key).is_some(), "{scene} {scale}%: missing {key}");
            }
            assert!(page.overflows().is_empty(), "{scene} {scale}%: {:?}", page.overflows());
        }
    }
}

#[test]
fn work_table_keeps_org_and_state_visible_at_125_percent() {
    let page = scene_at_scale("work-selected", SMALL, 125);
    let list = page.get("work-list").unwrap().rect;
    for key in ["org", "id", "title", "state"] {
        let e = page.get(key).unwrap_or_else(|| panic!("work table dropped the {key} column"));
        assert!(inside(list, e.rect), "{key} {:?} outside list {list:?}", e.rect);
    }
    assert!(page.get("type").is_none() && page.get("changed").is_none(), "optional columns should drop first");
    assert!(page.overflows().is_empty(), "{:?}", page.overflows());
}

#[test]
fn accounts_headings_align_and_confirm_keeps_the_columns_steady() {
    let page = scene_at_scale("accounts-expiring", SMALL, 125);
    let list = page.get("accounts-list").unwrap().rect;
    let all = page.all();
    let heading = |name: &str| {
        all.iter()
            .find(|e| e.text.as_deref() == Some(name) && e.path.contains("/places/"))
            .map(|e| e.rect[0])
            .unwrap_or_else(|| panic!("no {name} heading"))
    };
    let work = page.get("route-work-river-demo/Lantern").unwrap();
    let code = page.get("route-code-river-demo/Lantern").unwrap();
    let project = all.iter().find(|e| e.text.as_deref() == Some("river-demo / Lantern")).expect("no project name");
    assert!((heading("Project") - project.rect[0]).abs() <= 1.0, "Project heading at {}, row at {}", heading("Project"), project.rect[0]);
    assert!(
        (heading("Work account") - work.rect[0]).abs() <= 1.0,
        "Work heading at {}, picker at {}",
        heading("Work account"),
        work.rect[0]
    );
    assert!(
        (heading("Code account") - code.rect[0]).abs() <= 1.0,
        "Code heading at {}, picker at {}",
        heading("Code account"),
        code.rect[0]
    );
    assert!(work.rect[2] >= 190.0 && code.rect[2] >= 190.0, "account pickers are too narrow: {:?} {:?}", work.rect, code.rect);
    let drops: Vec<_> = all.iter().filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("drop-"))).collect();
    assert_eq!(drops.len(), 3, "expected a remove button on every project row");
    let drop_x = drops[0].rect[0];
    for drop in &drops {
        assert!(inside(list, drop.rect), "drop {:?} outside {list:?}", drop.rect);
        assert!((drop.rect[0] - drop_x).abs() <= 0.5, "Remove buttons do not line up: {drop:?} vs {drop_x}");
    }
    let confirm = page.get("confirm-river-demo/Lantern").unwrap();
    assert!(code.rect[0] + code.rect[2] <= confirm.rect[0], "code picker runs into Confirm: {:?} {:?}", code.rect, confirm.rect);
    assert!(confirm.rect[0] + confirm.rect[2] <= drop_x, "Confirm runs into Remove: {:?} vs {drop_x}", confirm.rect);
    assert!(page.overflows().is_empty(), "{:?}", page.overflows());
}

#[test]
fn user_typed_project_names_keep_their_case() {
    let page = Page::scene("add-projects-unlisted", true);
    let add = page.get("flow-add-typed").expect("typed project button missing");
    let text = page.under("flow-add-typed");
    assert!(text.contains("Add Mead"), "typed project name changed case: {text:?} {:?}", add.label);

    let page = Page::scene("sprint-choose", true);
    let choice = page.under("choose-project-0");
    assert!(choice.contains("north-demo / Orchard"), "project chooser changed case: {choice:?}");
}

#[test]
fn inbox_active_shows_the_vote_column_only_where_it_fits() {
    for scale in [100, 110, 125] {
        for (size, wide) in [(SMALL, false), ((2400.0, 900.0), true)] {
            let mut page = scene_at_scale("inbox-active", size, scale);
            assert!(!page.has("vote"), "{scale}%: My vote is off until the user shows it");
            page.rt.update(|s, _| s.set_table_column(Screen::PrList, "vote", true));
            page.settle();
            assert_eq!(page.has("vote"), wide, "{scale}% at {size:?}");
            assert!(page.overflows().is_empty(), "{scale}%: {:?}", page.overflows());
        }
    }
}

#[test]
fn read_only_detail_headings_never_push_open_in_ado_out() {
    for scale in [90, 100, 110, 125] {
        for scene in ["work", "sprint", "query-group"] {
            let page = scene_at_scale(scene, SMALL, scale);
            assert!(page.overflows().is_empty(), "{scene} at {scale}%: {:?}", page.overflows());
            for e in page.all() {
                if e.key.as_deref().is_some_and(|k| k.starts_with("ado-")) {
                    let root = page.get("kit-root").unwrap().rect;
                    assert!(inside(root, e.rect), "{scene} {scale}%: {:?} outside window", e.rect);
                }
            }
        }
    }
    for scene in ["work", "sprint", "query-group"] {
        let page = scene_at_scale(scene, (1280.0, 800.0), 100);
        assert!(page.overflows().is_empty(), "{scene} at 1280x800: {:?}", page.overflows());
    }
}

#[test]
fn expanded_sidebar_keeps_inbox_and_query_toolbars_inside_the_window() {
    for scene in ["inbox", "inbox-active", "inbox-completed", "item", "work", "sprint", "query-results", "query-text", "query-group"] {
        let page = scene_at_scale(scene, SMALL, 125);
        let root = page.get("kit-root").unwrap().rect;
        for key in ["pr-search", "query-mode", "query-columns", "mode-text", "more-actions", "review-changes", "open-item"] {
            if let Some(e) = page.get(key) {
                assert!(inside(root, e.rect), "{scene} with sidebar: {key} {:?} outside {root:?}", e.rect);
            }
        }
        if let Some(detail) = page.get("detail") {
            for key in ["more-actions", "review-changes", "open-item"] {
                if let Some(e) = page.get(key) {
                    assert!(inside(detail.rect, e.rect), "{scene} with sidebar: {key} {:?} outside detail {:?}", e.rect, detail.rect);
                }
            }
        }
        for key in ["file-attach", "file-paste"] {
            if let Some(e) = page.get(key) {
                assert!(
                    e.rect[0] + e.rect[2] <= root[0] + root[2] + 0.5,
                    "{scene} with sidebar: {key} {:?} runs past the window {root:?}",
                    e.rect
                );
            }
        }
        assert!(page.overflows().is_empty(), "{scene} with sidebar at 125%: {:?}", page.overflows());
    }
}

#[test]
fn query_summary_names_the_conditions_and_survives_a_rerun() {
    let page = scene_at_scale("query-group", SMALL, 125);
    let summary = page.under("query-summary");
    assert!(summary.contains("Tags contains urgent"), "summary hides values: {summary:?}");
    assert!(summary.contains("or Priority is 1"), "summary hides OR: {summary:?}");
    assert!(page.overflows().is_empty(), "{:?}", page.overflows());

    let mut page = scene_at_scale("query-results", SMALL, 125);
    page.rt.update(|s, _| s.queries.running = true);
    page.settle();
    assert!(page.has("query-summary") && !page.has("clause-add"), "the full editor flashed back during a re-run");
    assert!(page.overflows().is_empty(), "{:?}", page.overflows());
}

#[test]
fn missing_plan_cells_shorten_only_when_the_column_is_narrow() {
    let wide = scene_at_scale("work-missing", SMALL, 80);
    assert!(wide.says("Remaining, Estimate, Start, Finish"), "wide missing column hides the field names");
    let narrow = scene_at_scale("work-missing", SMALL, 125);
    let cells: Vec<_> =
        narrow.all().into_iter().filter(|e| e.text.as_deref().is_some_and(|t| t.ends_with(" gaps") || t.ends_with(" gap"))).collect();
    assert!(!cells.is_empty(), "short missing column has no gap summary");
    assert!(
        cells.iter().all(|e| e.label.as_deref().is_some_and(|l| l.starts_with("Missing "))),
        "short missing cell has no full gap label"
    );
    assert!(narrow.overflows().is_empty(), "{:?}", narrow.overflows());
}

#[test]
fn missing_plan_at_125_percent_keeps_org_state_and_the_missing_column() {
    let page = scene_at_scale("work-missing", SMALL, 125);
    let list = page.get("work-list").unwrap().rect;
    for key in ["org", "id", "title", "state", "missing"] {
        let e = page.get(key).unwrap_or_else(|| panic!("missing-plan table dropped {key}"));
        assert!(inside(list, e.rect), "{key} {:?} outside list {list:?}", e.rect);
    }
    assert!(page.all().iter().filter_map(|e| e.text.as_deref()).any(|t| t.ends_with(" gaps") || t.ends_with(" gap")));
    assert!(page.overflows().is_empty(), "{:?}", page.overflows());
}

#[test]
fn enter_presses_the_focused_button() {
    let mut page = Page::scene("work", true);
    page.cmd(Key::Command('4'));
    let f = page.focused().expect("nothing focused on arrival");
    assert_eq!(f.key.as_deref(), Some("choose-project-0"));
    page.press(Key::Enter, Mods::default());
    assert!(page.rt.state.project.is_some(), "Enter did not choose the focused project");

    let mut page = scene_at_scale("query-results", SMALL, 125);
    page.rt.update(|_, tx| tx.focus("query-edit", true));
    page.settle();
    assert_eq!(page.focused().and_then(|e| e.key), Some("query-edit".to_owned()));
    page.press(Key::Enter, Mods::default());
    assert!(page.has("clause-add"), "Enter did not open Edit query");
    assert!(page.overflows().is_empty(), "{:?}", page.overflows());
}

#[test]
fn clickable_controls_show_a_pointer_cursor() {
    let mut page = Page::scene("item", true);
    for key in ["item-back", "more-actions"] {
        let r = page.get(key).unwrap_or_else(|| panic!("no {key}")).rect;
        page.rt.pointer_move(r[0] + r[2] * 0.5, r[1] + r[3] * 0.5);
        assert_eq!(page.rt.cursor(), rune::Cursor::Pointer, "{key}");
    }
}

#[test]
fn open_in_ado_and_item_position_controls_are_gone() {
    for scene in ["item", "work", "sprint", "query-results", "review", "review-thread"] {
        let page = Page::scene(scene, true);
        assert!(!page.says("Open in ADO"), "{scene} still shows Open in ADO");
        for e in page.all() {
            let key = e.key.as_deref().unwrap_or_default();
            assert!(!key.starts_with("ado-"), "{scene} still has {key}");
            assert!(!matches!(key, "item-place" | "item-previous" | "item-next"), "{scene} still has {key}");
        }
        let foot = page.all().into_iter().find(|e| e.key.as_deref().is_some_and(|k| k.ends_with("-foot") || k == "draft-bar"));
        if let Some(foot) = foot {
            let account = page.get("account").unwrap_or_else(|| panic!("{scene}: no bottom account chip"));
            assert!(inside(foot.rect, account.rect), "{scene}: account {:?} is not in bottom bar {:?}", account.rect, foot.rect);
        }
    }
}

#[test]
fn item_meta_keeps_changed_at_the_right_and_users_have_avatars() {
    let page = Page::scene("item", true);
    let heading = page.get("item-heading").unwrap().rect;
    let changed = page.all().into_iter().find(|e| e.text.as_deref().is_some_and(|t| t.starts_with("Changed "))).expect("no changed line");
    assert!(
        changed.rect[0] + changed.rect[2] >= heading[0] + heading[2] - 17.0,
        "changed line is not at the right edge: {:?} in {:?}",
        changed.rect,
        heading
    );
    let initials: Vec<_> = page.all().into_iter().filter_map(|e| e.text).filter(|t| t == "SS" || t == "KE" || t == "AD").collect();
    assert!(!initials.is_empty(), "item screen shows no user avatars");
}
