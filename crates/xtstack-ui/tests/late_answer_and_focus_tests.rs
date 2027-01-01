mod support;

use std::sync::{Arc, Mutex};

use rune::{Key, Mods, TextEdit};
use support::Page;
use xtstack_core::model::Vote;
use xtstack_kit::base::diff::{LineRange, LineRef, Side};
use xtstack_ui::app::{App, Facet, Mode, PrPage, Screen, Target};
use xtstack_ui::demo;

fn text(page: &mut Page, key: &str) {
    page.press(Key::Text(key.into()), Mods::default());
}

fn focused(page: &Page) -> Option<String> {
    page.all().into_iter().find(|e| e.focused).map(|e| {
        let known = |part: &&str| part.starts_with("edit-") || matches!(*part, "search" | "pr-search" | "compose-body");
        e.path.split('/').find(known).map(str::to_owned).or(e.key).unwrap_or(e.path)
    })
}

fn line(file: usize, at: u32) -> Target {
    Target::Lines(LineRange { file, start: LineRef::new(Side::New, at), end: LineRef::new(Side::New, at) })
}

fn write_comment(page: &mut Page, file: usize, at: u32, body: &str) {
    let body = body.to_owned();
    page.rt.update(move |s, tx| {
        s.start_compose(line(file, at), tx);
        s.compose.as_mut().unwrap().body.amend_text(body);
    });
    page.settle();
}

fn open(page: &mut Page, at: usize) -> String {
    let key = page.rt.state.pr_key(page.rt.state.pr_visible[at]);
    let wanted = key.clone();
    page.rt.update(move |s, tx| {
        s.open_pr_key(&wanted);
        s.focus_screen(tx);
    });
    page.settle();
    key
}

#[test]
fn another_pull_request_never_deletes_the_review_draft() {
    let mut page = Page::scene("inbox", true);
    let first = open(&mut page, 0);
    write_comment(&mut page, 1, 20, "Is this limit right?");
    page.rt.update(|s, _| s.add_to_draft());
    write_comment(&mut page, 0, 20, "Still typing");
    page.rt.update(|s, _| {
        s.set_vote(Vote::ApprovedWithSuggestions);
        s.toggle_reviewed(2);
    });
    page.settle();
    let marks = page.rt.state.drafts.clone();
    open(&mut page, 1);
    assert!(page.rt.state.drafts.is_empty() && page.rt.state.compose.is_none() && page.rt.state.reviewed.is_empty());
    page.press(Key::Escape, Mods::default());
    assert_eq!(page.rt.state.screen, Screen::PrList);
    assert_eq!(page.rt.state.unsent_in(&first), 3);
    let row = page.get(&first).unwrap_or_else(|| panic!("no pull request row {first}"));
    let spoken: Vec<String> = page.all().into_iter().filter(|e| e.path.starts_with(&row.path)).filter_map(|e| e.label).collect();
    assert!(spoken.iter().any(|label| label.contains("Unsent 3")), "{spoken:?}");
    assert!(!page.under(&first).contains("Unsent 3"), "unsent counts stay off the row: {}", page.under(&first));
    page.rt.update(move |s, _| {
        s.open_pr_key(&first);
        s.show_page(PrPage::Overview);
    });
    page.settle();
    let state = &page.rt.state;
    assert_eq!(state.drafts, marks);
    assert_eq!(state.compose.as_ref().map(|c| c.body.text.as_str()), Some("Still typing"));
    assert_eq!((state.vote, state.reviewed.iter().copied().collect::<Vec<_>>()), (Vote::ApprovedWithSuggestions, vec![2]));
    assert!(page.under("pr-comments").contains("Is this limit right?"));
    assert!(page.under("compose-pr").contains("Still typing"));
}

#[test]
fn a_late_answer_for_another_pull_request_changes_nothing() {
    let mut page = Page::scene("review-draft", true);
    let before = page.rt.state.detail.clone();
    page.rt.update(|s, _| s.receive_detail("other-demo/repo/1", Err("late".into())));
    assert!(page.rt.state.detail == before && page.rt.state.pr_error.is_none());
}

#[test]
fn keys_work_right_after_each_screen_change() {
    let mut page = Page::demo();
    page.rt.update(|s, tx| s.focus_screen(tx));
    page.settle();
    page.press(Key::Down, Mods::default());
    assert_eq!(page.rt.state.selected_index(), Some(1));
    page.cmd(Key::Command('3'));
    assert_eq!(focused(&page).as_deref(), Some("table"));
    page.press(Key::Down, Mods::default());
    let row = page.rt.state.picked_pr();
    page.press(Key::Enter, Mods::default());
    assert_eq!((page.rt.state.screen, focused(&page).as_deref()), (Screen::PrReview, Some("pr-overview")));
    page.click("page-files");
    page.rt.update(|_, tx| tx.focus("diff", false));
    page.settle();
    assert_eq!(focused(&page).as_deref(), Some("diff"));
    text(&mut page, "]");
    assert_eq!(page.rt.state.diff.visible_file(), 1);
    page.press(Key::Escape, Mods::default());
    assert_eq!((page.rt.state.screen, page.rt.state.picked_pr()), (Screen::PrList, row));
    page.press(Key::Up, Mods::default());
    assert_eq!(page.rt.state.picked_pr(), Some(page.rt.state.pr_key(page.rt.state.pr_visible[0])));
    page.cmd(Key::Command('2'));
    page.press(Key::Down, Mods::default());
    assert_eq!(page.rt.state.selected_index(), Some(2));
}

#[test]
fn a_typed_comment_is_kept_by_escape_and_by_another_composer() {
    let mut page = Page::scene("review", true);
    write_comment(&mut page, 0, 20, "First");
    write_comment(&mut page, 1, 20, "Second");
    assert_eq!(page.rt.state.drafts.len(), 1);
    page.press(Key::Escape, Mods::default());
    if page.rt.state.compose.is_some() {
        page.press(Key::Escape, Mods::default());
    }
    assert!(page.rt.state.compose.is_none());
    let bodies: Vec<_> = page.rt.state.drafts.iter().map(|d| d.body.clone()).collect();
    assert_eq!(bodies, ["First", "Second"]);
    assert_eq!(page.rt.state.screen, Screen::PrReview);
    let id = page.rt.state.drafts[1].id;
    page.rt.update(move |s, tx| s.edit_draft(id, tx));
    page.rt.update(|s, _| {
        s.compose.as_mut().unwrap().body.amend_text("Other");
        s.cancel_compose();
    });
    assert_eq!(page.rt.state.drafts[1].body, "Second");
    page.rt.update(move |s, tx| s.edit_draft(id, tx));
    page.rt.update(|s, _| {
        s.compose.as_mut().unwrap().body.amend_text("Second and more");
        s.add_to_draft();
    });
    assert_eq!((page.rt.state.drafts.len(), page.rt.state.drafts[1].id), (2, id));
    assert!(page.rt.state.drafts[1].body.contains("and more"));
}

#[test]
fn the_detail_follows_the_filter_unless_it_has_edits() {
    let mut page = Page::demo();
    page.rt.update(|s, _| {
        s.select_item(5);
        s.set_filter(Facet::Org, Some("river-demo".into()));
    });
    page.settle();
    let state = &page.rt.state;
    let index = state.selected_index().unwrap();
    assert_eq!(state.items[index].org, "river-demo");
    assert_eq!(state.visible.iter().position(|&i| i == index), Some(2));
    page.rt.update(|s, _| {
        s.draft.as_mut().unwrap().remaining = TextEdit::new("77");
        s.set_filter(Facet::Org, Some("north-demo".into()));
    });
    page.settle();
    assert_eq!(page.rt.state.selected_index(), Some(index));
    assert!(page.has("not-in-filter"));
}

#[test]
fn a_confirmed_update_goes_to_the_next_row_and_keeps_the_field() {
    let mut page = Page::scene("work-selected", true);
    let index = page.rt.state.selected_index().unwrap();
    page.click("edit-remaining");
    page.cmd(Key::Command('a'));
    page.typed("6");
    page.cmd(Key::Enter);
    assert!(page.under("review-confirm").contains(&format!("Update {}", page.rt.state.items[index].id)));
    assert_eq!(focused(&page).as_deref(), Some("review-cancel"));
    page.press(Key::Enter, Mods::default());
    assert!(page.has("review-dialog"), "plain Enter must not send");
    page.cmd(Key::Enter);
    assert_eq!(page.rt.state.selected_index(), Some(index + 1));
    assert_eq!(focused(&page).as_deref(), Some("edit-remaining"));
}

#[test]
fn a_change_can_be_taken_out_of_the_update() {
    let mut page = Page::scene("review-changes", true);
    let before = page.rt.state.review.as_ref().unwrap().changes.len();
    page.click("drop-change-remaining");
    assert_eq!(page.rt.state.review.as_ref().unwrap().changes.len(), before - 1);
    assert!(!page.rt.state.pending().iter().any(|c| c.field == "Remaining"));
}

#[test]
fn a_sent_review_offers_the_next_one() {
    let mut page = Page::scene("inbox", true);
    let second = page.rt.state.pr_key(page.rt.state.pr_visible[1]);
    open(&mut page, 0);
    page.rt.update(|s, _| s.set_vote(Vote::Approved));
    page.settle();
    page.cmd(Key::Enter);
    assert!(page.under("submit-confirm").contains("Vote Approve"));
    page.cmd(Key::Enter);
    assert!(page.has("next-pr") && page.under("notice").contains("nothing was sent"));
    text(&mut page, "n");
    assert_eq!(page.rt.state.open_key(), Some(second));
    assert_eq!(page.rt.state.pulls.page, PrPage::Overview);
    page.click("page-files");
    page.rt.update(|_, tx| tx.focus("diff", false));
    page.settle();
    text(&mut page, "]");
    assert_eq!(page.rt.state.diff.visible_file(), 1);
}

#[test]
fn unsent_work_is_counted_filtered_and_asked_about() {
    let mut page = Page::demo();
    page.rt.update(|s, _| {
        for at in [3, 7] {
            s.select_item(at);
            s.draft.as_mut().unwrap().remaining = TextEdit::new("77");
        }
        s.select_item(1);
    });
    page.settle();
    assert!(page.under("show-unsent").contains("2 items with unsent changes"));
    assert_eq!(page.all().iter().filter(|e| e.key.as_deref() == Some("unsent")).count(), 2);
    page.click("show-unsent");
    assert_eq!(page.rt.state.visible, [3, 7]);
    page.rt.update(|s, _| assert!(!s.may_leave()));
    page.settle();
    assert!(page.under("leave-dialog").contains("2 work items with unsent changes"));
    assert_eq!(focused(&page).as_deref(), Some("leave-cancel"));
    page.click("leave-cancel");
    let mut clean = Page::demo();
    clean.rt.update(|s, _| assert!(s.may_leave()));
}

#[test]
fn an_id_ignores_filters_and_enter_opens_the_only_match() {
    let mut page = Page::demo();
    page.rt.update(|s, _| {
        s.choose_project("river-demo/Lantern");
        s.set_filter(Facet::State, Some("Closed".into()));
    });
    page.settle();
    let item = page.rt.state.items[5].clone();
    text(&mut page, "/");
    page.rt.update(move |s, _| {
        s.search.amend_text(xtstack_ui::app::item_url(&item));
        s.refilter();
    });
    page.settle();
    assert_eq!(page.rt.state.visible, [5]);
    assert!(page.has("filters-ignored"));
    page.press(Key::Enter, Mods::default());
    assert_eq!((page.rt.state.screen, page.rt.state.selected_index()), (Screen::Item, Some(5)));
}

#[test]
fn the_search_field_leads_to_the_list() {
    let mut page = Page::demo();
    text(&mut page, "/");
    page.typed("1234");
    assert_eq!(page.rt.state.visible.len(), 3);
    page.press(Key::Enter, Mods::default());
    assert_eq!((page.rt.state.screen, focused(&page).as_deref()), (Screen::Work, Some("table")));
    page.press(Key::Down, Mods::default());
    assert_eq!(page.rt.state.selected_index(), Some(page.rt.state.visible[1]));
    text(&mut page, "/");
    page.press(Key::Escape, Mods::default());
    assert!(page.rt.state.search.text.is_empty() && focused(&page).as_deref() == Some("search"));
    page.press(Key::Escape, Mods::default());
    assert_eq!(focused(&page).as_deref(), Some("table"));
}

#[test]
fn a_refresh_keeps_the_selection_and_the_edits() {
    let mut page = Page::new(
        || {
            let mut app = App::demo();
            app.mode = Mode::Live;
            app
        },
        true,
    );
    let calls: Arc<Mutex<usize>> = Arc::default();
    let log = calls.clone();
    page.rt.update(move |s, _| {
        s.refresher = Some(Arc::new(move || *log.lock().unwrap() += 1));
        s.select_item(9);
        s.draft.as_mut().unwrap().remaining = TextEdit::new("77");
        s.select_item(5);
    });
    page.settle();
    let (key, edited) = (page.rt.state.item_key(5), page.rt.state.item_key(9));
    page.cmd(Key::Command('r'));
    page.cmd(Key::Command('r'));
    assert_eq!(*calls.lock().unwrap(), 1);
    assert!(page.rt.state.visible.len() == demo::ITEM_COUNT && page.under("synced") == "Reading");
    page.rt.update(|s, _| {
        let mut fresh = demo::snapshot();
        fresh.work_items.rotate_left(100);
        let at = fresh.work_items.iter().position(|w| w.id == s.items[9].id && w.org == s.items[9].org).unwrap();
        fresh.work_items[at].rev += 1;
        s.receive(fresh);
    });
    page.settle();
    let state = &page.rt.state;
    assert_eq!(state.selected.as_deref(), Some(key.as_str()));
    assert!(state.is_edited(&edited) && state.parked[&edited].remaining.text == "77" && state.server.contains_key(&edited));
    assert!(!page.has("synced"));
}

#[test]
fn a_failed_refresh_keeps_the_old_list() {
    let mut page = Page::demo();
    page.rt.update(|s, _| {
        let mut broken = demo::snapshot();
        broken.work_items.clear();
        broken.pull_requests.clear();
        broken.errors = vec!["no network".into()];
        s.receive(broken);
    });
    page.settle();
    assert_eq!(page.rt.state.visible.len(), demo::ITEM_COUNT);
    assert!(page.under("notice").contains("refresh failed"));
}

#[test]
fn the_inbox_search_looks_in_every_tab_and_takes_several_urls() {
    let mut page = Page::scene("inbox", true);
    let hidden = (0..page.rt.state.prs.len()).find(|&i| !page.rt.state.in_tab(&page.rt.state.prs[i], page.rt.state.tab)).unwrap();
    let id = page.rt.state.prs[hidden].id.to_string();
    text(&mut page, "/");
    page.typed(&id);
    assert!(page.rt.state.pr_visible.contains(&hidden));
    let urls: Vec<String> = [7, 2].iter().map(|&i| xtstack_ui::app::pr_url(&page.rt.state.prs[i])).collect();
    let pasted = format!("{} {} https://dev.azure.com/north-demo/Orchard/_git/gone/pullrequest/99999", urls[0], urls[1]);
    page.rt.update(move |s, _| {
        s.pr_search.amend_text(pasted);
        s.refilter_prs();
    });
    page.settle();
    // Typed URLs are still ordered newest-updated first, not by the order they were pasted.
    let mut expected = vec![7, 2];
    let updated = |i: usize| xtstack_core::dates::millis(page.rt.state.prs[i].last_updated()).unwrap_or_default();
    expected.sort_by_key(|&i| std::cmp::Reverse(updated(i)));
    assert_eq!(page.rt.state.pr_visible, expected);
    assert!(page.under("pr-missing").contains("north-demo/gone 99999"));
    page.press(Key::Enter, Mods::default());
    page.press(Key::Enter, Mods::default());
    assert_eq!(page.rt.state.open_key(), Some(page.rt.state.pr_key(expected[0])));
    text(&mut page, "n");
    assert_eq!(page.rt.state.open_key(), Some(page.rt.state.pr_key(expected[1])));
}

#[test]
fn v_marks_a_file_read_and_goes_to_the_next_unread_file() {
    let mut page = Page::scene("review", true);
    page.rt.update(|s, tx| {
        s.toggle_reviewed(1);
        s.focus_screen(tx);
    });
    page.settle();
    text(&mut page, "v");
    assert!(page.rt.state.reviewed.contains(&0));
    assert_eq!(page.rt.state.diff.visible_file(), 2);
    let path = page.rt.state.diff.files()[0].path().to_owned();
    page.click("unread-only");
    assert!(!page.has(&path));
    page.rt.update(|s, tx| s.diff.scroll_to_file(0, tx));
    page.settle();
    page.press(Key::Text("V".into()), Mods { shift: true, ..Mods::default() });
    assert!(!page.rt.state.reviewed.contains(&0));
}

#[test]
fn a_thread_on_the_whole_pull_request_opens_and_takes_a_reply() {
    let mut page = Page::scene("review", true);
    let id = page.rt.state.threads.iter().find(|t| t.line.is_none()).unwrap().id;
    let open: Vec<bool> = page.rt.state.threads.iter().map(|t| xtstack_ui::app::is_open(t.status)).collect();
    assert!(open.windows(2).all(|w| w[0] >= w[1]), "open threads are not first");
    page.click("page-overview");
    assert!(page.has(&format!("thread-{id}")) && !page.has("thread-pane"));
    page.rt.update(move |s, tx| s.start_compose(Target::Reply(id), tx));
    page.settle();
    page.typed("Done");
    page.rt.update(|_, tx| tx.scroll_into_view("compose-add".to_owned()));
    page.settle();
    page.click("compose-add");
    assert_eq!(page.rt.state.drafts[0].target, Target::Reply(id));
    assert!(page.under(&format!("thread-{id}")).contains("Done"));
}

#[test]
fn the_keys_are_listed_on_every_screen() {
    for (scene, sign) in [
        ("work", "Search"),
        ("item", "Next item"),
        ("sprint", "taskboard"),
        ("query", "Run the query"),
        ("inbox", "paste several URLs"),
        ("review", "next unread file"),
    ] {
        let mut page = Page::scene(scene, true);
        page.rt.update(|s, tx| s.focus_screen(tx));
        page.settle();
        text(&mut page, "?");
        assert!(page.under("keys-dialog").contains(sign), "{scene}");
        page.press(Key::Escape, Mods::default());
        assert!(!page.rt.state.show_keys);
    }
}

#[test]
fn the_vote_menu_takes_a_digit() {
    let mut page = Page::scene("review", true);
    page.click("vote");
    text(&mut page, "4");
    assert_eq!(page.rt.state.vote, Vote::Waiting);
}

#[test]
fn copy_gives_the_link_or_the_id() {
    let mut page = Page::scene("work-selected", true);
    let item = page.rt.state.items[page.rt.state.selected_index().unwrap()].clone();
    page.press(Key::Command('c'), Mods { cmd: true, shift: true, ..Mods::default() });
    assert!(page.under("notice").contains(&xtstack_ui::app::item_url(&item)));
    page.click("detail-id");
    assert!(page.under("notice").contains(&format!("Copied {}", item.id)));
}

#[test]
fn a_message_goes_away_by_itself() {
    let mut page = Page::demo();
    page.rt.update(|s, _| s.notice = Some("DEMO".into()));
    page.settle();
    assert!(page.has("notice"));
    for _ in 0..14 {
        page.settle();
    }
    assert!(page.rt.state.notice.is_none());
}

#[test]
fn command_zero_shows_all_projects() {
    let mut page = Page::scene("project-work", true);
    page.cmd(Key::Command('0'));
    assert!(page.rt.state.project.is_none());
}
