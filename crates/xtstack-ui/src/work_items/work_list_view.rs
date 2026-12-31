use rune::{El, col, row};
use rune_kit::Kit;

use crate::app::{App, Screen};
use crate::shell::project_scope_state::ALL_PROJECTS;
use crate::shell::split_panes_state::Pane;
use crate::shell::sync_view::{empty, no_account, sync};
use crate::widgets::controls::{Look, pill, rule, screen_title, words};
use crate::widgets::data_table::Col;
use crate::widgets::theme::{space, tone};
use crate::widgets::type_styles::data_style;
use crate::widgets::{data_table, split_panes};
use crate::work_items::item_preview_view::detail;
use crate::work_items::work_filter_view::{active_filter_count, filters, picker_press};

fn list(s: &App, k: &Kit, width: f32) -> El {
    if s.needs_account() {
        return no_account(k);
    }
    if s.loading {
        return empty(k, "Reading work items", "The list shows when Azure DevOps answers.");
    }
    if s.visible.is_empty() {
        let hint = match (s.is_filtered(), s.project) {
            _ if s.is_lookup() => "This ID is not in your open items. The filters are already ignored.",
            (true, Some(_)) => "Clear a filter, or look in all projects.",
            (true, None) => "Clear a filter or search for another word.",
            (false, Some(_)) => "No open work item in this project is assigned to your accounts.",
            (false, None) => "No account returned a work item.",
        };
        let page = empty(k, "No work items", hint);
        if s.project.is_none() || s.is_lookup() {
            return page;
        }
        return page.child(
            pill(k, "Search all projects", Look::Quiet).on_press(|s: &mut App| s.choose_project(ALL_PROJECTS)).build(k).key("all-projects"),
        );
    }
    let room = width - 16.0;
    let tight = room < 460.0;
    let (org_w, id_w, type_w, title_min, assignee_w, state_w) =
        if tight { (84.0, 44.0, 110.0, 120.0, 150.0, 72.0) } else { (104.0, 56.0, 124.0, 140.0, 172.0, 88.0) };
    let hidden = &s.dash.settings.tables.work.hidden;
    let mut cols = Vec::new();
    if s.project.is_none() && !hidden.contains("org") {
        cols.insert(0, Col::new("org", "ORG", org_w, 1));
    }
    cols.push(Col::new("id", "ID", id_w, 0));
    if !hidden.contains("type") {
        cols.push(Col::new("type", "TYPE", type_w, 4));
    }
    cols.push(Col::new("title", "TITLE", 0.0, 0));
    if !hidden.contains("assignee") {
        cols.push(Col::new("assignee", "ASSIGNEE", assignee_w, 3));
    }
    if !hidden.contains("state") {
        cols.push(Col::new("state", "STATE", state_w, 2));
    }
    let mut wide_missing = false;
    if s.missing_plan {
        if !hidden.contains("missing") {
            // Match the established Work layout rule: the wide Missing plan column shares the
            // row with Org, ID, Type, Title and Assignee; State and narrow optional columns can
            // shrink out first. This preserves the design's 1100 px / 125% contract.
            let mut core = id_w + title_min;
            if s.project.is_none() && !hidden.contains("org") {
                core += org_w;
            }
            if !hidden.contains("type") {
                core += type_w;
            }
            if !hidden.contains("assignee") {
                core += assignee_w;
            }
            wide_missing = core + 236.0 <= room;
            cols.push(Col::new(
                "missing",
                "MISSING",
                if wide_missing {
                    236.0
                } else if tight {
                    68.0
                } else {
                    84.0
                },
                0,
            ));
        }
    } else if !hidden.contains("changed") {
        cols.push(Col::new("changed", "CHANGED", if tight { 96.0 } else { 112.0 }, if tight { 3 } else { 1 }));
    }
    data_table::table(s, k, Screen::Work, data_table::fit_with(cols, room, title_min).0, wide_missing)
}

/// The page's own title row: Saira "My work" with a mono count/scope line. It spans the list
/// and the preview so the screen reads as one bench. (Syncing stays on the top bar's one icon.)
fn page_head(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let scope = s.current_project().map_or_else(|| "All projects".to_owned(), |p| format!("{} / {}", p.org, p.project));
    let count = format!("{} of {} items", s.visible.len(), s.in_scope);
    let filters = active_filter_count(s);
    let mut meta = format!("{count}  \u{00B7}  {scope}");
    if filters > 0 {
        meta.push_str(&format!("  \u{00B7}  {filters} {}", if filters == 1 { "filter" } else { "filters" }));
    }
    row()
        .key("screen-head")
        .w_full()
        .h(56.0)
        .px(space::XL)
        .gap(space::LG)
        .items_center()
        .clip_x()
        .child(screen_title("My work", t.ink).key("screen-title").role("heading"))
        .child(words(meta, data_style(), t.second).key("work-meta").w(0.0).grow(1.0).min_w(0.0).truncate())
        .child(data_table::columns_control(s, k, Screen::Work, layer))
}

pub fn view(s: &App, k: &Kit, window: f32, layer: &mut Vec<El>) -> El {
    let span = window - s.rail_w();
    let width = span - 1.0 - split_panes::shown(s, Pane::Preview, window, span);
    let left =
        col().key("work-list").h_full().child(filters(s, k, width, layer)).child(rule(k)).child(list(s, k, width)).child(sync(s, k, width));
    let pane = split_panes::shown(s, Pane::Preview, window, span);
    let body = split_panes::split(s, k, Pane::Preview, window, span, left, detail(s, k, pane, layer));
    let head = page_head(s, k, layer);
    let t = tone(k.dark);
    let foot = row()
        .key("work-foot")
        .w_full()
        .h(32.0)
        .px(space::XL)
        .items_center()
        .fill(t.panel)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.hairline)
        .child(row().grow(1.0))
        .child(crate::shell::account_button_view::account_button(s, k));
    col().key("work").w_full().grow(1.0).min_h(0.0).child(head).child(rule(k)).child(body).child(foot).on_any_press(picker_press)
}
