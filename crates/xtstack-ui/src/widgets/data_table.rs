use std::borrow::Cow;

use rune::{Align, El, Tx, col, icon, row};
use xtstack_core::connectors::provider::{item_name, org_name, place_name};
use xtstack_core::query::wiql;
use xtstack_core::storage::saved_settings::PR_COLUMNS_OFF;
use xtstack_kit::base::{Cell, Kit, Menu, MenuItem, SortDir, Table, TableRowNesting};

use crate::app::{App, Screen, missing_plan, plan_gaps, short_time};
use crate::settings::settings_state::TableColumnChoice;
use xtstack_kit::controls::{chevron, combo, dot, kind_chip, person_avatar_fit, status, words};
use xtstack_kit::form_controls::menu_trigger;
use xtstack_kit::icons;
use xtstack_kit::table_frame::{BOX, Col, framed, list_style, row_box, with_boxes};
use xtstack_kit::theme::{space, tone};
use xtstack_kit::type_styles::{body_medium_style, body_style};

/// Identity columns stay visible so every row remains recognisable in every table.
pub const WORK_IDENTITY: [&str; 2] = ["id", "title"];

pub const SPRINT_IDENTITY: [&str; 2] = ["System.Id", "System.Title"];
pub const QUERY_IDENTITY: [&str; 2] = ["System.Id", "System.Title"];

pub const DEFAULT_QUERY_COLUMNS: [&str; 6] =
    ["System.Id", "System.WorkItemType", "System.Title", "System.State", "System.AssignedTo", "Microsoft.VSTS.Scheduling.RemainingWork"];

/// The known columns of each data table, in their default order: (stable id, menu label, help).
pub const WORK_COLUMNS: [(&str, &str, &str); 8] = [
    ("org", "Org", "Shown while viewing all projects. It stays hidden when one project is selected."),
    ("id", "ID", "Always shown: row identity."),
    ("type", "Type", "Work item type."),
    ("title", "Title", "Always shown: row identity."),
    ("assignee", "Assignee", "Person the item is assigned to."),
    ("state", "State", "Current work item state."),
    ("changed", "Changed", "Last update. Missing plan replaces it while the missing-plan filter is on."),
    ("missing", "Missing plan", "Plan gaps. Missing plan replaces Changed while the missing-plan filter is on."),
];

pub const SPRINT_COLUMNS: [(&str, &str, &str); 8] = [
    ("System.Id", "ID", "Always shown: row identity."),
    ("System.Title", "Title", "Always shown: row identity."),
    ("System.State", "State", "Current work item state."),
    ("System.AssignedTo", "Assigned to", "Person the item is assigned to."),
    ("Microsoft.VSTS.Scheduling.RemainingWork", "Remaining", "Hours still remaining."),
    ("Microsoft.VSTS.Scheduling.OriginalEstimate", "Estimate", "Original hour estimate."),
    ("Microsoft.VSTS.Scheduling.StartDate", "Start date", "Planned start date."),
    ("Microsoft.VSTS.Scheduling.FinishDate", "Finish date", "Planned finish date."),
];

pub const PR_IDENTITY: [&str; 2] = ["id", "title"];

pub const PR_COLUMNS: [(&str, &str, &str); 11] = [
    ("org", "Org", "Shown while viewing all projects. It stays hidden when one project is selected."),
    ("id", "ID", "Always shown: row identity."),
    ("title", "Title", "Always shown: row identity."),
    ("repo", "Repository", "Repository of the pull request."),
    ("author", "Author", "Person who opened the pull request."),
    ("contributor", "Main contributor", "Person with the most commits in the pull request."),
    ("target", "Target branch", "Branch the pull request merges into."),
    ("status", "Status", "Active, Draft, Auto-complete, Completed or Abandoned, and merge conflicts."),
    ("vote", "My vote", "Your vote on an active pull request."),
    ("threads", "Threads", "Unresolved comment threads."),
    ("updated", "Updated", "Last update."),
];

/// Columns a table hides until the user shows them.
pub fn hidden_by_default(home: Screen) -> std::collections::BTreeSet<String> {
    match home {
        Screen::PrList => PR_COLUMNS_OFF.map(str::to_owned).into(),
        _ => Default::default(),
    }
}

/// The name of a table, for its label and its Columns menu.
pub fn table_name(home: Screen) -> &'static str {
    match home {
        Screen::Sprint => "Sprint backlog",
        Screen::Query => "Query results",
        Screen::PrList => "Pull requests",
        _ => "Work items",
    }
}

pub fn default_query_columns() -> Vec<String> {
    DEFAULT_QUERY_COLUMNS.iter().map(|c| (*c).to_owned()).collect()
}

pub fn is_identity(home: Screen, id: &str) -> bool {
    match home {
        Screen::Work => WORK_IDENTITY.contains(&id),
        Screen::Sprint => SPRINT_IDENTITY.contains(&id),
        Screen::Query => QUERY_IDENTITY.contains(&id),
        Screen::PrList => PR_IDENTITY.contains(&id),
        _ => false,
    }
}

/// All columns a table knows about, in canonical order: (stable id, label, help).
pub fn column_specs(home: Screen) -> Vec<(String, &'static str, &'static str)> {
    match home {
        Screen::Work => WORK_COLUMNS.iter().map(|(id, label, note)| ((*id).to_owned(), *label, *note)).collect(),
        Screen::Sprint => SPRINT_COLUMNS.iter().map(|(id, label, note)| ((*id).to_owned(), *label, *note)).collect(),
        Screen::Query => wiql::FIELDS.iter().map(|f| (f.reference.to_owned(), f.label, "")).collect(),
        Screen::PrList => PR_COLUMNS.iter().map(|(id, label, note)| ((*id).to_owned(), *label, *note)).collect(),
        _ => Vec::new(),
    }
}

/// A stable, URL-like key for a column label, used by menu items and Settings tests.
pub fn column_slug(label: &str) -> String {
    label
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

pub fn column_key(label: &str) -> String {
    format!("column-{}", column_slug(label))
}

/// Query columns with ID and Title guaranteed, in canonical positions when a saved query omitted
/// one of them. Existing order is kept.
pub fn effective_query_columns(columns: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for column in columns {
        if wiql::field(column).is_some() && !out.iter().any(|kept| kept.eq_ignore_ascii_case(column)) {
            out.push(column.clone());
        }
    }
    for identity in QUERY_IDENTITY {
        if out.iter().any(|column| column.eq_ignore_ascii_case(identity)) {
            continue;
        }
        let rank = wiql::FIELDS.iter().position(|f| f.reference == identity).unwrap_or(0);
        let at = out
            .iter()
            .position(|column| wiql::FIELDS.iter().position(|f| f.reference.eq_ignore_ascii_case(column)).unwrap_or(usize::MAX) > rank)
            .unwrap_or(out.len());
        out.insert(at, identity.to_owned());
    }
    out
}

/// A column of a query, with its name, its width and how soon it goes when the room is small.
pub fn query_col(reference: &str) -> Option<Col> {
    let label = wiql::field(reference)?.label;
    let (width, drop) = match reference {
        "System.Id" => (64.0, 0),
        "System.Title" => (0.0, 0),
        "System.State" => (104.0, 1),
        "System.WorkItemType" => (124.0, 4),
        "System.AssignedTo" => (148.0, 5),
        "Microsoft.VSTS.Scheduling.RemainingWork" => (92.0, 2),
        "Microsoft.VSTS.Scheduling.OriginalEstimate" => (92.0, 3),
        "Microsoft.VSTS.Common.Priority" => (80.0, 6),
        "System.TeamProject" => (104.0, 10),
        "System.IterationPath" => (116.0, 7),
        "System.ChangedDate" | "System.CreatedDate" => (112.0, 9),
        _ => (100.0, 8),
    };
    Some(Col::new(reference, &header_case(label), width, drop))
}

/// Column headers are sentence case, like the Columns menu. Words written in capitals (ID) stay so.
fn header_case(label: &str) -> String {
    let joined = label
        .split(' ')
        .map(|word| if word.len() > 1 && word.chars().all(|c| c.is_ascii_uppercase()) { word.to_owned() } else { word.to_lowercase() })
        .collect::<Vec<_>>()
        .join(" ");
    let mut chars = joined.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => joined,
    }
}

fn number(id: &str) -> bool {
    wiql::field(id).is_some_and(|f| f.kind == wiql::Kind::Number && f.reference != "System.Id")
}

fn last_part(path: &str) -> String {
    path.rsplit('\\').next().unwrap_or_default().to_owned()
}

fn cell(s: &App, k: &Kit, index: usize, column: &str, plan: bool, missing_names: bool) -> Cell {
    let t = tone(k.dark);
    let item = &s.items[index];
    let key = s.item_key(index);
    let edited = s.is_edited(&key);
    let hours = |value: Option<xtstack_core::model::Hours>, name: &str| {
        if s.home == Screen::Sprint && crate::sprint::sprint_state::is_done(&item.state) {
            return Cell::text("");
        }
        match value {
            Some(value) => Cell::text(format!("{value} h")).mono(),
            None if plan && missing_plan(item) => Cell::el(words("Missing", body_style(), t.danger).label(format!("{name} is missing"))),
            None => Cell::text(""),
        }
    };
    match column {
        "org" => Cell::text(org_name(&item.org).to_owned()).muted(),
        "id" | "System.Id" => Cell::text(item_name(&item.org, item.id)).mono(),
        "type" | "System.WorkItemType" => Cell::el(kind_chip(k, item.kind.clone())),
        BOX => {
            let (on, name) = (s.marked.contains(&key), format!("Select {}", item_name(&item.org, item.id)));
            Cell::el(row_box(k, format!("box-{key}"), name, on, move |s: &mut App| s.flip_mark(&key)))
        }
        "title" | "System.Title" if edited => {
            let line = row().w_full().min_w(0.0).gap(space::SM).items_center();
            let line = line
                .child(dot(t.marker).key("unsent").label("Unsent changes"))
                .child(words(item.title.clone(), body_medium_style(), t.ink).w(0.0).grow(1.0).min_w(0.0).truncate());
            Cell::el(line).label(format!("{} (unsent changes)", item.title))
        }
        "title" | "System.Title" => Cell::el(
            row().w_full().min_w(0.0).child(words(item.title.clone(), body_medium_style(), t.ink).w(0.0).grow(1.0).min_w(0.0).truncate()),
        ),
        "state" | "System.State" => Cell::el(status(k, s.shown_state(index))),
        "assignee" | "System.AssignedTo" => {
            let name = if item.assigned_to.is_empty() { "Nobody" } else { item.assigned_to.as_str() };
            Cell::el(person_avatar_fit(s, k, name, body_style(), t.second, 22.0))
        }
        "Microsoft.VSTS.Scheduling.RemainingWork" => hours(item.remaining_work, "Remaining"),
        "Microsoft.VSTS.Scheduling.OriginalEstimate" => hours(item.original_estimate, "Estimate"),
        "System.IterationPath" => Cell::text(last_part(&item.iteration)).muted(),
        "System.AreaPath" => Cell::text(last_part(&item.area)).muted(),
        "missing" => {
            let gaps = plan_gaps(item);
            let full = format!("Missing {}", gaps.join(", "));
            if missing_names {
                Cell::text(gaps.join(", ")).muted()
            } else {
                let count = gaps.len();
                let short = format!("{count} {}", if count == 1 { "gap" } else { "gaps" });
                Cell::el(words(short, body_style(), t.second).label(full.clone()).help(full))
            }
        }
        "changed" => Cell::text(short_time(&item.changed)).mono().muted(),
        "System.ChangedDate" => Cell::text(short_time(&item.changed)).mono().muted(),
        "System.CreatedDate" => Cell::text(short_time(&item.created)).mono().muted(),
        other => {
            let shown = wiql::value(item, other);
            let is_date = wiql::field(other).is_some_and(|f| f.kind == wiql::Kind::Date);
            if is_date && shown.is_empty() && plan && missing_plan(item) {
                Cell::el(words("Missing", body_style(), t.danger))
            } else {
                Cell::text(if is_date { short_time(&shown) } else { shown }).mono().muted()
            }
        }
    }
}

/// Hours and dates, which only some services have.
pub(crate) fn is_plan(column: &str) -> bool {
    column.starts_with("Microsoft.VSTS.Scheduling.")
}

/// The `Columns N` button and its checklist popover: the same settings as Settings > Tables,
/// one click away from the list it changes. Toggling keeps the popover open; Escape closes it.
pub fn columns_control(s: &App, k: &Kit, home: Screen, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let key = match home {
        Screen::Sprint => "sprint-columns",
        Screen::Query => "query-columns",
        Screen::PrList => "pr-columns",
        _ => "work-columns",
    };
    let open = s.open_menu == Some(key);
    let shown = s.table_visible_count(home);
    let active = open || s.table_customized(home);
    let ink = if active { t.ink } else { t.second };
    let trigger = menu_trigger(k, key, format!("Columns, {shown} shown"), open)
        .help("Choose which columns show. Narrow windows may fold optional columns away.")
        .focus_ring(2.0, 1.0, t.marker)
        .on_press(move |s: &mut App| s.open_menu = if s.open_menu == Some(key) { None } else { Some(key) })
        .child(icon(&icons::COLUMNS, 14.0).color(ink))
        .child(words(format!("Columns {shown}"), body_medium_style(), ink))
        .child(chevron(if open { t.ink } else { t.second }));
    let name = table_name(home);
    let mut menu = Menu::new(format!("{key}-menu"))
        .label(format!("{name} columns"))
        .trigger(trigger)
        .open(open)
        .min_width(264.0)
        .max_width(340.0)
        .on_close(|s: &mut App| s.open_menu = None);
    if open {
        menu = menu.group_label("ID and Title are always shown");
        for choice in s.table_columns(home).into_iter().filter(|choice| {
            if choice.locked {
                return false;
            }
            // Work's optional columns follow the current context: Org only exists with all
            // projects, and Missing plan replaces Changed while the missing-plan filter is on.
            match (home, choice.id.as_str()) {
                (Screen::Work | Screen::PrList, "org") => s.project.is_none(),
                (Screen::Work, "changed") => !s.missing_plan,
                (Screen::Work, "missing") => s.missing_plan,
                (Screen::Sprint, id) => s.has_plan() || !is_plan(id),
                _ => true,
            }
        }) {
            let TableColumnChoice { id, label, note, visible, .. } = choice;
            let mut item = MenuItem::new(label)
                .key(column_key(label))
                .checked(visible)
                .close_on_select(false)
                .on_select_tx(move |s: &mut App, _: &mut Tx| s.set_table_column(home, &id, !visible));
            if !note.is_empty() {
                item = item.help(note);
            }
            menu = menu.item(item);
        }
        let mut show_all = MenuItem::new("Show all columns").key("columns-show-all").on_select_tx(move |s: &mut App, _: &mut Tx| {
            s.show_all_table_columns(home);
            s.open_menu = None;
        });
        if !s.table_has_hidden(home) {
            show_all = show_all.aria_disabled(true);
        }
        let mut reset = MenuItem::new("Reset table layout")
            .key("columns-reset")
            .help("Restore the default columns, order and widths for this table")
            .on_select_tx(move |s: &mut App, _: &mut Tx| {
                s.reset_table_layout(home);
                s.open_menu = None;
            });
        if !s.table_customized(home) {
            reset = reset.aria_disabled(true);
        }
        menu = menu.separator().item(show_all).item(reset).item(MenuItem::new("Table settings...").key("columns-settings").on_select_tx(
            move |s: &mut App, tx: &mut Tx| {
                s.open_menu = None;
                s.open_table_settings(tx, home);
            },
        ));
    }
    menu.build(k, layer)
}

pub fn table(s: &App, k: &Kit, home: Screen, cols: Vec<Col>, missing_names: bool) -> El {
    let kc = k.clone();
    let kr = k.clone();
    let plan = home == Screen::Sprint;
    let title = if cols.iter().any(|c| c.id == "title") { "title" } else { "System.Title" };
    let mut table = Table::new(
        move |s: &App| s.grid(home),
        move |s: &mut App| s.grid_mut(home),
        move |s: &App| s.rows_in(home),
        move |s: &App, i| Cow::Owned(s.item_key(s.row_in(home, i))),
    )
    .name(table_name(home))
    .cell(move |s: &App, i, column| {
        cell(
            s,
            &kc,
            s.row_in(home, i),
            column,
            plan && !crate::sprint::sprint_state::is_done(&s.items[s.row_in(home, i)].state),
            missing_names,
        )
    })
    .row(move |s: &App, i, el| {
        let key = s.item_key(s.row_in(home, i));
        // The last row has no rule: the card border closes the table.
        // `border_sides` paints inside the row and takes no layout space.
        let last = i + 1 == s.rows_in(home);
        let el = if last { el } else { el.border_sides([0.0, 0.0, 1.0, 0.0], tone(kr.dark).hairline) };
        el.on_press(move |s: &mut App, tx: &mut Tx| {
            s.open_item_key(&key);
            s.focus_screen(tx);
        })
    })
    .on_select(|s: &mut App, key, _| s.select_key(key))
    .on_open(|s: &mut App, key, tx| {
        s.open_item_key(key);
        s.focus_screen(tx);
    })
    .on_column_resize_end(move |s: &mut App, widths, _| s.table_resized(home, widths))
    .on_column_fit(move |s: &mut App, column, _| s.table_width_reset(home, column))
    .style(list_style(k, s.dash.settings.tables.density))
    .scroll_bar(true);
    // Header drag is only attached when it can change the table's own state. Query columns are
    // edited through WIQL text in text mode, so dragging must not move headers or rewrite it.
    if home != Screen::Query || (!s.queries.show_text && s.queries.text_only.is_none()) {
        table = table.on_reorder(move |s: &mut App, _, _, _| s.table_reordered(home));
    }
    table = with_boxes(table, k, s.all_marked(home), move |s: &mut App| s.flip_all_marks(home));
    for col in cols {
        let mut made = col.column();
        if number(&col.id) {
            made = made.align(Align::End);
        }
        table = table.column(made.sortable());
    }
    let nested = home == Screen::Sprint || home == Screen::Query && s.queries.rows.iter().any(|r| r.depth > 0 || r.open.is_some());
    if nested {
        table = table
            .row_nesting(move |s: &App, i| {
                let row = s.nested_row(home, i);
                TableRowNesting::new(row.depth, row.open)
            })
            .tree_column(title)
            .on_toggle(
                move |s: &mut App, key, open, _| {
                    if home == Screen::Sprint { s.toggle_row(key, open) } else { s.toggle_result(key, open) }
                },
            );
    }
    table = table.on_sort(move |s: &mut App, column, dir, _| s.sort_list(home, column, dir == SortDir::Descending));
    framed(k, table.build(s, k))
}

/// The projects that have this screen. One press opens a tab.
pub fn choose_project(s: &App, k: &Kit, why: &'static str) -> El {
    let t = tone(k.dark);
    let mut list = col().gap(space::MD).items_center();
    let projects = s.projects_for(s.screen);
    for (i, choice) in projects.iter().take(10).enumerate() {
        let id = choice.id();
        list = list.child(
            xtstack_kit::controls::pill(k, &place_name(&choice.org, &choice.project), xtstack_kit::controls::Look::Outline)
                .on_press(move |s: &mut App, tx: &mut rune::Tx| {
                    s.choose_project(&id);
                    s.focus_screen(tx);
                })
                .build(k)
                .key(format!("choose-project-{i}")),
        );
    }
    if projects.len() > 10 {
        list = list.child(words(format!("Open more projects with {}.", combo("T")), body_style(), t.second));
    }
    xtstack_kit::surfaces::empty(k, "Choose a project", why).key("choose-project").child(list)
}
