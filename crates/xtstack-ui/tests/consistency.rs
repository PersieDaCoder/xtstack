mod support;

use support::Page;

fn cents(value: f32) -> i32 {
    (value * 100.0).round() as i32
}

fn text_at(page: &Page, wanted: &str, x_min: f32) -> [f32; 4] {
    page.all()
        .into_iter()
        .find(|e| e.text.as_deref() == Some(wanted) && e.rect[0] >= x_min)
        .unwrap_or_else(|| panic!("no text {wanted:?} at x >= {x_min}"))
        .rect
}

#[test]
fn every_rendered_text_uses_a_named_type_role() {
    // Every size / weight / line height / tracking tuple that the design tokens can produce.
    // A stray inline size, an unthemed kit default or a fractional avatar size fails here.
    let allowed = [
        // Host Grotesk: standard copy, medium/strong emphasis, reading prose, compact meta,
        // single-line fields, record titles, the callout heading and the command-palette query.
        (1300, 40000, 2000, 0),
        (1300, 50000, 2000, 0),
        (1300, 60000, 2000, 0),
        (1400, 40000, 2200, 0),
        (1400, 50000, 2200, 0),
        (1200, 40000, 1800, 0),
        (1200, 50000, 1800, 0),
        (1500, 50000, 2200, 0),
        (1300, 40000, 1800, 0),
        (1600, 40000, 2400, 0),
        // Martian Mono: labels, buttons, machine data, code, and the diff's small labels.
        (1100, 40000, 1600, 0),
        (1100, 50000, 1600, 44),
        (1200, 50000, 1600, 36),
        (1100, 40000, 2000, 0),
        (1200, 40000, 1600, 0),
        // Saira display: screens, routes, PR titles, item titles, panel/section titles, figures.
        (3000, 78000, 3600, -30),
        (2400, 78000, 3000, -20),
        (3000, 80000, 3600, -35),
        (2400, 80000, 3000, -25),
        (2400, 76000, 3000, -20),
        (2000, 76000, 2600, -15),
        (2200, 76000, 2800, -15),
        (1400, 76000, 2000, 32),
        (1300, 70000, 1800, 45),
        (2800, 76000, 3200, -40),
        (8800, 76000, 9200, -260),
        (6000, 76000, 6400, -160),
        // Avatar initials: one fixed step per canonical square size (18/20, 22/24, 28, 36).
        (800, 76000, 1000, 0),
        (900, 76000, 1100, 0),
        (1000, 76000, 1200, 0),
        (1300, 76000, 1500, 0),
    ];
    let scenes = [
        "home",
        "work",
        "work-selected",
        "work-missing",
        "work-filter-menu",
        "sprint",
        "sprint-taskboard",
        "query-results",
        "query-tree",
        "query-text",
        "inbox",
        "pr-overview",
        "pr-conflict-overview",
        "item",
        "review",
        "review-changes",
        "review-compose",
        "review-new-push-file",
        "accounts",
        "settings",
        "palette-words",
        "create",
        "keys",
        "bulk",
        "breakdown",
        "delete",
        "submit",
        "pull-review",
        "add-address",
        "add-projects",
        "add-pat",
    ];
    let mut bad = Vec::new();
    for scene in scenes {
        let page = Page::scene(scene, true);
        for e in page.all() {
            let (Some(text), Some(style)) = (e.text.as_deref(), e.text_style.as_ref()) else {
                continue;
            };
            if text.trim().is_empty() {
                continue;
            }
            let metrics = (
                cents(style.size),
                cents(style.weight),
                cents(style.line_height),
                cents(style.tracking),
            );
            if !allowed.contains(&metrics) {
                bad.push(format!(
                    "{scene}: {metrics:?} on {:?} at {}",
                    text.chars().take(28).collect::<String>(),
                    e.path
                ));
            }
        }
    }
    assert!(
        bad.is_empty(),
        "text outside the named type roles:\n{}",
        bad.join("\n")
    );
}

#[test]
fn prose_editors_share_the_reading_rhythm_and_left_edge() {
    let cases = [
        ("item", "DEMO text.", "Description"),
        ("create", "Goal:", "Description"),
        (
            "review-compose",
            "DEMO: is this limit right?",
            "Comment on line 20",
        ),
    ];
    for (scene, body_start, heading) in cases {
        let page = Page::scene(scene, true);
        let input = page
            .all()
            .into_iter()
            .find(|e| e.text.as_deref().is_some_and(|t| t.starts_with(body_start)))
            .unwrap_or_else(|| panic!("{scene}: no text area beginning {body_start:?}"));
        let style = input
            .text_style
            .as_ref()
            .unwrap_or_else(|| panic!("{scene}: no text style"));
        assert_eq!(
            (
                cents(style.size),
                cents(style.line_height),
                cents(style.weight)
            ),
            (1400, 2200, 40000),
            "{scene}: an editor should use BODY_LONG 14/22 regular"
        );
        let heading = text_at(&page, heading, 150.0);
        assert!(
            (input.rect[0] - heading[0]).abs() < 0.6,
            "{scene}: body starts at {}, heading at {} — the editor is inset",
            input.rect[0],
            heading[0]
        );
    }
}

#[test]
fn screen_headers_share_one_baseline() {
    for scene in ["work", "sprint", "inbox", "accounts"] {
        let page = Page::scene(scene, true);
        let title = page
            .get("screen-title")
            .unwrap_or_else(|| panic!("{scene}: missing screen title"));
        assert!(
            (title.rect[1] - 59.0).abs() < 0.6,
            "{scene}: title starts at y={}",
            title.rect[1]
        );
        assert!(
            (title.rect[0] - 160.0).abs() < 0.6,
            "{scene}: title starts at x={}",
            title.rect[0]
        );
    }
    let query = Page::scene("query-results", true);
    let title = query.get("screen-title").unwrap();
    assert!(
        (title.rect[1] - 59.0).abs() < 0.6,
        "Query: title starts at y={}",
        title.rect[1]
    );
    assert_eq!(
        title.rect[0], 401.0,
        "Query sits after its saved-query pane"
    );

    for scene in ["review", "pr-overview"] {
        let page = Page::scene(scene, true);
        let route = page.get("pr-route").unwrap();
        assert!(
            (route.rect[1] - 59.0).abs() < 0.6,
            "{scene}: route starts at y={}",
            route.rect[1]
        );
    }
}

#[test]
fn table_cells_sit_on_the_screen_gutter() {
    for (scene, header) in [("work", "ORG"), ("sprint", "ID"), ("query-results", "ID")] {
        let page = Page::scene(scene, true);
        let title = page.get("screen-title").unwrap().rect;
        let first = text_at(&page, header, 0.0);
        assert!(
            (first[0] - title[0]).abs() < 0.6,
            "{scene}: {header} starts at {}, title at {} — the table is not on the gutter",
            first[0],
            title[0]
        );
    }
}

#[test]
fn home_column_heads_line_up_with_their_values() {
    let page = Page::scene("home", true);
    for (head, value) in [
        ("Approved", "1 of 2"),
        ("Builds", "2/2"),
        ("Threads", "3 open"),
    ] {
        let head = text_at(&page, head, 400.0);
        let value = text_at(&page, value, 400.0);
        assert!(
            (head[0] - value[0]).abs() < 0.6,
            "Home: {head:?} starts at {}, first value at {}",
            head[0],
            value[0]
        );
    }
}

#[test]
fn forms_share_one_row_pitch_and_value_column() {
    let create = Page::scene("create", true);
    let kind = create.get("create-kind").unwrap().rect;
    let title = create.get("create-title").unwrap().rect;
    assert!(
        (kind[0] - title[0]).abs() < 0.6,
        "Type and Title start at different x: {kind:?} {title:?}"
    );
    assert!(
        (kind[2] - title[2]).abs() < 0.6,
        "Type underline is shorter than the field column: {kind:?} {title:?}"
    );
    assert!(
        kind[2] > 500.0,
        "Type should span the full form column, got {}",
        kind[2]
    );

    let create_label = text_at(&create, "Type", 370.0);
    let create_value = text_at(&create, "Task", 500.0);
    let create_title_label = text_at(&create, "Title", 370.0);
    assert!(
        ((create_title_label[1] - create_label[1]) - 34.0).abs() < 0.6,
        "Create rows should have a 34px pitch: Type at {}, Title at {}",
        create_label[1],
        create_title_label[1]
    );

    let item = Page::scene("item", true);
    let state_label = text_at(&item, "State", 1000.0);
    let assignee_label = text_at(&item, "Assignee", 1000.0);
    let sprint_label = text_at(&item, "Sprint", 1000.0);
    let sprint_control = item.get("pick-sprint").unwrap().rect;
    let sprint_value = text_at(&item, "Compass\\Sprint 42", 1000.0);
    assert!(
        ((assignee_label[1] - state_label[1]) - 34.0).abs() < 0.6,
        "Item fact rows should have a 34px pitch"
    );
    assert!(
        ((sprint_label[1] - assignee_label[1]) - 34.0).abs() < 0.6,
        "Item fact rows drifted: {state_label:?} {assignee_label:?} {sprint_label:?}"
    );
    assert!(
        (sprint_control[0] - sprint_label[0] - (title[0] - create_label[0])).abs() < 0.6,
        "Create and Item facts put their controls at different offsets: create {}, item {}",
        title[0] - create_label[0],
        sprint_control[0] - sprint_label[0]
    );
    assert!(
        (sprint_value[0] - sprint_label[0] - (create_value[0] - create_label[0])).abs() < 0.6,
        "The rendered values are not aligned to the same column"
    );
}

#[test]
fn footers_use_the_shared_info_and_action_heights() {
    for (scene, key, expected) in [
        ("home", "home-foot", 32.0),
        ("work", "work-foot", 32.0),
        ("inbox", "inbox-foot", 32.0),
        ("accounts", "accounts-foot", 32.0),
        ("sprint", "sprint-foot", 32.0),
        ("query-results", "query-foot", 32.0),
        ("item", "item-foot", 48.0),
        ("review", "draft-bar", 48.0),
    ] {
        let page = Page::scene(scene, true);
        let rect = page
            .get(key)
            .unwrap_or_else(|| panic!("{scene}: missing {key}"))
            .rect;
        assert!(
            (rect[3] - expected).abs() < 0.6,
            "{scene}: {key} is {}px, expected {expected}px",
            rect[3]
        );
    }
}

#[test]
fn taskboard_cards_keep_one_height_per_structure() {
    let page = Page::scene("sprint-taskboard", true);
    let height = |key: &str| {
        page.get(key)
            .unwrap_or_else(|| panic!("no card {key}"))
            .rect[3]
    };
    assert_eq!(
        height("card-north-demo/1064"),
        height("card-north-demo/1113"),
        "single-line cards with and without an avatar should match"
    );
    assert_eq!(
        height("card-north-demo/1006"),
        height("card-north-demo/1031"),
        "two-line cards with and without an avatar should match"
    );
}

#[test]
fn inbox_columns_share_a_left_edge_and_accounts_stays_last() {
    let page = Page::scene("inbox", true);
    let lefts: Vec<f32> = page
        .all()
        .into_iter()
        .filter(|e| e.key.as_deref() == Some("updated") && e.help.is_some())
        .map(|e| e.rect[0])
        .collect();
    assert!(
        lefts.len() > 2,
        "expected several inbox rows, got {}",
        lefts.len()
    );
    let min = lefts.iter().copied().fold(f32::INFINITY, f32::min);
    let max = lefts.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    assert!(
        max - min < 0.6,
        "Updated values start at different x positions: {min}..{max}"
    );

    let count = page.get("pr-count").unwrap().rect;
    let account = page.get("account").unwrap().rect;
    assert!(
        count[0] + count[2] < account[0],
        "the count should sit before the account chip"
    );
}

#[test]
fn settings_helpers_share_the_control_column() {
    let page = Page::scene("settings", true);
    let compact = page.get("table-density-compact").unwrap().rect;
    let tabs = page.get("table-tab-work").unwrap().rect;
    let hint = page.get("density-hint").unwrap().rect;
    let font = page.get("font-sample").unwrap().rect;
    assert!(
        (compact[0] - 404.0).abs() < 0.6,
        "density pills start at {}",
        compact[0]
    );
    assert!(
        (tabs[0] - compact[0]).abs() < 0.6,
        "table tabs start at {}",
        tabs[0]
    );
    assert!(
        (hint[0] - compact[0]).abs() < 0.6,
        "density hint starts at {}, pills at {}",
        hint[0],
        compact[0]
    );
    assert!(
        (font[0] - compact[0]).abs() < 0.6,
        "font sample starts at {}, pills at {}",
        font[0],
        compact[0]
    );
}
