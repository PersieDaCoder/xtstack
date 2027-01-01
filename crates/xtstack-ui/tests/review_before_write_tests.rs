mod support;

use std::time::Duration;

use std::sync::{Arc, Mutex};

use rune::{Key, Mods, TextEdit};
use support::Page;
use xtstack_core::model::{Hours, ItemRef, LinkTarget, Vote};
use xtstack_kit::base::diff::DiffMode;
use xtstack_ui::app::{ALL_PROJECTS, App, Facet, Mode, Screen, Submit, item_url, parse_target};
use xtstack_ui::demo;

fn live() -> App {
    let mut app = App::empty(Mode::Live);
    app.screen = Screen::Work;
    app.receive(demo::snapshot());
    app
}

#[test]
fn delete_needs_the_typed_id() {
    let mut page = Page::scene("work-selected", true);
    let index = page.rt.state.selected_index().unwrap();
    let id = page.rt.state.items[index].id.to_string();
    let before = page.rt.state.visible.len();
    page.click("delete-item");
    let dialog = page.under("delete-dialog");
    let item = &page.rt.state.items[index];
    for part in [item.org.as_str(), item.account.as_str(), item.kind.as_str(), item.title.as_str(), id.as_str(), "Recycle Bin"] {
        assert!(dialog.contains(part), "the dialog does not show {part}: {dialog}");
    }
    assert!(page.disabled("delete-confirm"));
    page.typed("999");
    assert!(page.disabled("delete-confirm"));
    page.press(Key::Enter, Mods::default());
    page.cmd(Key::Enter);
    let _ = page.rt.try_click("delete-confirm");
    page.settle();
    assert_eq!(page.rt.state.visible.len(), before);
    assert!(page.rt.state.delete.is_some());
    for _ in 0..3 {
        page.press(Key::Backspace, Mods::default());
    }
    page.typed(&id);
    assert!(!page.disabled("delete-confirm") && page.under("delete-confirm").contains(&format!("Delete {id}")));
    page.press(Key::Enter, Mods::default());
    assert_eq!(page.rt.state.visible.len(), before, "plain Enter must not delete");
    page.click("delete-confirm");
    assert_eq!(page.rt.state.visible.len(), before - 1);
    assert!(page.under("notice").contains("nothing was sent"));
}

#[test]
fn a_write_needs_the_review_step() {
    let mut page = Page::scene("work-selected", true);
    let index = page.rt.state.selected_index().unwrap();
    let before = page.rt.state.items[index].clone();
    assert!(page.disabled("review-changes"));
    page.click("state-menu");
    page.click("state-New");
    page.click("edit-remaining");
    page.cmd(Key::Command('a'));
    page.typed("6");
    assert_eq!(page.rt.state.items[index], before);
    page.click("review-changes");
    assert_eq!(page.rt.state.items[index], before);
    let dialog = page.under("review-dialog");
    assert!(dialog.contains(&format!("Writing as {} to {}", before.account, before.org)), "{dialog}");
    assert_eq!(page.under("change-state"), "State\nActive\nNew\n\u{d7}");
    assert_eq!(page.under("change-remaining"), format!("Remaining\n{}\n6\n\u{d7}", before.remaining_work.unwrap()));
    page.click("review-cancel");
    assert_eq!(page.rt.state.items[index], before);
    page.cmd(Key::Enter);
    assert!(page.has("review-dialog"));
    page.cmd(Key::Enter);
    assert!(!page.has("review-dialog"));
    let after = &page.rt.state.items[index];
    assert_eq!((after.state.as_str(), after.remaining_work, after.rev), ("New", Hours::parse("6"), before.rev + 1));
    assert!(page.under("notice").contains("nothing was sent"));
}

#[test]
fn an_old_review_must_be_built_again() {
    let mut page = Page::scene("work-edited", true);
    let index = page.rt.state.selected_index().unwrap();
    let before = page.rt.state.items[index].clone();
    page.click("review-changes");
    page.rt.update(|s, _| s.skew = Duration::from_secs(15 * 60 + 1));
    page.settle();
    assert!(page.has("expired") && !page.has("review-confirm"));
    page.cmd(Key::Enter);
    assert_eq!(page.rt.state.items[index], before);
    page.click("review-rebuild");
    assert!(page.has("review-confirm"));
}

#[test]
fn a_stale_update_writes_nothing_and_keeps_the_draft() {
    let mut page = Page::scene("review-conflict", true);
    let index = page.rt.state.selected_index().unwrap();
    let rev = page.rt.state.items[index].rev;
    assert!(page.under("conflict").contains(&format!("rev {}", rev + 1)));
    assert!(page.under("change-remaining").contains("9") && page.under("change-remaining").contains("6"));
    assert_eq!(page.rt.state.draft.as_ref().unwrap().remaining.text, "6");
    page.cmd(Key::Enter);
    assert_eq!(page.rt.state.items[index].rev, rev);
    page.click("review-rebase");
    assert_eq!(page.rt.state.items[index].rev, rev + 1);
    assert_eq!(page.under("change-remaining"), "Remaining\n9\n6\n\u{d7}");
    assert!(page.has("review-confirm"));
}

#[test]
fn a_description_with_a_table_is_read_only() {
    let page = Page::scene("work-table-text", true);
    let text = page.under("description");
    assert!(text.contains("Part read-only") && text.contains("Own rows only"), "{text}");
    assert!(!page.has("ado-description") && page.under("description-locked-1").contains("Own rows only"));
    let page = Page::scene("work-formatted-text", true);
    assert!(page.has("description-edit") && !page.has("ado-description"));
    let page = Page::scene("work-selected", true);
    assert!(!page.has("ado-description") && page.has("description-edit"));
}

#[test]
fn a_locked_part_goes_back_byte_for_byte() {
    let mut page = Page::scene("work-table-text", true);
    let index = page.rt.state.selected_index().unwrap();
    let old = page.rt.state.items[index].description_html.clone();
    let table = &old[old.find("<table").unwrap()..old.find("</table>").unwrap() + 8];
    page.click("description-edit");
    page.cmd(Key::Command('a'));
    page.typed("New words");
    let new = page.rt.state.draft.as_ref().unwrap().description.html();
    assert!(new.contains("New words") && new.contains(table) && !new.contains("Staff need this"), "{new}");
    assert_eq!(page.rt.state.pending().len(), 1);
}

#[test]
fn an_id_in_several_orgs_shows_every_match() {
    let mut page = Page::demo();
    page.press(Key::Text("/".into()), Mods::default());
    page.typed("1234");
    let orgs: Vec<&str> = page.rt.state.visible.iter().map(|&i| page.rt.state.items[i].org.as_str()).collect();
    assert_eq!(orgs, ["north-demo", "river-demo", "summit-demo"]);
    assert_eq!(page.rt.state.selected, None);
    page.rt.update(|s, _| {
        s.search = TextEdit::new("https://dev.azure.com/river-demo/Lantern/_workitems/edit/1234");
        s.refilter();
    });
    assert_eq!(page.rt.state.visible.len(), 1);
}

#[test]
fn filter_chips_narrow_the_list() {
    let mut page = Page::demo();
    page.click("task-filter");
    assert!(page.has("filter-panel"));
    page.click("filter-org");
    page.click("choice1");
    page.press(Key::Escape, Mods::default());
    assert!(page.rt.state.open_menu.is_none() && page.rt.state.visible.iter().all(|&i| page.rt.state.items[i].org == "river-demo"));
    let state_value = page.rt.state.choices(xtstack_ui::app::Facet::State)[0].clone();
    page.click("filter-state");
    page.click("choice0");
    page.press(Key::Escape, Mods::default());
    let state = &page.rt.state;
    assert!(!state.visible.is_empty() && state.visible.iter().all(|&i| state.items[i].state == state_value));
    page.click("clear-filters");
    assert_eq!(page.rt.state.visible.len(), demo::ITEM_COUNT);
}

#[test]
fn the_table_builds_only_visible_rows() {
    let page = Page::demo();
    assert_eq!(page.rt.state.visible.len(), 10_000);
    assert!(page.all().len() < 1500, "{} elements", page.all().len());
}

#[test]
fn split_and_unified_switch_from_the_control() {
    let mut page = Page::scene("review", true);
    assert_eq!(page.rt.state.diff.files().len(), demo::FILE_COUNT);
    assert_eq!(page.rt.state.diff.mode(), DiffMode::Unified);
    page.click("mode-split");
    assert_eq!(page.rt.state.diff.mode(), DiffMode::Split);
    page.click("mode-unified");
    assert_eq!(page.rt.state.diff.mode(), DiffMode::Unified);
}

#[test]
fn a_comment_goes_into_the_local_draft_by_keyboard() {
    let mut page = Page::scene("inbox", true);
    let row = page.rt.state.pr_key(page.rt.state.pr_visible[0]);
    page.click(&row);
    page.press(Key::Enter, Mods::default());
    assert_eq!(page.rt.state.screen, Screen::PrReview);
    assert!(page.disabled("submit-review"));
    page.click("page-files");
    let mut tries = 0;
    while page.rt.state.compose.is_none() && tries < 60 {
        page.press(Key::Tab, Mods::default());
        page.press(Key::Down, Mods::default());
        if page.all().iter().any(|e| e.focused && e.path.contains("diff-pane")) {
            page.press(Key::Enter, Mods::default());
        }
        tries += 1;
    }
    assert!(page.rt.state.compose.is_some(), "Enter on a diff line opened no composer");
    page.typed("Check this");
    page.cmd(Key::Enter);
    let drafts = &page.rt.state.drafts;
    assert_eq!(drafts.len(), 1);
    assert_eq!(drafts[0].body, "Check this");
    assert!(drafts[0].line.is_some() && !drafts[0].path.is_empty());
    assert!(page.under("draft-summary").starts_with("1 draft comment"));
    assert_eq!(page.rt.state.pulls.page, xtstack_ui::app::PrPage::Overview);
    assert!(page.under("pr-comments").contains("Check this"));
}

#[test]
fn submit_names_the_account_and_sends_nothing() {
    let mut page = Page::scene("review-draft", true);
    page.click("vote");
    page.click("vote3");
    assert_eq!(page.rt.state.vote, Vote::Waiting);
    page.cmd(Key::Enter);
    let text = page.under("submit-dialog");
    let org = page.rt.state.open_pr.as_ref().unwrap().org.clone();
    assert!(text.contains(&format!("Writing as robin.demo@example.com to {org}")), "{text}");
    assert!(text.contains("No vote to Waiting for author") && text.contains("DEMO: is this limit right?"), "{text}");
    assert_eq!(page.rt.state.drafts.len(), 2);
    page.click("submit-confirm");
    assert!(page.rt.state.drafts.is_empty());
    assert!(page.under("notice").contains("nothing was sent"));
}

#[test]
fn a_new_push_stops_the_submit_and_keeps_the_draft() {
    let mut page = Page::scene("submit-new-push", true);
    assert!(matches!(page.rt.state.submit, Some(Submit::NewPush(_))));
    assert_eq!(page.rt.state.drafts.len(), 2);
    assert!(page.has("new-push") && !page.has("submit-confirm"));
    page.cmd(Key::Enter);
    assert_eq!(page.rt.state.drafts.len(), 2);
    page.click("submit-cancel");
    assert_eq!(page.rt.state.drafts.len(), 2);
}

#[test]
fn comments_show_in_the_overview_and_a_reply_joins_the_draft() {
    let mut page = Page::scene("review", true);
    assert!(!page.has("thread-pane"));
    page.click("page-overview");
    assert!(page.has("thread-1") && page.under("thread-1").contains("I will move it"));
    page.click("reply-1");
    page.typed("Thanks");
    page.rt.update(|_, tx| tx.scroll_into_view("compose-add".to_owned()));
    page.settle();
    page.click("compose-add");
    assert_eq!(page.rt.state.drafts.len(), 1);
    assert!(page.under("thread-1").contains("Thanks"));
}

#[test]
fn several_errors_keep_the_row_count_in_view_and_open_as_a_list() {
    let mut page = Page::scene("work-errors", true);
    let bar = page.get("sync").unwrap();
    for e in page.all().into_iter().filter(|e| e.path.starts_with(&bar.path)) {
        assert!(e.rect[0] + e.rect[2] <= bar.rect[0] + bar.rect[2] + 0.5, "{} {:?}", e.path, e.rect);
    }
    assert!(page.under("sync").contains("10000 of 10000"));
    page.click("sync-errors");
    assert!(page.has("error-2") && !page.has("error-3") && page.under("errors-body").contains("no Code scope"));
    page.cmd(Key::Enter);
    page.press(Key::Escape, Mods::default());
    assert!(!page.rt.state.show_errors && page.rt.state.review.is_none());
}

#[test]
fn a_partly_loaded_pull_request_says_so() {
    let page = Page::scene("review-partial", true);
    assert!(page.under("files-view").contains("2 binary files are not shown"));
    assert!(!page.disabled("mark-read"));
}

#[test]
fn a_file_can_be_marked_read_and_the_tree_opens_files() {
    let mut page = Page::scene("review", true);
    page.click("mark-read");
    assert_eq!(page.rt.state.reviewed.len(), 1);
    assert!(page.under("read-count").starts_with("1 of 300"));
    let path = page.rt.state.diff.files()[2].path().to_owned();
    page.click(&path);
    assert_eq!(page.rt.state.diff.visible_file(), 2);
}

#[test]
fn inbox_tabs_hold_different_pull_requests() {
    let mut page = Page::scene("inbox", true);
    let mine = page.rt.state.pr_visible.clone();
    assert!(
        !mine.is_empty()
            && mine.iter().all(|&i| page.rt.state.prs[i].status == xtstack_core::model::PrStatus::Active
                && page.rt.state.holds_mine(&page.rt.state.prs[i]))
    );
    page.click("tab-active");
    let active = page.rt.state.pr_visible.clone();
    assert!(active.len() > mine.len() && active.iter().all(|&i| page.rt.state.prs[i].status == xtstack_core::model::PrStatus::Active));
    page.click("tab-completed");
    assert!(!page.rt.state.pr_visible.is_empty());
    assert!(page.rt.state.pr_visible.iter().all(|&i| page.rt.state.prs[i].status == xtstack_core::model::PrStatus::Completed));
    assert!(page.rt.state.pr_visible.iter().all(|i| !active.contains(i)));
}

#[test]
fn keys_switch_screens_and_find() {
    let mut page = Page::demo();
    page.cmd(Key::Command('3'));
    assert_eq!(page.rt.state.screen, Screen::PrList);
    page.cmd(Key::Command('2'));
    assert_eq!(page.rt.state.screen, Screen::Work);
    page.press(Key::Text("/".into()), Mods::default());
    page.typed("room picker");
    assert!(page.rt.state.visible.len() < 10_000 && !page.rt.state.visible.is_empty());
}

#[test]
fn the_list_and_dialogs_work_from_the_keyboard() {
    let mut page = Page::demo();
    page.rt.update(|s, tx| {
        s.select_item(0);
        s.focus_screen(tx);
    });
    page.settle();
    page.press(Key::Down, Mods::default());
    assert_eq!(page.rt.state.selected_index(), Some(1));
    page.click("delete-item");
    page.press(Key::Escape, Mods::default());
    assert!(page.rt.state.delete.is_none());
}

#[test]
fn live_mode_cannot_write() {
    let mut page = Page::new(live, true);
    page.rt.update(|s, _| {
        let index = s.visible[0];
        s.select_item(index);
        s.draft.as_mut().unwrap().state = "Changed".into();
    });
    page.settle();
    assert!(page.disabled("review-changes") && page.disabled("delete-item"));
    page.cmd(Key::Enter);
    page.rt.update(|s, _| {
        s.open_review();
        s.open_delete();
        s.confirm_review();
        s.confirm_delete();
        s.open_submit();
        s.confirm_submit();
    });
    let state = &page.rt.state;
    assert!(state.review.is_none() && state.delete.is_none() && state.submit.is_none() && state.deleted.is_empty());
    assert!(!page.has("edit-title") && !page.has("description-edit"));
}

#[test]
fn links_go_to_azure_devops_only() {
    let mut item = demo::work_items().remove(0);
    item.org = "evil.example/?".into();
    item.project = "A B".into();
    assert_eq!(item_url(&item), format!("https://dev.azure.com/evil.example%2F%3F/A%20B/_workitems/edit/{}", item.id));
    assert_eq!(parse_target("https://example.com/river-demo/_workitems/edit/5"), None);
}

#[test]
fn demo_data_is_fixed() {
    let (a, b) = (demo::snapshot(), demo::snapshot());
    assert_eq!(a, b);
    assert_eq!(a.work_items.len(), demo::ITEM_COUNT);
    assert!(a.work_items.iter().all(|w| w.org.ends_with("-demo") && w.description_html.contains("DEMO")));
    assert!(!Page::demo().has("mode"));
}

#[test]
fn the_project_switcher_filters_by_keyboard_and_keeps_across_screens() {
    let mut page = Page::demo();
    page.cmd(Key::Command('p'));
    let menu = page.under("project-content");
    for part in [
        "All projects",
        "north-demo / Orchard",
        "river-demo / Lantern",
        "summit-demo / Compass",
        "alex.demo@example.com, robin.demo@example.com",
    ] {
        assert!(menu.contains(part), "the menu does not show {part}: {menu}");
    }
    page.typed("lant");
    assert!(!page.under("project-content").contains("Orchard"));
    page.press(Key::Enter, Mods::default());
    let state = &page.rt.state;
    assert_eq!(state.current_project().map(|p| p.id()).as_deref(), Some("river-demo/Lantern"));
    assert!(state.visible.len() == 3333 && state.visible.iter().all(|&i| state.items[i].org == "river-demo"));
    assert!(page.under("sync").contains("3333 of 3333") && page.under("top").contains("river-demo / Lantern"));
    page.cmd(Key::Command('3'));
    let state = &page.rt.state;
    assert!(!state.pr_visible.is_empty() && state.pr_visible.iter().all(|&i| state.prs[i].org == "river-demo"));
    assert!(page.under("top").contains("river-demo / Lantern"));
    page.cmd(Key::Command('p'));
    page.press(Key::Escape, Mods::default());
    assert!(!page.rt.state.switcher.is_open() && page.rt.state.project.is_some());
    page.cmd(Key::Command('p'));
    page.typed("all proj");
    page.press(Key::Enter, Mods::default());
    assert_eq!((page.rt.state.project, page.rt.state.visible.len()), (None, demo::ITEM_COUNT));
}

#[test]
fn a_project_switch_drops_what_does_not_fit_and_keeps_the_draft() {
    let mut page = Page::scene("work-edited", true);
    let index = page.rt.state.selected_index().unwrap();
    page.rt.update(|s, _| {
        s.set_filter(Facet::Org, Some("summit-demo".into()));
        s.choose_project("river-demo/Lantern");
    });
    page.settle();
    let state = &page.rt.state;
    assert!(state.selected.is_none() && state.filters.is_empty() && !state.visible.is_empty());
    page.rt.update(|s, _| {
        s.choose_project(ALL_PROJECTS);
        s.select_item(index);
    });
    assert_eq!(page.rt.state.pending().len(), 3);
}

#[test]
fn a_project_without_a_match_offers_all_projects() {
    let mut page = Page::scene("project-empty", true);
    page.click("all-projects");
    assert!(page.rt.state.project.is_none());
}

#[test]
fn enter_opens_the_item_screen_and_escape_returns_to_the_same_row() {
    let mut page = Page::demo();
    page.rt.update(|s, tx| {
        s.select_item(0);
        s.focus_screen(tx);
    });
    page.settle();
    for _ in 0..60 {
        page.press(Key::Down, Mods::default());
    }
    page.press(Key::Enter, Mods::default());
    assert_eq!((page.rt.state.screen, page.rt.state.selected_index()), (Screen::Item, Some(60)));
    assert!(!page.has("item-place") && !page.has("item-previous") && !page.has("item-next"));
    page.press(Key::Text("j".into()), Mods::default());
    page.press(Key::Text("j".into()), Mods::default());
    page.press(Key::Text("k".into()), Mods::default());
    assert_eq!(page.rt.state.selected_index(), Some(61));
    page.press(Key::Escape, Mods::default());
    assert_eq!((page.rt.state.screen, page.rt.state.selected_index()), (Screen::Work, Some(61)));
    let (row, list) = (page.get(&page.rt.state.item_key(61)).expect("the row is not on screen").rect, page.get("work-list").unwrap().rect);
    assert!(row[1] > list[1] && row[1] + row[3] < list[1] + list[3], "{row:?} {list:?}");
    page.press(Key::Down, Mods::default());
    assert_eq!(page.rt.state.selected_index(), Some(62), "the list has no keyboard focus");
}

#[test]
fn a_single_click_and_the_open_button_open_the_item_screen() {
    let mut page = Page::demo();
    let key = page.rt.state.item_key(3);
    page.click(&key);
    assert_eq!((page.rt.state.screen, page.rt.state.selected_index()), (Screen::Item, Some(3)));
    page.click("item-back");
    assert_eq!(page.rt.state.screen, Screen::Work);
    page.click("open-item");
    assert_eq!(page.rt.state.screen, Screen::Item);
}

#[test]
fn the_item_screen_shows_the_family_links_comments_and_history() {
    let page = Page::scene("item", true);
    let index = page.rt.state.selected_index().unwrap();
    let (item, detail) = (&page.rt.state.items[index], &page.rt.state.details[&page.rt.state.item_key(index)]);
    assert!(page.under("item-heading").contains(&item.title) && page.under("item-heading").contains("Active"));
    assert!(!detail.children.is_empty() && page.under("item-children").contains(&detail.children[0].title));
    assert!(page.under("item-links").contains("Pull Request") && page.under("item-comments").contains("DEMO comment"));
    assert!(page.under("item-history").contains("State: New \u{2192} Active"));
    let main = page.all().into_iter().find(|e| e.key.as_deref().is_some_and(|k| k.starts_with("item-main-"))).unwrap();
    let reading = page.get("description").unwrap().rect;
    assert!((reading[2] - (main.rect[2] - 32.0)).abs() <= 1.0, "item reading text leaves space unused: {reading:?} inside {:?}", main.rect);
}

#[test]
fn parent_and_children_open_on_the_same_screen_and_lead_back() {
    let mut page = Page::scene("item", true);
    let start = page.rt.state.selected_index().unwrap();
    let child = page.rt.state.details[&page.rt.state.item_key(start)].children[0].clone();
    page.click("child-0");
    let state = &page.rt.state;
    assert_eq!((state.screen, state.items[state.selected_index().unwrap()].id), (Screen::Item, child.id));
    assert_eq!(state.details[state.selected.as_ref().unwrap()].parent.as_ref().map(|p| p.id), Some(state.items[start].id));
    page.click("parent");
    assert_eq!(page.rt.state.selected_index(), Some(start));
    page.cmd(Key::Command('['));
    assert_eq!(page.rt.state.items[page.rt.state.selected_index().unwrap()].id, child.id);
    page.press(Key::Escape, Mods::default());
    assert_eq!((page.rt.state.screen, page.rt.state.selected_index()), (Screen::Item, Some(start)));
    page.press(Key::Escape, Mods::default());
    assert_eq!((page.rt.state.screen, page.rt.state.selected_index()), (Screen::Work, Some(start)));
}

#[test]
fn review_and_typed_delete_work_on_the_item_screen() {
    let mut page = Page::scene("item-edited", true);
    let index = page.rt.state.selected_index().unwrap();
    let before = page.rt.state.items[index].clone();
    page.click("review-changes");
    assert!(page.under("review-dialog").contains("Writing as"));
    assert_eq!(page.rt.state.items[index], before);
    page.press(Key::Escape, Mods::default());
    assert!(page.rt.state.review.is_none() && page.rt.state.screen == Screen::Item);
    page.cmd(Key::Enter);
    page.cmd(Key::Enter);
    assert_eq!(page.rt.state.items[index].rev, before.rev + 1);
    assert_eq!(page.rt.state.screen, Screen::Item);
    page.click("more-actions");
    page.click("delete-item");
    assert!(page.disabled("delete-confirm"));
    page.typed(&before.id.to_string());
    page.click("delete-confirm");
    assert!(page.rt.state.deleted.contains(&page.rt.state.item_key(index)) && page.rt.state.screen == Screen::Work);
    assert!(page.under("notice").contains("nothing was sent"));
}

#[test]
fn a_pull_request_link_opens_the_review_and_work_returns_to_the_item() {
    let mut page = Page::scene("item", true);
    let index = page.rt.state.selected_index().unwrap();
    let at = page.rt.state.details[&page.rt.state.item_key(index)]
        .links
        .iter()
        .position(|l| matches!(l.target, LinkTarget::PullRequest { .. }))
        .unwrap();
    page.rt.update(|_, tx| tx.scroll_into_view(format!("link-{at}")));
    page.settle();
    page.click(&format!("link-{at}"));
    assert_eq!(page.rt.state.screen, Screen::PrReview);
    page.cmd(Key::Command('2'));
    assert_eq!((page.rt.state.screen, page.rt.state.selected_index()), (Screen::Item, Some(index)));
    page.cmd(Key::Command('2'));
    assert_eq!(page.rt.state.screen, Screen::Work);
}

#[test]
fn live_items_load_once_and_a_child_outside_the_list_opens() {
    let mut page = Page::new(live, true);
    let asked: Arc<Mutex<Vec<ItemRef>>> = Arc::default();
    let log = asked.clone();
    page.rt.update(move |s, _| {
        s.item_loader = Some(Arc::new(move |wanted| log.lock().unwrap().push(wanted)));
        s.open_item(5);
        s.load_item(5);
    });
    page.settle();
    assert_eq!(asked.lock().unwrap().len(), 1);
    assert!(page.has("item-reading"));
    page.rt.update(|s, _| {
        let mut detail = demo::item_detail(&s.items, &s.items[5]);
        detail.item.title = "Newer title".into();
        detail.children[0].id = 990_000;
        let (org, id) = (detail.item.org.clone(), detail.item.id);
        s.receive_item(&org, id, Ok(detail));
    });
    page.settle();
    assert!(page.under("item-heading").contains("Newer title") && !page.has("item-reading"));
    page.click("child-0");
    let asked = asked.lock().unwrap();
    assert_eq!((asked.len(), asked[1].id), (2, 990_000));
    assert_eq!(page.rt.state.visible.len(), demo::ITEM_COUNT);
    let org = asked[1].org.clone();
    page.rt.update(|s, _| s.receive_item(&org, 990_000, Err("403 from the server".into())));
    page.settle();
    assert!(page.under("item-error").contains("403") && page.has("item-retry"));
}

#[test]
fn a_late_reply_never_replaces_an_edit() {
    let mut page = Page::scene("item-edited", true);
    let index = page.rt.state.selected_index().unwrap();
    let before = page.rt.state.items[index].clone();
    page.rt.update(|s, _| {
        let mut detail = demo::item_detail(&s.items, &s.items[index]);
        detail.item.title = "From the server".into();
        s.receive_item(&before.org, before.id, Ok(detail));
    });
    assert_eq!(page.rt.state.items[index], before);
    assert_eq!(page.rt.state.pending().len(), 3);
}

#[test]
fn a_cleared_value_still_counts_as_my_change_in_a_conflict() {
    let mut page = Page::scene("work-edited", true);
    let index = page.rt.state.selected_index().unwrap();
    page.rt.update(|s, _| {
        let mut server = s.items[index].clone();
        server.rev += 1;
        server.remaining_work = Hours::parse("9");
        s.server.insert(s.item_key(index), server);
        s.draft.as_mut().unwrap().remaining = TextEdit::new("");
        s.open_review();
        s.confirm_review();
    });
    page.settle();
    assert_eq!(page.under("change-remaining"), "Remaining\nBoth changed\n8\n9\nEmpty");
}

#[test]
fn a_shortcut_on_the_inbox_never_opens_a_hidden_item_review() {
    let mut page = Page::scene("work-edited", true);
    page.cmd(Key::Command('3'));
    page.cmd(Key::Enter);
    assert!(page.rt.state.review.is_none());
}

#[test]
fn an_empty_live_text_says_so() {
    let mut page = Page::new(live, true);
    page.rt.update(|s, _| {
        s.items[5].description_html = "<div><br></div>".into();
        s.items[5].acceptance_html = String::new();
        s.open_item(5);
    });
    page.settle();
    assert!(page.under("description").contains("No text."), "{}", page.under("description"));
    assert!(page.under("criteria").contains("No text."));
}
