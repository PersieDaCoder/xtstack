mod support;

use rune::{Key, Mods};
use support::Page;
use xtstack_ui::app::Slot;

fn reach(page: &mut Page, key: &str) {
    page.rt.update(|_, tx| tx.scroll_into_view(key.to_owned()));
    page.settle();
    page.click(key);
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
