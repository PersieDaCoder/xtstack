mod support;

use rune::{Key, Mods, TextEdit};
use support::Page;
use xtstack_core::store::{Settings, TableDensity, TablePrefs, TableSettings};
use xtstack_ui::app::{App, Mode, Screen, Stored, TableTab};

fn open_work_settings() -> Page {
    let mut page = Page::scene("work", true);
    page.click("settings-open");
    page
}

fn close_settings(page: &mut Page) {
    page.press(Key::Escape, Mods::default());
    assert!(!page.has("settings-body"));
}

fn header_rect(page: &Page, key: &str) -> [f32; 4] {
    page.all()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key) && e.role == "columnheader")
        .unwrap_or_else(|| panic!("no {key} column header"))
        .rect
}

#[test]
fn work_columns_menu_toggles_columns_and_stays_open() {
    let mut page = Page::scene("work", true);
    for key in ["org", "id", "type", "title", "assignee", "state", "changed"] {
        assert!(page.get(key).is_some(), "missing Work column {key}");
    }
    page.click("work-columns");
    assert!(
        page.has("column-type") && page.has("column-changed"),
        "the Columns menu did not open"
    );
    assert!(
        !page.has("column-id") && !page.has("column-title"),
        "identity columns must not be offered as toggles"
    );
    assert!(
        !page.has("column-missing-plan"),
        "Missing plan is not active while the missing-plan filter is off"
    );

    page.click("column-type");
    assert!(
        page.get("type").is_none(),
        "Type stayed in the table after unchecking it"
    );
    assert!(
        page.has("column-type"),
        "the menu should stay open for several toggles"
    );
    assert!(
        page.rt
            .state
            .dash
            .settings
            .tables
            .work
            .hidden
            .contains("type")
    );

    page.click("column-assignee");
    assert!(page.get("assignee").is_none());
    assert!(
        page.has("column-state"),
        "the menu closed or lost its other rows"
    );
    page.press(Key::Escape, Mods::default());
    assert!(
        !page.has("column-state"),
        "Escape did not close the Columns menu"
    );

    page.click("work-columns");
    page.click("columns-show-all");
    assert!(
        page.get("type").is_some() && page.get("assignee").is_some(),
        "Show all columns did not restore the list"
    );
    assert!(
        !page.has("columns-show-all"),
        "Show all columns should close the menu"
    );
    assert!(page.rt.state.dash.settings.tables.work.hidden.is_empty());
}

#[test]
fn work_menu_swaps_missing_plan_for_changed_with_the_filter() {
    let mut page = Page::scene("work-missing", true);
    assert!(page.get("missing").is_some() && page.get("changed").is_none());
    page.click("work-columns");
    assert!(
        page.has("column-missing-plan") && !page.has("column-changed"),
        "the quick menu must match the active filter's columns"
    );
    page.click("column-missing-plan");
    assert!(
        page.get("missing").is_none(),
        "Missing plan stayed after unchecking it"
    );
    assert!(
        page.get("id").is_some() && page.get("title").is_some(),
        "identity columns must remain"
    );
}

#[test]
fn work_columns_menu_matches_the_project_scope_and_org_stays_configurable() {
    let mut page = Page::scene("project-work", true);
    assert!(
        page.get("org").is_none(),
        "Org is hidden while one project is selected"
    );
    assert!(
        page.under("work-columns").contains("Columns 6"),
        "{}",
        page.under("work-columns")
    );
    page.click("work-columns");
    assert!(
        !page.has("column-org"),
        "Org is not offered while it is outside the current scope"
    );
    assert!(page.has("column-type"));
    page.press(Key::Escape, Mods::default());

    page.click("settings-open");
    assert!(
        !page.disabled("table-col-work-org"),
        "Org stays configurable from Settings"
    );
    page.click_scrolled("table-col-work-org");
    close_settings(&mut page);
    assert!(
        page.rt
            .state
            .dash
            .settings
            .tables
            .work
            .hidden
            .contains("org")
    );
    assert!(
        page.get("org").is_none(),
        "Org hidden in Settings must stay hidden"
    );

    page.click("work-columns");
    assert!(
        !page.has("column-org"),
        "Org is still outside this project scope"
    );
    assert!(
        !page.disabled("columns-show-all"),
        "Show all must still clear a context-hidden preference"
    );
    page.click("columns-show-all");
    assert!(
        !page
            .rt
            .state
            .dash
            .settings
            .tables
            .work
            .hidden
            .contains("org"),
        "Show all did not clear the hidden Org preference"
    );
}

#[test]
fn taskboard_has_no_columns_control_but_settings_keeps_the_backlog_preferences() {
    let page = Page::scene("sprint-taskboard", true);
    assert!(
        !page.has("sprint-columns"),
        "the taskboard has cards, not table columns"
    );
    let mut settings = open_work_settings();
    settings.click_scrolled("table-tab-sprint");
    assert!(settings.has("table-col-sprint-remaining"));
}

#[test]
fn columns_menu_never_offers_to_hide_id_or_title() {
    let mut page = Page::scene("sprint", true);
    page.click("sprint-columns");
    assert!(page.has("column-assigned-to") && page.has("column-remaining"));
    assert!(!page.has("column-id") && !page.has("column-title"));
    for key in ["column-assigned-to", "column-remaining"] {
        page.click(key);
    }
    assert!(
        page.get("System.AssignedTo").is_none()
            && page
                .get("Microsoft.VSTS.Scheduling.RemainingWork")
                .is_none()
    );
    assert!(
        page.get("System.Id").is_some() && page.get("System.Title").is_some(),
        "Sprint identity columns must stay"
    );
    page.press(Key::Escape, Mods::default());
    assert!(
        page.rt.state.dash.settings.tables.work.hidden.is_empty(),
        "Sprint choices must not leak into Work"
    );
    assert!(
        page.rt
            .state
            .dash
            .settings
            .tables
            .sprint
            .hidden
            .contains("System.AssignedTo")
    );
}

#[test]
fn table_settings_toggle_density_visibility_and_reset() {
    let mut page = open_work_settings();
    assert!(
        page.has("table-tab-work") && page.has("table-tab-sprint") && page.has("table-tab-query")
    );
    assert_eq!(
        page.rt.state.settings.as_ref().map(|form| form.table),
        Some(TableTab::Work)
    );

    page.click_scrolled("table-col-work-type");
    page.click_scrolled("table-col-work-assignee");
    assert!(
        !page.has("type") && !page.has("assignee"),
        "Settings changes should apply behind the dialog"
    );
    assert!(
        page.rt
            .state
            .dash
            .settings
            .tables
            .work
            .hidden
            .contains("type")
    );
    assert!(
        page.rt
            .state
            .dash
            .settings
            .tables
            .work
            .hidden
            .contains("assignee")
    );
    let count = page.under("table-count");
    assert!(count.contains("4 of 6 optional columns shown"), "{count}");

    page.click_scrolled("table-density-compact");
    assert_eq!(
        page.rt.state.dash.settings.tables.density,
        TableDensity::Compact
    );
    assert!(!page.disabled("table-reset"));
    page.click_scrolled("table-reset");
    assert!(page.rt.state.dash.settings.tables.work.hidden.is_empty());
    assert!(page.has("type") && page.has("assignee"));
    assert!(
        page.disabled("table-reset"),
        "Reset should be disabled again after resetting"
    );
    close_settings(&mut page);

    let id = page.rt.state.item_key(0);
    assert!(
        (page.get("id").unwrap().rect[3] - 44.0).abs() < 0.5,
        "Compact header height"
    );
    assert!(
        (page.get(&id).unwrap().rect[3] - 44.0).abs() < 0.5,
        "Compact row height"
    );
    assert_eq!(
        page.rt.state.dash.settings.tables.density,
        TableDensity::Compact
    );
}

#[test]
fn table_column_order_can_be_changed_and_reset_in_settings() {
    let mut page = open_work_settings();
    assert!(
        page.disabled("table-up-work-org"),
        "the first column cannot move up"
    );
    assert!(
        page.disabled("table-down-work-missing-plan"),
        "the last column cannot move down"
    );
    page.click_scrolled("table-up-work-type");
    assert_eq!(
        page.rt
            .state
            .dash
            .settings
            .tables
            .work
            .order
            .first()
            .map(String::as_str),
        Some("org")
    );
    assert_eq!(
        page.rt
            .state
            .dash
            .settings
            .tables
            .work
            .order
            .get(1)
            .map(String::as_str),
        Some("type")
    );
    assert_eq!(
        page.rt
            .state
            .dash
            .settings
            .tables
            .work
            .order
            .get(2)
            .map(String::as_str),
        Some("id")
    );
    page.click_scrolled("table-down-work-type");
    assert!(
        page.disabled("table-reset"),
        "moving a column away and back should count as the default order"
    );
    assert_eq!(
        page.rt.state.dash.settings.tables.work.order,
        [
            "org", "id", "type", "title", "assignee", "state", "changed", "missing"
        ],
        "moving Type down again should restore the canonical order"
    );
    page.click_scrolled("table-up-work-type");
    close_settings(&mut page);
    assert!(
        page.get("type").unwrap().rect[0] < page.get("id").unwrap().rect[0],
        "Type should sit before ID after moving it up"
    );

    page.click("settings-open");
    page.click_scrolled("table-reset");
    close_settings(&mut page);
    assert!(
        page.get("id").unwrap().rect[0] < page.get("type").unwrap().rect[0],
        "Reset did not restore the default order"
    );
}

#[test]
fn header_reorder_callbacks_fold_into_saved_order_without_losing_hidden_columns() {
    let mut page = Page::scene("work", true);
    page.rt.update(|s, _| {
        s.set_table_column(Screen::Work, "type", false);
        s.table
            .set_column_order(["title", "org", "id", "assignee", "state", "changed"]);
        s.table_reordered(Screen::Work);
    });
    let saved: Vec<String> = [
        "title", "org", "type", "id", "assignee", "state", "changed", "missing",
    ]
    .map(str::to_owned)
    .to_vec();
    assert_eq!(
        page.rt.state.dash.settings.tables.work.order, saved,
        "the hidden Type slot and auto-dropped Missing slot must survive a header drag"
    );
    assert_eq!(
        page.rt.state.table.column_order(),
        saved.as_slice(),
        "the live table state must keep the full merged order too"
    );
    page.rt
        .update(|s, _| s.set_table_column(Screen::Work, "type", true));
    page.settle();
    let (org, kind, id) = (
        page.get("org").unwrap().rect[0],
        page.get("type").unwrap().rect[0],
        page.get("id").unwrap().rect[0],
    );
    assert!(
        org < kind && kind < id,
        "a re-shown column should return to its saved slot: org={org}, type={kind}, id={id}"
    );

    let mut query = Page::scene("query-results", true);
    query.rt.update(|s, _| {
        let moved = [
            "System.Title",
            "System.Id",
            "System.WorkItemType",
            "System.State",
            "System.AssignedTo",
            "Microsoft.VSTS.Scheduling.RemainingWork",
        ];
        s.queries.table.set_column_order(moved);
        s.table_reordered(Screen::Query);
    });
    assert_eq!(
        query.rt.state.queries.columns,
        [
            "System.Title",
            "System.Id",
            "System.WorkItemType",
            "System.State",
            "System.AssignedTo",
            "Microsoft.VSTS.Scheduling.RemainingWork"
        ],
        "a Query header drag should update the query's column order"
    );

    // With all 16 Query columns enabled, only a subset fits; a drag must keep the folded columns
    // in their slots instead of deleting them from the query projection.
    let mut folded = Page::scene("query-results", true);
    folded.rt.update(|s, _| {
        s.show_all_table_columns(Screen::Query);
        let moved = [
            "System.Title",
            "System.Id",
            "System.WorkItemType",
            "System.State",
            "System.AssignedTo",
            "Microsoft.VSTS.Scheduling.RemainingWork",
        ];
        s.queries.table.set_column_order(moved);
        s.table_reordered(Screen::Query);
    });
    let columns = &folded.rt.state.queries.columns;
    assert_eq!(
        columns.len(),
        16,
        "a header drag removed folded columns: {columns:?}"
    );
    assert_eq!(
        columns,
        &[
            "System.Title",
            "System.Id",
            "System.WorkItemType",
            "System.State",
            "System.AssignedTo",
            "System.TeamProject",
            "System.IterationPath",
            "System.AreaPath",
            "System.Tags",
            "Microsoft.VSTS.Common.Priority",
            "Microsoft.VSTS.Scheduling.RemainingWork",
            "Microsoft.VSTS.Scheduling.OriginalEstimate",
            "Microsoft.VSTS.Scheduling.StartDate",
            "Microsoft.VSTS.Scheduling.FinishDate",
            "System.ChangedDate",
            "System.CreatedDate"
        ],
        "moved columns should fill their old slots while folded columns keep theirs"
    );
    assert_eq!(
        folded.rt.state.queries.table.column_order(),
        columns.as_slice(),
        "the live Query state needs the full order so folded columns return to their slots"
    );
}

#[test]
fn query_columns_menu_and_settings_edit_the_current_query() {
    let mut page = Page::scene("query-results", true);
    page.click("query-columns");
    assert!(page.has("column-tags") && page.has("column-priority"));
    assert!(
        !page.has("column-id") && !page.has("column-title"),
        "Query identity columns are locked"
    );
    page.click("column-tags");
    assert!(
        page.says("TAGS"),
        "Tags was added to the query columns but not to the table"
    );
    assert!(
        page.rt
            .state
            .queries
            .columns
            .iter()
            .any(|column| column == "System.Tags")
    );
    assert!(
        page.has("column-tags"),
        "the Query Columns menu should stay open"
    );
    page.press(Key::Escape, Mods::default());

    page.click("settings-open");
    assert_eq!(
        page.rt.state.settings.as_ref().map(|form| form.table),
        Some(TableTab::Query),
        "Settings should open on the current table"
    );
    assert!(
        page.has("table-col-query-tags"),
        "the Query Settings tab was not shown"
    );
    page.click_scrolled("table-col-query-tags");
    assert!(
        !page
            .rt
            .state
            .queries
            .columns
            .iter()
            .any(|column| column == "System.Tags")
    );
    close_settings(&mut page);
    assert!(
        !page.says("TAGS"),
        "hiding Tags in Settings did not remove the column"
    );
    assert!(
        page.get("System.Id").is_some() && page.get("System.Title").is_some(),
        "Query identity columns must remain"
    );
}

#[test]
fn query_settings_show_all_and_reset_the_query_projection() {
    let mut page = Page::scene("query-results", true);
    page.click("settings-open");
    assert_eq!(page.rt.state.queries.columns.len(), 6);
    let count = page.under("table-count");
    assert!(count.contains("4 of 14 optional columns shown"), "{count}");
    page.click_scrolled("table-show-all");
    assert_eq!(
        page.rt.state.queries.columns.len(),
        16,
        "Show all should include every query field"
    );
    assert!(
        page.under("table-count")
            .contains("14 of 14 optional columns shown")
    );
    page.click_scrolled("table-reset");
    assert_eq!(page.rt.state.queries.columns.len(), 6);
    assert!(
        !page
            .rt
            .state
            .queries
            .columns
            .iter()
            .any(|column| column == "System.Tags")
    );
    close_settings(&mut page);
    assert!(
        page.says("ID") && page.says("TYPE") && page.says("TITLE"),
        "the default query columns did not come back"
    );
}

#[test]
fn query_columns_are_locked_while_showing_wiql_text() {
    let mut page = Page::scene("query-text", true);
    let before = page.rt.state.queries.columns.clone();
    let text = page.rt.state.queries.text.text.clone();
    assert!(
        !page.has("query-columns"),
        "the Query Columns control should hide while WIQL text is shown"
    );
    assert!(
        !page.has("query-shape"),
        "the shape control should hide while WIQL text is shown"
    );
    page.rt.update(|s, _| {
        s.queries
            .table
            .set_column_order(["System.Title", "System.Id"]);
        s.table_reordered(Screen::Query);
    });
    assert_eq!(
        page.rt.state.queries.columns, before,
        "a header drag overwrote Query columns while WIQL text was shown"
    );
    assert_eq!(
        page.rt.state.queries.text.text, text,
        "a header drag overwrote WIQL text"
    );
    page.click("settings-open");
    assert_eq!(
        page.rt.state.settings.as_ref().map(|form| form.table),
        Some(TableTab::Query)
    );
    assert!(
        page.disabled("table-col-query-tags"),
        "Query columns must not edit the query while its WIQL text is shown"
    );
    assert!(page.disabled("table-show-all") && page.disabled("table-reset"));
    assert!(
        page.under("table-hint").contains("WIQL text is shown"),
        "{}",
        page.under("table-hint")
    );
    page.rt
        .update(|s, _| s.set_table_column(Screen::Query, "System.Tags", true));
    page.rt.update(|s, _| s.reset_table_layout(Screen::Query));
    assert_eq!(
        page.rt.state.queries.columns, before,
        "a guarded column edit changed the query"
    );
    assert_eq!(
        page.rt.state.queries.text.text, text,
        "WIQL text was overwritten from Settings"
    );
    assert!(page.rt.state.queries.show_text, "the WIQL view must stay");

    page.rt.update(|s, _| {
        s.queries.text = TextEdit::new("SELECT");
        s.queries.text_changed();
    });
    page.settle();
    assert!(
        page.rt.state.queries.text_only.is_some(),
        "the broken WIQL text should be reported"
    );
    assert!(
        page.disabled("table-col-query-tags"),
        "columns must stay locked while WIQL text is broken"
    );
    assert!(
        page.under("table-hint").contains("has a problem"),
        "{}",
        page.under("table-hint")
    );
    page.rt
        .update(|s, _| s.set_table_column(Screen::Query, "System.Tags", true));
    assert_eq!(
        page.rt.state.queries.text.text, "SELECT",
        "broken WIQL text was overwritten from Settings"
    );
}

#[test]
fn table_preferences_round_trip_and_reapply_on_restore() {
    let mut page = open_work_settings();
    page.click_scrolled("table-col-work-type");
    page.click_scrolled("table-density-compact");
    page.click_scrolled("table-up-work-assignee");
    page.rt
        .update(|s, _| s.table_resized(Screen::Work, &[("id", 93.0)]));
    page.rt
        .update(|s, _| s.table_resized(Screen::Query, &[("System.Title", 280.0)]));
    page.settle();
    let settings = page.rt.state.dash.settings.clone();
    assert_eq!(settings.tables.density, TableDensity::Compact);
    assert!(settings.tables.work.hidden.contains("type"));
    assert_eq!(settings.tables.work.widths.get("id"), Some(&93.0));

    let mut next = App::empty(Mode::Live);
    next.restore(Stored {
        settings: settings.clone(),
        ..Stored::default()
    });
    assert_eq!(next.dash.settings.tables, settings.tables);
    assert_eq!(
        next.table.column_width("id"),
        Some(93.0),
        "the saved ID width was not applied to the table state"
    );
    assert_eq!(
        next.queries.table.column_width("System.Title"),
        Some(280.0),
        "the saved Query width was not applied"
    );
    assert!(
        !next.table.column_order().is_empty(),
        "the saved Work order was not applied"
    );

    let mut reopened = Page::scene("work", true);
    let restored = settings.clone();
    reopened.rt.update(move |s, _| {
        s.restore(Stored {
            settings: restored,
            ..Stored::default()
        })
    });
    reopened.settle();
    assert!(
        reopened.get("type").is_none() && reopened.get("assignee").is_some(),
        "hidden columns should stay hidden after restart"
    );
    assert!(
        (reopened.get("id").unwrap().rect[2] - 93.0).abs() < 0.5,
        "the saved ID width should apply on restart"
    );
    assert!(
        (reopened.get("id").unwrap().rect[3] - 44.0).abs() < 0.5,
        "the saved Compact density should apply on restart"
    );

    let encoded = serde_json::to_string(&settings).unwrap();
    let decoded: Settings = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded.tables, settings.tables);
    let old: Settings = serde_json::from_str(r#"{"sidebar_open":true}"#).unwrap();
    assert_eq!(old.tables, TableSettings::default());
    assert_eq!(old.tables.density, TableDensity::Comfortable);
}

#[test]
fn old_settings_without_tables_keep_the_comfortable_default() {
    let settings: Settings = serde_json::from_str(r#"{"emails":[],"sidebar_open":true}"#).unwrap();
    assert_eq!(settings.tables.density, TableDensity::Comfortable);
    assert!(settings.tables.work.hidden.is_empty());
    assert!(settings.tables.sprint.order.is_empty());
    let prefs: TablePrefs =
        serde_json::from_str(r#"{"hidden":["type"],"widths":{"id":90.0}}"#).unwrap();
    assert!(prefs.hidden.contains("type"));
    assert_eq!(prefs.widths.get("id"), Some(&90.0));
}

#[test]
fn double_click_width_reset_forgets_the_saved_override() {
    let mut page = Page::scene("work", true);
    page.rt.update(|s, _| {
        s.table.set_column_width("id", 93.0);
        s.table_resized(Screen::Work, &[("id", 93.0)]);
    });
    assert_eq!(page.rt.state.table.column_width("id"), Some(93.0));
    page.rt
        .update(|s, _| s.table_width_reset(Screen::Work, "id"));
    page.settle();
    assert_eq!(
        page.rt.state.table.column_width("id"),
        None,
        "the live width should return to its declared value"
    );
    assert!(
        !page
            .rt
            .state
            .dash
            .settings
            .tables
            .work
            .widths
            .contains_key("id"),
        "the saved width must be forgotten too"
    );
}

#[test]
fn empty_columns_are_impossible_from_settings_and_density_reaches_every_table() {
    let mut page = Page::scene("work", true);
    page.click("settings-open");
    for key in [
        "table-col-work-org",
        "table-col-work-type",
        "table-col-work-assignee",
        "table-col-work-state",
        "table-col-work-changed",
    ] {
        page.click_scrolled(key);
    }
    assert!(
        page.get("id").is_some() && page.get("title").is_some(),
        "identity columns must survive hiding every optional column"
    );
    close_settings(&mut page);
    assert!(page.get("id").is_some() && page.get("title").is_some());
    assert!(page.get("org").is_none() && page.get("type").is_none() && page.get("state").is_none());

    page.rt
        .update(|s, _| s.set_table_density(TableDensity::Compact));
    page.settle();
    assert!((page.get("id").unwrap().rect[3] - 44.0).abs() < 0.5);

    for scene in ["work", "sprint", "query-results"] {
        let mut view = Page::scene(scene, true);
        view.rt
            .update(|s, _| s.set_table_density(TableDensity::Compact));
        view.settle();
        assert!(
            view.overflows().is_empty(),
            "{scene} Compact: {:?}",
            view.overflows()
        );
        view.rt
            .update(|s, _| s.set_table_density(TableDensity::Spacious));
        view.settle();
        assert!(
            view.overflows().is_empty(),
            "{scene} Spacious: {:?}",
            view.overflows()
        );
    }
}

#[test]
fn density_scale_is_visible_in_every_table_and_in_settings() {
    let expected = [
        (TableDensity::Compact, "Compact", 44.0_f32, 44.0_f32),
        (TableDensity::Comfortable, "Comfortable", 60.0_f32, 48.0_f32),
        (TableDensity::Spacious, "Spacious", 80.0_f32, 56.0_f32),
    ];

    // A fresh install now opens with the roomier Comfortable rows, while Compact stays the
    // original 44 px table density.
    let fresh = Page::scene("work", true);
    assert_eq!(
        fresh.rt.state.dash.settings.tables.density,
        TableDensity::Comfortable
    );
    let id = fresh.rt.state.item_key(0);
    assert!(
        (fresh.get(&id).unwrap().rect[3] - 60.0).abs() < 0.5,
        "fresh Comfortable rows should be 60 px"
    );
    let header = header_rect(&fresh, "title");
    assert!(
        (header[3] - 48.0).abs() < 0.5,
        "fresh Comfortable header should be 48 px, got {header:?}"
    );

    for (density, name, row_h, header_h) in expected {
        let mut settings = open_work_settings();
        settings.click_scrolled(&format!("table-density-{}", name.to_lowercase()));
        let hint = settings.under("density-hint");
        assert!(
            hint.contains(name)
                && hint.contains(&format!("{row_h:.0} px rows"))
                && hint.contains(&format!("{header_h:.0} px header")),
            "{name}: Settings hint should name the real height: {hint}"
        );
        assert_eq!(settings.rt.state.dash.settings.tables.density, density);
        close_settings(&mut settings);

        let mut work = Page::scene("work", true);
        work.rt.update(move |s, _| s.set_table_density(density));
        work.settle();
        let id = work.rt.state.item_key(0);
        assert!(
            (header_rect(&work, "title")[3] - header_h).abs() < 0.5,
            "{name}: Work header should be {header_h} px"
        );
        assert!(
            (work.get(&id).unwrap().rect[3] - row_h).abs() < 0.5,
            "{name}: Work row should be {row_h} px"
        );

        let mut sprint = Page::scene("sprint", true);
        sprint.rt.update(move |s, _| s.set_table_density(density));
        sprint.settle();
        let index = sprint.rt.state.board.rows[0].index;
        let key = sprint.rt.state.item_key(index);
        assert!(
            (header_rect(&sprint, "System.Title")[3] - header_h).abs() < 0.5,
            "{name}: Sprint header should be {header_h} px"
        );
        assert!(
            (sprint.get(&key).unwrap().rect[3] - row_h).abs() < 0.5,
            "{name}: Sprint row should be {row_h} px"
        );

        let mut query = Page::scene("query-results", true);
        query.rt.update(move |s, _| s.set_table_density(density));
        query.settle();
        let index = query.rt.state.row_in(Screen::Query, 0);
        let key = query.rt.state.item_key(index);
        assert!(
            (header_rect(&query, "System.Title")[3] - header_h).abs() < 0.5,
            "{name}: Query header should be {header_h} px"
        );
        assert!(
            (query.get(&key).unwrap().rect[3] - row_h).abs() < 0.5,
            "{name}: Query row should be {row_h} px"
        );
    }
}

#[test]
fn columns_settings_work_at_the_smallest_window_and_text_size() {
    let mut page = Page::scene_at("settings", true, (1100.0, 640.0));
    page.set_scale(125);
    assert!(page.has("table-tab-work") && page.has("table-density-comfortable"));
    for tab in ["sprint", "query", "work"] {
        page.click_scrolled(&format!("table-tab-{tab}"));
        assert!(
            page.has(&format!("table-tab-{tab}")),
            "{tab} tab went missing at 125%"
        );
        assert!(
            page.has("table-columns"),
            "{tab} columns went missing at 125%"
        );
        assert!(
            page.overflows().is_empty(),
            "{tab} at 125%: {:?}",
            page.overflows()
        );
    }
    for key in ["table-show-all", "table-reset"] {
        assert!(page.get(key).is_some(), "{key} missing at 125%");
    }
}

#[test]
fn columns_menu_links_to_table_settings() {
    let mut page = Page::scene("sprint", true);
    page.click("sprint-columns");
    page.click("columns-settings");
    assert!(
        page.has("settings-body"),
        "Table settings did not open from the Columns menu"
    );
    let dialog = page.get("settings-dialog").unwrap().rect;
    let tab = page.get("table-tab-work").unwrap().rect;
    assert!(
        tab[1] >= dialog[1] && tab[1] + tab[3] <= dialog[1] + dialog[3],
        "the table controls are out of sight: {tab:?} in {dialog:?}"
    );
    assert_eq!(
        page.rt.state.settings.as_ref().map(|form| form.table),
        Some(TableTab::Sprint)
    );
    assert!(
        !page.has("sprint-columns-menu"),
        "the Columns menu should close when Settings opens"
    );
    assert_eq!(
        page.focused().and_then(|element| element.key),
        Some("table-tab-sprint".into()),
        "focus should land on the table tab"
    );
}
