mod support;

use support::Page;
use xtstack_ui::app::PrPage;
use xtstack_ui::theme::tone;

fn inside(outer: [f32; 4], inner: [f32; 4]) -> bool {
    inner[0] >= outer[0] - 0.5
        && inner[1] >= outer[1] - 0.5
        && inner[0] + inner[2] <= outer[0] + outer[2] + 0.5
        && inner[1] + inner[3] <= outer[1] + outer[3] + 0.5
}

#[test]
fn rail_carries_the_xt_mark_and_fills_the_active_row() {
    for dark in [true, false] {
        let page = Page::scene("pr-overview", dark);
        let brand = page.get("brand").unwrap_or_else(|| panic!("dark={dark}: no XT brand mark on the rail"));
        let rail = page.get("rail").unwrap();
        assert!(inside(rail.rect, brand.rect), "dark={dark}: brand {:?} outside rail {:?}", brand.rect, rail.rect);
        assert!(brand.rect[3] >= 28.0 && brand.rect[3] <= 48.0, "dark={dark}: brand is not a rail mark: {:?}", brand.rect);

        let active = page.get("rail-prs").unwrap();
        let fill = tone(dark).ink.alpha(if dark { 0.10 } else { 0.06 });
        assert_eq!(active.fill.hex(), fill.hex(), "dark={dark}: the active row has no fill");
        assert_eq!(active.radius, 8.0, "dark={dark}");
        assert_eq!(page.get("rail-home").unwrap().fill.a, 0.0, "dark={dark}: a second row looks active");
        let text = page.under("rail");
        let at: Vec<usize> = ["Search", "Home", "Work", "PRs", "Sprint", "Query", "Board", "Repos", "Projects"]
            .iter()
            .map(|name| text.lines().position(|l| l == *name).unwrap_or_else(|| panic!("dark={dark}: no {name} in {text:?}")))
            .collect();
        assert!(at.is_sorted(), "dark={dark}: the order of the rail changed: {text:?}");
        assert!(!text.lines().any(|l| l == "Bots" || l == "Skills"), "dark={dark}: a disabled group shows: {text:?}");
    }
}

#[test]
fn a_collapsed_rail_keeps_its_mark_without_text() {
    let mut page = Page::demo();
    assert!(page.get("brand").is_some());
    page.click("sidebar-toggle");
    assert_eq!(page.under("rail"), "");
    assert!(page.get("brand").is_some(), "collapsing the rail dropped the XT mark");
    assert_eq!(page.get("rail").unwrap().rect[2], 48.0);
}

#[test]
fn review_header_carries_a_route_tag_and_title_without_overlap() {
    for dark in [true, false] {
        for scale in [100, 110, 125] {
            let mut page = Page::scene_at("pr-overview", dark, (1100.0, 640.0));
            page.set_scale(scale);
            let head = page.get("review-head").unwrap().rect;
            let route = page.get("pr-route").unwrap_or_else(|| panic!("dark={dark} {scale}%: no route tag"));
            let title = page.get("pr-title").unwrap_or_else(|| panic!("dark={dark} {scale}%: no PR title"));
            let pr = page.rt.state.open_pr.as_ref().unwrap();
            let meta = page.get("pr-meta").unwrap();
            assert_eq!(route.text.as_deref(), Some(format!("#{}", pr.id).as_str()), "dark={dark} {scale}%: route tag text");
            assert!(inside(head, route.rect), "dark={dark} {scale}%: route {:?} outside head {head:?}", route.rect);
            assert!(inside(head, title.rect), "dark={dark} {scale}%: title {:?} outside head {head:?}", title.rect);
            assert!(
                route.rect[0] + route.rect[2] <= title.rect[0] + 0.5,
                "dark={dark} {scale}%: route {:?} overlaps title {:?}",
                route.rect,
                title.rect
            );
            assert!(title.rect[2] > 220.0, "dark={dark} {scale}%: title is squeezed to {:?}", title.rect);
            assert!(title.rect[1] + title.rect[3] <= head[1] + head[3] + 0.5, "dark={dark} {scale}%: title leaves the head");
            assert_eq!(route.text_color.map(|c| c.hex()), Some(tone(dark).marker.hex()), "dark={dark} {scale}%: route tag colour");
            assert_eq!(title.text_color.map(|c| c.hex()), Some(tone(dark).ink.hex()), "dark={dark} {scale}%: title colour");
            assert!(
                meta.text.as_deref().is_some_and(|t| t.contains(&pr.author) || t.contains("Robin Demo")),
                "dark={dark} {scale}%: meta text {:?}",
                meta.text
            );
            assert!(page.overflows().is_empty(), "dark={dark} {scale}%: {:?}", page.overflows());
        }
    }
}

#[test]
fn review_pages_are_underline_tabs_with_the_same_keys() {
    let mut page = Page::scene("pr-overview", true);
    let tabs = page.get("pr-page").unwrap();
    assert_eq!(tabs.role, "tablist");
    for (key, name) in [("page-overview", "Overview"), ("page-files", "Files"), ("page-activity", "Activity")] {
        let tab = page.get(key).unwrap_or_else(|| panic!("no {key}"));
        assert_eq!(tab.role, "tab", "{key} is not a tab");
        assert!(tab.label.as_deref().is_some_and(|l| l.starts_with(name)), "{key} label {:?}", tab.label);
        assert!(inside(tabs.rect, tab.rect), "{key} {:?} outside tab row {:?}", tab.rect, tabs.rect);
    }
    page.click("page-files");
    assert_eq!(page.rt.state.pulls.page, PrPage::Files);
    assert!(page.has("tree-pane") && page.has("diff-pane"));
    page.click("page-activity");
    assert_eq!(page.rt.state.pulls.page, PrPage::Activity);
    assert!(page.has("pr-activity"));
    page.click("page-overview");
    assert_eq!(page.rt.state.pulls.page, PrPage::Overview);
    assert!(page.has("pr-overview"));
}

#[test]
fn overview_sections_keep_their_rules() {
    let page = Page::scene("pr-overview", true);
    let comments = page.under("pr-comments-head");
    assert!(comments.contains("Comments") && comments.contains("4 threads, 3 open"), "{comments}");
    let reviewers = page.get("pr-reviewers").unwrap();
    assert_eq!(reviewers.radius, 12.0, "the reviewers are a card");
    assert!(reviewers.border_color.is_some(), "reviewer field has no hairline");
    let main = page.get("pr-main").unwrap();
    let description = page.get("pr-description").unwrap();
    assert!(inside(main.rect, description.rect), "description escaped the main column");
}

#[test]
fn a_long_title_truncates_inside_the_header_and_keeps_its_full_tooltip() {
    for dark in [true, false] {
        let mut page = Page::scene_at("pr-overview", dark, (1100.0, 640.0));
        let long = "Serve every remaining school profile, staff search and Graph v2 identity path from the core platform adapter without changing a single v1 response shape".to_owned();
        let expected = long.clone();
        page.rt.update(move |s, _| {
            if let Some(pr) = s.open_pr.as_mut() {
                pr.title = long.clone();
            }
            if let Some(overview) = s.pulls.overview.as_mut() {
                overview.pr.title = long;
            }
        });
        page.set_scale(125);
        let head = page.get("review-head").unwrap().rect;
        let route = page.get("pr-route").unwrap();
        let title = page.get("pr-title").unwrap();
        assert!(inside(head, title.rect), "dark={dark}: long title {:?} escaped {head:?}", title.rect);
        assert!(
            title.rect[2] > 0.0 && route.rect[0] + route.rect[2] <= title.rect[0] + 0.5,
            "dark={dark}: long title collided with the route tag"
        );
        assert_eq!(title.help.as_deref(), Some(expected.as_str()), "dark={dark}: the full title is not in the tooltip");
        assert!(page.overflows().is_empty(), "dark={dark}: {:?}", page.overflows());
    }
}

#[test]
fn secondary_actions_are_quiet_text_while_decisions_keep_their_pill_outline() {
    let page = Page::scene("review-thread", true);
    let t = tone(true);
    let color = |key: &str| {
        let button = page.get(key).unwrap_or_else(|| panic!("no {key}"));
        let prefix = format!("{}/", button.path);
        page.all()
            .into_iter()
            .filter(|e| e.path.starts_with(&prefix) && e.text.as_deref().is_some_and(|t| !t.trim().is_empty()))
            .find_map(|e| e.text_color.map(|c| c.hex()))
    };
    assert_eq!(color("reply-1").as_deref(), Some(t.second.hex().as_str()), "Reply should be a quiet secondary action");
    assert_eq!(color("thread-status-1").as_deref(), Some(t.second.hex().as_str()), "Status should be a quiet secondary action");
    assert_eq!(color("thread-quick-1").as_deref(), Some(t.ink.hex().as_str()), "Resolve should keep its decision outline ink");
    assert_eq!(
        color("overview-comment").as_deref(),
        Some(t.ink.hex().as_str()),
        "Comment on pull request should keep its decision outline ink"
    );
}
