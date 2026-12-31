mod support;

use support::Page;
use xtstack_ui::app::PrPage;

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
