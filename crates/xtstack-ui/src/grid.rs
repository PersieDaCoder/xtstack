use std::borrow::Cow;

use xtstack_core::wiql;
use rune::{Align, El, Tx, col, row};
use rune_kit::{Cell, Kit, SortDir, Table, TableColumn, TableRowNesting};

use crate::app::{App, Screen, missing_plan, plan_gaps, short_time};
use crate::parts::{combo, dot, kind_chip, person_avatar_fit, status, words};
use crate::theme::{BODY, table_style, tone};

pub struct Col {
    pub id: String,
    title: String,
    width: f32,
    drop: u8,
}

impl Col {
    pub fn new(id: &str, title: &str, width: f32, drop: u8) -> Col {
        Col { id: id.into(), title: title.into(), width, drop }
    }

    pub fn column(&self) -> TableColumn {
        let made = TableColumn::new(&self.id, &self.title);
        if self.width == 0.0 { made.flex(1.0).min(140.0) } else { made.width(self.width).min(self.width.min(56.0)) }
    }

    pub fn field(reference: &str) -> Option<Col> {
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
        Some(Col::new(reference, &label.to_uppercase(), width, drop))
    }
}

const TITLE_MIN: f32 = 200.0;

pub fn fit(cols: Vec<Col>, room: f32) -> (Vec<Col>, usize) {
    fit_with(cols, room, TITLE_MIN)
}

pub fn fit_with(mut cols: Vec<Col>, room: f32, title_min: f32) -> (Vec<Col>, usize) {
    let need = |cols: &[Col]| cols.iter().map(|c| if c.width == 0.0 { title_min } else { c.width }).sum::<f32>();
    let mut dropped = 0;
    while need(&cols) > room {
        let Some((at, _)) = cols.iter().enumerate().filter(|(_, c)| c.drop > 0).max_by_key(|(_, c)| c.drop) else { break };
        cols.remove(at);
        dropped += 1;
    }
    (cols, dropped)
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
    let marked = s.marked.contains(&key);
    let hours = |value: Option<xtstack_core::model::Hours>, name: &str| {
        if s.home == Screen::Sprint && crate::app::is_done(&item.state) {
            return Cell::text("");
        }
        match value {
            Some(value) => Cell::text(format!("{value} h")).mono(),
            None if plan && missing_plan(item) => Cell::el(words("Missing", BODY, t.danger).label(format!("{name} is missing"))),
            None => Cell::text(""),
        }
    };
    match column {
        "org" => Cell::text(item.org.clone()).muted(),
        "id" | "System.Id" => Cell::text(item.id.to_string()).mono(),
        "type" | "System.WorkItemType" => Cell::el(kind_chip(k, item.kind.clone())),
        "title" | "System.Title" if edited || marked => {
            let mut line = row().w_full().min_w(0.0).gap(6.0).items_center();
            if marked {
                line = line.child(words("\u{2713}", BODY, t.ink).key("marked").label("Marked"));
            }
            if edited {
                line = line.child(dot(t.marker).key("unsent").label("Unsent changes"));
            }
            line = line.child(words(item.title.clone(), BODY, t.ink).w(0.0).grow(1.0).min_w(0.0).truncate());
            Cell::el(line).label(if edited { format!("{} (unsent changes)", item.title) } else { item.title.clone() })
        }
        "title" | "System.Title" => Cell::text(item.title.clone()),
        "state" | "System.State" => Cell::el(status(k, s.shown_state(index))),
        "assignee" | "System.AssignedTo" => {
            let name = if item.assigned_to.is_empty() { "Nobody" } else { item.assigned_to.as_str() };
            Cell::el(person_avatar_fit(s, k, name, BODY, t.second, 22.0))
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
                Cell::el(words(short, BODY, t.second).label(full.clone()).help(full))
            }
        }
        "changed" => Cell::text(short_time(&item.changed)).mono().muted(),
        "System.ChangedDate" => Cell::text(short_time(&item.changed)).mono().muted(),
        "System.CreatedDate" => Cell::text(short_time(&item.created)).mono().muted(),
        other => {
            let shown = wiql::value(item, other);
            let is_date = wiql::field(other).is_some_and(|f| f.kind == wiql::Kind::Date);
            if is_date && shown.is_empty() && plan && missing_plan(item) {
                Cell::el(words("Missing", BODY, t.danger))
            } else {
                Cell::text(if is_date { short_time(&shown) } else { shown }).mono().muted()
            }
        }
    }
}

pub fn table(s: &App, k: &Kit, home: Screen, cols: Vec<Col>, missing_names: bool) -> El {
    let kc = k.clone();
    let kr = k.clone();
    let plan = home == Screen::Sprint;
    let sortable = home != Screen::Sprint;
    let title = if cols.iter().any(|c| c.id == "title") { "title" } else { "System.Title" };
    let t = tone(k.dark);
    let mut style = table_style(k);
    // The selected row is a Night Band lift on the canvas; on daylight that is Ice (`t.lift`),
    // on night the chosen Navy Ink. A 2px marker rule at the left edge carries the cursor.
    style.selected = if k.dark { t.chosen } else { t.lift };
    let mut table = Table::new(move |s: &App| s.grid(home), move |s: &mut App| s.grid_mut(home), move |s: &App| s.rows_in(home), move |s: &App, i| Cow::Owned(s.item_key(s.row_in(home, i))))
        .name(match home {
            Screen::Sprint => "Sprint backlog",
            Screen::Query => "Query results",
            _ => "Work items",
        })
        .cell(move |s: &App, i, column| cell(s, &kc, s.row_in(home, i), column, plan && !crate::app::is_done(&s.items[s.row_in(home, i)].state), missing_names))
        .row(move |s: &App, i, el| {
            let key = s.item_key(s.row_in(home, i));
            let marker = tone(kr.dark).marker;
            let el = if s.selected.as_deref() == Some(key.as_str()) {
                // `border_sides` paints inside the row and takes no layout space, so the rule
                // never shifts the columns between rows. Order is [top, right, bottom, left].
                el.border_sides([0.0, 0.0, 0.0, 2.0], marker)
            } else {
                el
            };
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
        .style(style)
        .scroll_bar(true);
    for col in cols {
        let mut made = col.column();
        if number(&col.id) {
            made = made.align(Align::End);
        }
        table = table.column(if sortable { made.sortable() } else { made });
    }
    let nested = home == Screen::Sprint || home == Screen::Query && s.queries.rows.iter().any(|r| r.depth > 0 || r.open.is_some());
    if nested {
        table = table
            .row_nesting(move |s: &App, i| {
                let row = s.nested_row(home, i);
                TableRowNesting::new(row.depth, row.open)
            })
            .tree_column(title)
            .on_toggle(move |s: &mut App, key, open, _| if home == Screen::Sprint { s.toggle_row(key, open) } else { s.toggle_result(key, open) });
    }
    if sortable {
        table = table.on_sort(move |s: &mut App, column, dir, _| {
            let down = dir == SortDir::Descending;
            if home == Screen::Query { s.sort_results(column, down) } else { s.sort_by(column, down) }
        });
    }
    table.build(s, k).grow(1.0).min_h(0.0)
}

pub fn choose_project(s: &App, k: &Kit, why: &'static str) -> El {
    let t = tone(k.dark);
    let mut list = col().gap(8.0).items_center();
    for (i, choice) in s.projects.iter().take(10).enumerate() {
        let id = choice.id();
        list = list.child(
            crate::parts::pill_exact(k, &format!("{} / {}", choice.org, choice.project), crate::parts::Look::Outline)
                .on_press(move |s: &mut App, tx: &mut rune::Tx| {
                    s.choose_project(&id);
                    s.focus_screen(tx);
                })
                .build(k)
                .key(format!("choose-project-{i}")),
        );
    }
    if s.projects.len() > 10 {
        list = list.child(words(format!("More projects are in the switcher ({}).", combo("P")), BODY, t.second));
    }
    crate::work::empty(k, "Choose a project", why).key("choose-project").child(list)
}
