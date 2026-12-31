mod support;

use rune::{Key, Mods, TextEdit};
use support::Page;
use xtstack_ui::app::{PrPage, Screen, Slot};

fn reach(page: &mut Page, key: &str) {
    page.rt.update(|_, tx| tx.scroll_into_view(key.to_owned()));
    page.settle();
    page.click(key);
}

fn open_conflict_pr(page: &mut Page) {
    page.rt.update(|s, _| {
        let at = s.prs.iter().position(|p| p.conflicts).expect("no conflicting demo pull request");
        let key = s.pr_key(at);
        s.open_pr_key(&key);
    });
    page.settle();
}

fn label_and_value(page: &Page, row: &str, label: &str, value: &str) -> ([f32; 4], [f32; 4]) {
    let row = page.get(row).unwrap_or_else(|| panic!("no {row}")).path.clone();
    let all = page.all();
    let label = all
        .iter()
        .find(|e| e.path.starts_with(&format!("{row}/")) && e.role == "text" && e.text.as_deref() == Some(label))
        .unwrap_or_else(|| panic!("no label {label} in {row}"))
        .rect;
    let value = all
        .iter()
        .find(|e| e.path.starts_with(&format!("{row}/")) && e.role == "text" && e.text.as_deref() == Some(value))
        .unwrap_or_else(|| panic!("no value {value} in {row}"))
        .rect;
    (label, value)
}

#[test]
fn taskboard_status_filter_persists_across_views_and_sprints() {
    let mut page = Page::scene("sprint-taskboard", true);
    let all = page.rt.state.board_columns();
    let chosen = all[0].clone();
    let idx = all.iter().position(|s| *s == chosen).unwrap();
    page.click("sprint-status");
    page.click(&format!("status-{idx}"));
    assert_eq!(page.rt.state.board_lanes(), vec![chosen.clone()]);

    page.click("view-backlog");
    page.click("view-taskboard");
    assert_eq!(page.rt.state.board_lanes(), vec![chosen.clone()]);

    let before = page.rt.state.board.current().cloned().expect("no sprint");
    let current = page.rt.state.board.sprint.unwrap();
    let next = if current + 1 < page.rt.state.board.plan.sprints.len() { current + 1 } else { current.saturating_sub(1) };
    page.rt.update(|s, _| s.step_sprint(next > current));
    page.settle();
    assert_ne!(page.rt.state.board.current(), Some(&before));
    assert_eq!(page.rt.state.board_lanes(), vec![chosen.clone()]);

    page.click("sprint-status");
    page.click("status-all");
    assert!(page.rt.state.board.states.is_empty());
    assert_eq!(page.rt.state.board_lanes(), page.rt.state.board_columns());
}

#[test]
fn unreadable_item_hides_the_editable_form_and_delete_until_retry() {
    let mut page = Page::scene("item-error", true);
    for key in ["edit-title", "description-edit", "criteria-edit", "pick-assignee", "edit-remaining", "item-parent"] {
        assert!(!page.has(key), "item error still shows {key}");
    }
    assert!(page.has("item-error") && page.has("item-retry") && page.has("item-error-note"));
    assert!(page.under("item-error-note").contains("list row"));
    assert!(!page.says("rev 4"));
    assert!(page.disabled("review-changes"));
    page.click("more-actions");
    assert!(page.disabled("delete-item"), "Delete stays enabled on an unreadable item");
    page.press(Key::Escape, Mods::default());

    page.click("item-retry");
    assert!(!page.has("item-error"));
    assert!(page.has("edit-title") && page.has("description-edit") && page.has("pick-assignee"));
}

#[test]
fn sprint_error_hides_stale_totals_and_controls() {
    let page = Page::scene("sprint-error", true);
    assert!(page.has("sprint-error") && page.has("sprint-retry"));
    for key in ["sprint-totals", "sprint-head", "sprint-count", "sprint-hours", "sprint-missing", "sprint-picker", "sprint-status", "sprint-view"] {
        assert!(!page.has(key), "sprint error still shows {key}");
    }
    let all = page.all().into_iter().filter_map(|e| e.text).collect::<Vec<_>>().join("\n");
    assert!(!all.contains("h remaining") && !all.contains("with a missing plan") && !all.contains(" work days left"), "{all}");
}

#[test]
fn palette_reports_when_a_query_has_no_results() {
    let mut page = Page::demo();
    page.rt.update(|s, _| s.palette = Some(xtstack_ui::app::Palette { text: TextEdit::new("zzzz-no-such-thing"), ..Default::default() }));
    page.settle();
    assert!(page.has("palette-empty"));
    let text = page.under("palette-dialog");
    assert!(text.contains("No results"), "{text}");
    assert!(text.contains("Try an ID"), "{text}");
}

#[test]
fn merge_and_plan_dialogs_name_the_same_options() {
    let merge = Page::scene("pr-merge", true);
    for key in ["merge-type", "merge-delete", "merge-close", "merge-message"] {
        assert!(merge.has(key), "merge dialog misses {key}");
    }
    let plan = Page::scene("pr-merge-review", true);
    for label in ["Merge type", "Delete source branch", "Complete linked work items", "Merge message"] {
        assert!(plan.says(label), "plan dialog misses {label}");
    }
    assert!(merge.says("Merge type") && merge.get("merge-delete").unwrap().label.as_deref() == Some("Delete source branch"));
    assert!(merge.get("merge-close").unwrap().label.as_deref() == Some("Complete linked work items"));
    assert!(merge.get("merge-message").unwrap().label.as_deref() == Some("Merge message"));
}

#[test]
fn merge_dialog_controls_are_accessible_and_toggle() {
    let mut page = Page::scene("pr-merge", true);
    let delete = page.get("merge-delete").unwrap();
    assert_eq!(delete.role, "checkbox");
    assert_eq!(delete.label.as_deref(), Some("Delete source branch"));
    let close = page.get("merge-close").unwrap();
    assert_eq!(close.role, "checkbox");
    assert_eq!(close.label.as_deref(), Some("Complete linked work items"));
    let kind = page.get("merge-type").unwrap();
    assert_eq!(kind.role, "combobox");
    assert_eq!(kind.label.as_deref(), Some("Merge type: Squash commit"));
    let message = page.get("merge-message").unwrap();
    assert_eq!(message.role, "textbox");
    assert_eq!(message.label.as_deref(), Some("Merge message"));
    let json = page.rt.accessibility_json().to_string();
    assert!(json.contains("check-box") && json.contains("combo-box") && json.contains("Merge message"), "{json}");
    assert!(page.rt.a11y_audit().is_empty(), "{:?}", page.rt.a11y_audit());

    assert!(page.rt.state.pulls.merge.as_ref().unwrap().delete_source);
    page.click("merge-delete");
    assert!(!page.rt.state.pulls.merge.as_ref().unwrap().delete_source);
    assert!(page.rt.state.pulls.merge.as_ref().unwrap().close_items == false);
    page.click("merge-close");
    assert!(page.rt.state.pulls.merge.as_ref().unwrap().close_items);
}

#[test]
fn unknown_link_id_is_rejected_before_it_enters_the_draft() {
    let mut page = Page::scene("item-followed", true);
    reach(&mut page, "link-add");
    page.typed("99999");
    page.rt.update(|_, tx| tx.scroll_into_view("link-ok".to_owned()));
    page.settle();
    page.click("link-ok");
    assert!(page.under("notice").contains("99999") && page.under("notice").contains("not found"), "{:?}", page.rt.state.notice);
    assert_eq!(page.rt.state.notice.as_deref().is_some_and(|n| n.contains("not found")), true);
    assert!(page.rt.state.draft.as_ref().is_some_and(|d| d.links.is_empty()));
    assert!(page.has("link-text"));
}

#[test]
fn blank_comment_edit_disables_save_and_explains_why() {
    let mut page = Page::scene("item-followed", true);
    let change = page.all().into_iter().filter_map(|e| e.key).find(|k| k.starts_with("comment-change-")).expect("no comment to edit");
    reach(&mut page, &change);
    reach(&mut page, "comment-edit");
    page.cmd(Key::Command('a'));
    page.typed("   ");
    page.rt.update(|_, tx| tx.scroll_into_view("comment-save".to_owned()));
    page.settle();
    assert!(page.disabled("comment-save"));
    assert!(page.under("comment-edit-problem").contains("Write a comment"));
    page.click("comment-save");
    assert!(!page.has("plan-dialog"));
    page.click("comment-edit");
    page.typed("x");
    assert!(!page.disabled("comment-save"));
}

#[test]
fn item_detail_shows_parent_once_and_completed_work_on_one_line() {
    let page = Page::scene("item-followed", true);
    let side = page.all().into_iter().find(|e| e.key.as_deref().is_some_and(|k| k.starts_with("item-side-"))).unwrap();
    let texts: Vec<String> = page.all().into_iter().filter(|e| e.path.starts_with(&side.path)).filter_map(|e| e.text).collect();
    assert_eq!(texts.iter().filter(|t| t.as_str() == "Parent").count(), 1, "{texts:?}");
    assert!(!page.has("item-parent"));
    assert!(page.has("pick-parent"));
    assert!(page.has("parent"));
    let label = page.all().into_iter().find(|e| e.text.as_deref() == Some("Completed Work")).expect("no Completed Work label");
    assert!(label.rect[3] <= 20.0, "Completed Work wraps to two lines: {:?}", label.rect);
}

#[test]
fn create_names_every_missing_required_field_with_inline_markers() {
    let mut page = Page::scene("create-required", true);
    let problem = page.under("create-problem");
    assert!(problem.contains("2 required fields need a value") && !problem.contains("Reason"), "{problem}");
    assert!(page.disabled("create-review-open"));
    assert!(page.has("create-extra-0-problem") && page.has("create-more-1-problem"));
    assert!(page.under("create-extra-0-problem").contains("Required"));
    assert!(page.under("create-more-1-problem").contains("Required"));
    assert!(!page.says("Required in this project"));

    page.rt.update(|s, tx| s.choose(Slot::NewExtra(0), "Red", tx));
    page.settle();
    assert!(!page.has("create-extra-0-problem"));
    assert!(page.has("create-more-1-problem"));
    let problem = page.under("create-problem");
    assert!(problem.contains("1 required field needs a value"), "{problem}");

    page.click("create-more-1");
    page.typed("Audit");
    assert!(!page.has("create-more-1-problem"));
    assert!(!page.disabled("create-review-open"));

    for scale in [100, 125] {
        let mut small = Page::scene_at("create-required", true, (1100.0, 640.0));
        small.set_scale(scale);
        assert!(small.overflows().is_empty(), "{scale}%: {:?}", small.overflows());
    }
}

#[test]
fn review_header_shows_merge_conflicts_on_overview_and_files() {
    let mut page = Page::demo();
    open_conflict_pr(&mut page);
    assert_eq!(page.rt.state.pulls.page, PrPage::Overview);
    assert!(page.has("pr-conflicts") && page.under("review-head").contains("Merge conflicts"));
    page.rt.update(|s, _| s.show_page(PrPage::Files));
    page.settle();
    assert!(page.has("pr-conflicts") && page.under("review-head").contains("Merge conflicts"));
}

#[test]
fn auto_complete_dialog_warns_about_merge_conflicts() {
    let mut page = Page::demo();
    open_conflict_pr(&mut page);
    page.rt.update(|s, _| s.show_page(PrPage::Overview));
    page.settle();
    page.rt.update(|s, _| s.start_merge(true));
    page.settle();
    assert!(page.has("merge-conflicts"));
    assert!(page.under("merge-dialog").contains("Merge conflicts"));
    page.rt.update(|s, _| s.plan_merge());
    page.settle();
    let warn = page.get("plan-warn").and_then(|e| e.text).unwrap_or_default();
    assert!(warn.contains("Merge conflicts"), "{warn}");
    assert!(!warn.contains("can merge at once"), "{warn}");
}

#[test]
fn plan_row_labels_do_not_overlap_their_values() {
    for (dark, size) in [(true, (1440.0, 900.0)), (false, (1100.0, 640.0))] {
        let page = Page::scene_at("pr-merge-review", dark, size);
        let (label, value) = label_and_value(&page, "plan-row-3", "Complete linked work items", "No");
        assert!(label[0] + label[2] <= value[0], "label {label:?} overlaps value {value:?}");
    }
}

#[test]
fn a_single_click_opens_the_detail_from_list_rows() {
    let mut work = Page::scene("work", true);
    let item = work.rt.state.item_key(0);
    work.click(&item);
    assert_eq!(work.rt.state.screen, Screen::Item);

    let mut inbox = Page::scene("inbox", true);
    let pr = inbox.rt.state.pr_key(inbox.rt.state.pr_visible[0]);
    inbox.click(&pr);
    assert_eq!(inbox.rt.state.screen, Screen::Review);

    let mut home = Page::scene("home", true);
    let row = home.rt.state.home_rows().first().map(|r| format!("row-{}", xtstack_ui::app::row_id(r))).unwrap();
    home.click(&row);
    assert_ne!(home.rt.state.screen, Screen::Home);

    let mut sprint = Page::scene("sprint", true);
    let item = sprint.rt.state.item_key(sprint.rt.state.board.rows[0].index);
    sprint.click(&item);
    assert_eq!(sprint.rt.state.screen, Screen::Item);

    let mut board = Page::scene("sprint-taskboard", true);
    let index = board.rt.state.column_cards("New")[0];
    let card = format!("card-{}", board.rt.state.item_key(index));
    board.click(&card);
    assert_eq!(board.rt.state.screen, Screen::Item);
}

#[test]
fn table_rows_are_tall_enough_to_click_easily() {
    let work = Page::scene("work", true);
    let key = work.rt.state.item_key(0);
    assert!(work.get(&key).unwrap().rect[3] >= xtstack_ui::theme::ROW_H, "work row is too short");

    let query = Page::scene("query-results", true);
    let index = query.rt.state.row_in(Screen::Query, 0);
    let key = query.rt.state.item_key(index);
    assert!(query.get(&key).unwrap().rect[3] >= xtstack_ui::theme::ROW_H, "query row is too short");

    let sprint = Page::scene("sprint", true);
    let index = sprint.rt.state.board.rows[0].index;
    let key = sprint.rt.state.item_key(index);
    assert!(sprint.get(&key).unwrap().rect[3] >= xtstack_ui::theme::ROW_H, "sprint row is too short");

    let inbox = Page::scene("inbox", true);
    let key = inbox.rt.state.pr_key(inbox.rt.state.pr_visible[0]);
    assert!(inbox.get(&key).unwrap().rect[3] >= xtstack_ui::theme::ROW_H, "pull request row is too short");
}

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
    assert!(!page.says("To review") && !page.says("Follow-up"));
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
    for name in ["ID", "TITLE", "REPOSITORY", "AUTHOR", "STATUS", "THREADS", "UPDATED"] {
        assert!(page.all().iter().any(|e| e.role == "columnheader" && e.label.iter().chain(&e.text).any(|t| t.eq_ignore_ascii_case(name))), "no column header {name}");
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
