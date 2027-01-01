mod support;

use std::time::Instant;

use rune::{Color, TextEdit};
use support::Page;
use xtstack_ui::app::App;
use xtstack_ui::scenes;
use xtstack_ui::theme::{AMBER, AMBER_HI, contrast, diff_grounds, over, tone, tone_for};

fn close(a: Color, b: Color) -> bool {
    a.hex() == b.hex()
}

#[test]
fn all_text_has_enough_contrast() {
    let mut bad = std::collections::BTreeMap::new();
    for (name, _) in scenes::ALL {
        for dark in [true, false] {
            let page = Page::scene(name, dark);
            let all = page.all();
            let mode = page.rt.state.theme.unwrap_or(dark);
            let t = tone_for(page.rt.state.dash.settings.theme, mode);
            for e in &all {
                let (Some(text), Some(ink)) = (&e.text, e.text_color) else {
                    continue;
                };
                if e.disabled || e.inert || e.opacity * e.layer_opacity < 0.99 || text.trim().is_empty() {
                    continue;
                }
                // Rune paints a diagram as one shape and picks the ink for the mark under each word. The
                // element tree does not have that mark, so only words in the ink of the theme count.
                if e.path.contains("/diagram/") && !close(ink, t.ink) && !close(ink, t.second) {
                    continue;
                }
                let back = all
                    .iter()
                    .filter(|a| e.path == a.path || e.path.starts_with(&format!("{}/", a.path)))
                    .filter_map(|a| a.effective_fill)
                    .fold(t.canvas, |under, top| over(top, under));
                let on_segment = ["/inbox-tabs/", "/diff-mode/", "/pr-page/", "/sprint-view/", "/query-mode/", "/query-shape/"]
                    .iter()
                    .any(|k| e.path.contains(k))
                    && close(ink, t.on_fill);
                let back = if on_segment { t.fill } else { back };
                let ratio = contrast(over(ink, back), back);
                if ratio < 4.5 {
                    bad.entry((format!("{:?}", page.rt.state.dash.settings.theme), dark, ink.hex(), back.hex())).or_insert((
                        ratio,
                        *name,
                        text.clone(),
                        e.path.clone(),
                    ));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// The pointer stays on a half after the click, so its hover fill must not hide the selection.
#[test]
fn a_switch_keeps_its_selection_under_the_pointer() {
    let switches = [
        ("task-start", ["task-fix-bug", "task-build-feature"]),
        ("query", ["mode-text", "mode-rows"]),
        ("query", ["shape-tree", "shape-flat"]),
        ("review", ["mode-split", "mode-unified"]),
    ];
    for (scene, halves) in switches {
        for dark in [true, false] {
            let mut page = Page::scene(scene, dark);
            if !page.has(halves[0]) {
                page.click("page-files");
            }
            let widths = halves.map(|key| page.get(key).unwrap().rect[2]);
            assert!((widths[0] - widths[1]).abs() < 1.0, "{scene}: the halves are not equal: {widths:?}");
            for key in halves {
                page.click(key);
                let [x, y, w, h] = page.get(key).unwrap().rect;
                page.rt.pointer_move(x + w / 2.0, y + h / 2.0);
                page.settle();
                let half = page.get(key).unwrap();
                let word = page.all().into_iter().find(|e| e.path.starts_with(&format!("{}/", half.path)) && e.text.is_some()).unwrap();
                let back = over(half.effective_fill.unwrap_or(Color::TRANSPARENT), tone(dark).canvas);
                let ratio = contrast(word.text_color.unwrap(), back);
                assert!(ratio >= 4.5, "{scene} {key} dark={dark}: {ratio}");
            }
        }
    }
}

#[test]
fn amber_is_never_text_or_a_line_on_light() {
    for (name, _) in scenes::ALL {
        let page = Page::scene(name, false);
        for e in page.all() {
            for color in [e.text_color, e.border_color, Some(e.fill)].into_iter().flatten() {
                assert!(!close(color, AMBER.color()) && !close(color, AMBER_HI.color()), "{name}: {}", e.path);
            }
        }
    }
}

#[test]
fn amber_fills_stay_small_on_dark() {
    for (name, _) in scenes::ALL {
        let page = Page::scene(name, true);
        let area: f32 = page.all().iter().filter(|e| close(e.fill, AMBER.color())).map(|e| e.rect[2] * e.rect[3]).sum();
        assert!(area / (1440.0 * 900.0) < 0.05, "{name}");
    }
}

#[test]
fn code_colours_have_enough_contrast() {
    let mut bad = Vec::new();
    for dark in [true, false] {
        let t = tone(dark);
        let look = diff_grounds(dark);
        for (ground, back) in look {
            for (name, ink) in [("ink", t.ink), ("second", t.second), ("code", t.code)] {
                let ratio = contrast(ink, back);
                println!("dark={dark} {name} on {ground}: {ratio:.2}");
                if ratio < 4.5 {
                    bad.push(format!("dark={dark} {name} on {ground}: {ratio:.2}"));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

const RUNE_ISSUES: [(&str, &str); 2] = [("diff", "FocusRoleMismatch"), ("all", "LabelInNameMismatch")];

#[test]
fn screens_pass_the_accessibility_audit() {
    let mut issues = Vec::new();
    for (name, _) in scenes::ALL {
        let page = Page::scene(name, true);
        let known = |key: Option<&str>, rule: String| {
            let handle = key.is_some_and(|k| k.starts_with("split-") && k.ends_with("-handle"));
            handle && rule == "SmallTarget" || RUNE_ISSUES.iter().any(|(k, r)| key == Some(*k) && rule == *r)
        };
        issues.extend(
            page.rt
                .a11y_audit()
                .into_iter()
                .filter(|i| !known(i.key.as_deref(), format!("{:?}", i.rule)))
                .map(|i| format!("{name}: {:?} {} {:?} {}", i.rule, i.role, i.key, i.detail)),
        );
    }
    issues.sort();
    issues.dedup();
    assert!(issues.is_empty(), "{} issues\n{}", issues.len(), issues.iter().take(40).cloned().collect::<Vec<_>>().join("\n"));
}

#[test]
fn text_never_leaves_the_window() {
    for (name, _) in scenes::ALL {
        let page = Page::scene(name, true);
        for key in ["top", "review-changes", "submit-review", "vote", "theme", "delete-confirm", "review-confirm"] {
            if let Some(e) = page.get(key) {
                assert!(e.rect[0] >= 0.0 && e.rect[0] + e.rect[2] <= 1440.5 && e.rect[1] + e.rect[3] <= 900.5, "{name} {key} {:?}", e.rect);
            }
        }
    }
}

#[test]
fn dialogs_fit_the_smallest_window_with_side_padding() {
    let dialogs = [
        ("review-changes", "review", "review-confirm"),
        ("review-conflict", "review", "review-rebase"),
        ("review-expired", "review", "review-rebuild"),
        ("review-long-text", "review", "review-confirm"),
        ("review-long-conflict", "review", "review-rebase"),
        ("delete", "delete", "delete-confirm"),
        ("delete-item", "delete", "delete-confirm"),
        ("work-errors-list", "errors", "errors-close"),
        ("accounts-remove", "remove", "remove-confirm"),
        ("create", "create", "create-review-open"),
        ("create-all-projects", "create", "create-review-open"),
        ("create-story", "create", "create-review-open"),
        ("create-review", "create-review", "create-confirm"),
        ("submit", "submit", "submit-confirm"),
        ("submit-new-push", "submit", "submit-cancel"),
    ];
    for (scene, name, button) in dialogs {
        let page = Page::scene_at(scene, true, (1100.0, 640.0));
        let panel = page.get(&format!("{name}-dialog")).unwrap_or_else(|| panic!("{scene}: no dialog"));
        let [x, y, width, height] = panel.rect;
        assert!(x >= 0.0 && y >= 0.0 && x + width <= 1100.0 && y + height <= 640.0, "{scene} {:?}", panel.rect);
        let button = page.get(button).unwrap().rect;
        assert!(button[1] + button[3] <= y + height - 10.0, "{scene}: the button is cut {button:?}");
        for e in page.all().iter().filter(|e| e.path.starts_with(&panel.path) && e.text.as_deref().is_some_and(|t| !t.trim().is_empty())) {
            assert!(
                e.rect[0] >= x + 19.0 && e.rect[0] + e.rect[2] <= x + width - 19.0,
                "{scene}: {:?} {:?} in {:?}",
                e.text,
                e.rect,
                panel.rect
            );
        }
    }
}

#[test]
fn filtering_ten_thousand_rows_is_quick() {
    let mut app = App::demo();
    let mut worst = 0.0f64;
    for query in ["r", "ro", "roo", "room", "room p", "no match at all", "1234", ""] {
        app.search = TextEdit::new(query);
        let start = Instant::now();
        app.refilter();
        worst = worst.max(start.elapsed().as_secs_f64() * 1000.0);
    }
    println!("filter worst {worst:.2} ms");
    assert!(worst < 100.0, "{worst:.2} ms");
}
