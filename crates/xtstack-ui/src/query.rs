use xtstack_core::wiql::{FIELDS, Op, field};
use rune::{El, ScrollSpec, Tx, col, row};
use rune_kit::{Kit, Menu, MenuItem, SegmentedControl, TextArea, TextInput, Tree, TreeItem, TreeSelectCause, TreeStyle};

use crate::app::{App, ClauseRow, Pane, QueryNode, Screen};
use crate::grid::{self, Col, fit};
use crate::panes;
use crate::parts::{self, Look, chevron, dot, label, machine, note, pill, rule, send_key, words};
use crate::theme::{self, BODY, DATA, tone};
use crate::work::{self, empty};

pub const NAME_KEY: &str = "query-name";

fn toggle(name: &'static str) -> impl Fn(&mut App) {
    move |s: &mut App| s.open_menu = if s.open_menu == Some(name) { None } else { Some(name) }
}

fn button(k: &Kit, key: String, caption: String, about: String, open: bool) -> El {
    let t = tone(k.dark);
    row()
        .key(key)
        .h(28.0)
        .px(8.0)
        .gap(6.0)
        .items_center()
        .radius(2.0)
        .border(1.0, t.outline)
        .hover_fill(t.ink.alpha(0.06))
        .role("button")
        .label(about)
        .focusable(true)
        .expanded(open)
        .child(words(caption, BODY, t.ink).truncate())
        .child(row().grow(1.0))
        .child(chevron(t.second))
}

fn saved(s: &App, k: &Kit) -> El {
    let t = tone(k.dark);
    let input = TextInput::new(&s.queries.search)
        .plain()
        .width(None)
        .placeholder("Find a saved query")
        .label("Find a saved query")
        .on_edit(|s: &mut App| &mut s.queries.search)
        .on_change(|s: &mut App, _| s.queries.filter_tree())
        .build(k)
        .key("query-search");
    let mut style = TreeStyle::from_kit(k);
    style.selected = t.chosen;
    style.row_height = theme::ROW_H;
    let tree = Tree::new(|s: &App| &s.queries.tree, |s: &mut App| &mut s.queries.tree, QueryNode::label)
        .name("Saved queries")
        .row(|node, _| TreeItem::new(node.name.clone()))
        .on_select_with(|s: &mut App, id, cause, _| {
            if cause == TreeSelectCause::Pointer {
                s.open_saved(id);
            }
        })
        .on_open(|s: &mut App, id, _| s.open_saved(id))
        .style(style)
        .scroll_bar(true)
        .build(s, k)
        .grow(1.0)
        .min_h(0.0);
    let mut pane = col()
        .key("query-saved")
        .h_full()
        .fill(t.panel)
        .child(row().w_full().h(44.0).px(12.0).items_center().child(parts::field(k, s.queries.search.focused, input)))
        .child(tree);
    if s.queries.loading {
        pane = pane.child(col().padding(12.0).child(note(k, "Reading the saved queries.")));
    }
    if let Some(error) = &s.queries.error {
        pane = pane.child(col().key("query-tree-error").w_full().padding(12.0).gap(8.0).items_start().child(words(error.clone(), BODY, t.danger).wrap()).child(
            pill(k, "Try again", Look::Outline)
                .on_press(|s: &mut App| {
                    if let Some(place) = s.queries.place.clone() {
                        s.load_queries(place);
                    }
                })
                .build(k)
                .key("query-tree-retry"),
        ));
    }
    pane
}

const FIELD_MENUS: [&str; 24] = [
    "clause-field-0", "clause-field-1", "clause-field-2", "clause-field-3", "clause-field-4", "clause-field-5", "clause-field-6", "clause-field-7",
    "clause-op-0", "clause-op-1", "clause-op-2", "clause-op-3", "clause-op-4", "clause-op-5", "clause-op-6", "clause-op-7",
    "clause-pick-0", "clause-pick-1", "clause-pick-2", "clause-pick-3", "clause-pick-4", "clause-pick-5", "clause-pick-6", "clause-pick-7",
];
const MENU_ROWS: usize = 8;

fn clause(s: &App, k: &Kit, i: usize, clause: &ClauseRow, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let known = field(&clause.field);
    let name = known.map_or_else(|| clause.field.clone(), |f| f.label.to_owned());
    let menu_key = |kind: usize| FIELD_MENUS.get(kind * MENU_ROWS + i).copied().filter(|_| i < MENU_ROWS);
    let is_open = |key: Option<&'static str>| key.is_some() && s.open_menu == key;
    let lead = if i == 0 {
        row().w(48.0).child(words("Where", BODY, t.second))
    } else {
        let word = if clause.or { "Or" } else { "And" };
        row()
            .key(format!("clause-join-{i}"))
            .w(48.0)
            .h(28.0)
            .items_center()
            .justify_center()
            .radius(2.0)
            .border(1.0, t.outline)
            .hover_fill(t.ink.alpha(0.06))
            .role("button")
            .label(format!("{word}, row {}", i + 1))
            .help("Switch between And and Or")
            .focusable(true)
            .on_press(move |s: &mut App| s.queries.toggle_or(i))
            .child(words(word, BODY, t.ink))
    };
    let group = if i == 0 {
        row().w(28.0)
    } else {
        row()
            .key(format!("clause-group-{i}"))
            .size(28.0, 28.0)
            .items_center()
            .justify_center()
            .radius(2.0)
            .border(1.0, if clause.grouped { t.ink } else { t.outline })
            .hover_fill(t.ink.alpha(0.06))
            .role("checkbox")
            .checked(clause.grouped)
            .label(format!("Group row {} with the row above", i + 1))
            .help("Put this row in brackets with the row above")
            .focusable(true)
            .on_press(move |s: &mut App| s.queries.toggle_group(i))
            .child(words("( )", BODY, if clause.grouped { t.ink } else { t.second }))
    };
    let field_key = menu_key(0);
    let mut fields = Menu::new(format!("clause-fields-{i}"))
        .trigger(match field_key {
            Some(key) => button(k, key.to_owned(), name.clone(), format!("Field: {name}"), is_open(field_key)).w(132.0).on_press(toggle(key)),
            None => button(k, format!("clause-field-{i}"), name.clone(), format!("Field: {name}"), false).w(132.0).aria_disabled(true),
        })
        .open(is_open(field_key))
        .on_close(|s: &mut App| s.open_menu = None);
    if is_open(field_key) {
        for def in &FIELDS {
            let reference = def.reference;
            fields = fields.item(MenuItem::new(def.label).key(format!("field-{}", def.label.to_lowercase().replace(' ', "-"))).checked(clause.field == reference).on_select_tx(move |s: &mut App, _: &mut Tx| {
                s.queries.set_field(i, reference);
                s.open_menu = None;
            }));
        }
    }
    let op_key = menu_key(1);
    let mut ops = Menu::new(format!("clause-ops-{i}"))
        .trigger(match op_key {
            Some(key) => button(k, key.to_owned(), clause.op.label().into(), format!("Operator: {}", clause.op.label()), is_open(op_key)).w(136.0).on_press(toggle(key)),
            None => button(k, format!("clause-op-{i}"), clause.op.label().into(), format!("Operator: {}", clause.op.label()), false).w(136.0).aria_disabled(true),
        })
        .open(is_open(op_key))
        .on_close(|s: &mut App| s.open_menu = None);
    if is_open(op_key) {
        let allowed = Op::for_kind(known.map_or(xtstack_core::wiql::Kind::Text, |f| f.kind));
        for (n, &op) in allowed.iter().enumerate() {
            ops = ops.item(MenuItem::new(op.label()).key(format!("op-{n}")).checked(clause.op == op).on_select_tx(move |s: &mut App, _: &mut Tx| {
                s.queries.set_op(i, op);
                s.open_menu = None;
            }));
        }
    }
    let mut line = row().key(format!("clause-{i}")).w_full().gap(6.0).items_center().child(lead).child(group).child(fields.build(k, layer)).child(ops.build(k, layer));
    if clause.op.takes_value() {
        let input = TextInput::new(&clause.value)
            .plain()
            .width(None)
            .label(format!("Value for {name}"))
            .placeholder("Empty")
            .on_edit_opt(move |s: &mut App| s.queries.clauses.get_mut(i).map(|c| &mut c.value))
            .on_change(|s: &mut App, _| s.queries.rows_changed())
            .on_submit(|s: &mut App, _| s.run_query())
            .on_key(App::on_confirm_key)
            .build(k)
            .key(format!("clause-value-{i}"));
        line = line.child(col().w(0.0).grow(1.0).min_w(80.0).max_w(420.0).child(parts::field(k, clause.value.focused, input)));
        let choices = if is_open(menu_key(2)) { s.value_choices(&clause.field) } else { Vec::new() };
        if let Some(key) = menu_key(2) {
            let trigger = row()
                .key(key)
                .size(28.0, 28.0)
                .items_center()
                .justify_center()
                .radius(2.0)
                .border(1.0, t.outline)
                .hover_fill(t.ink.alpha(0.06))
                .role("button")
                .label(format!("Choose a value for {name}"))
                .focusable(true)
                .expanded(is_open(Some(key)))
                .on_press(toggle(key))
                .child(chevron(t.second));
            let mut menu = Menu::new(format!("clause-picks-{i}")).trigger(trigger).open(is_open(Some(key))).on_close(|s: &mut App| s.open_menu = None);
            if choices.is_empty() && is_open(Some(key)) {
                menu = menu.item(MenuItem::new("Type a value").key("none").aria_disabled(true));
            }
            let list = matches!(clause.op, Op::In | Op::NotIn);
            for (n, choice) in choices.into_iter().enumerate() {
                let shown = choice.clone();
                menu = menu.item(MenuItem::new(shown).key(format!("pick-{n}")).on_select_tx(move |s: &mut App, _: &mut Tx| {
                    let before = s.queries.clauses.get(i).map(|c| c.value.text.trim().to_owned()).unwrap_or_default();
                    let value = if list && !before.is_empty() { format!("{before}, {choice}") } else { choice.clone() };
                    s.queries.set_value(i, &value);
                    s.open_menu = None;
                }));
            }
            line = line.child(menu.build(k, layer));
        }
    }
    line = line.child(pill(k, "\u{00D7}", Look::Outline).help("Remove this row").on_press(move |s: &mut App| s.queries.remove_clause(i)).build(k).key(format!("clause-remove-{i}")));
    let next = s.queries.clauses.get(i + 1).is_some_and(|c| c.grouped);
    let shell = row().w_full().py(2.0).child(line);
    if clause.grouped || next { shell.pl(8.0).border_sides([0.0, 0.0, 0.0, 2.0], t.marker) } else { shell.pl(10.0) }
}

fn column_menu(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let open = s.open_menu == Some("query-columns");
    let trigger = button(k, "query-columns".into(), format!("Columns {}", s.queries.columns.len()), format!("Columns {}, choose the columns", s.queries.columns.len()), open).on_press(toggle("query-columns"));
    let mut menu = Menu::new("query-columns-menu").trigger(trigger).open(open).on_close(|s: &mut App| s.open_menu = None);
    if open {
        for def in &FIELDS {
            let reference = def.reference;
            menu = menu.item(
                MenuItem::new(def.label)
                    .key(format!("column-{}", def.label.to_lowercase().replace(' ', "-")))
                    .checked(s.queries.columns.iter().any(|c| c == reference))
                    .on_select_tx(move |s: &mut App, _: &mut Tx| {
                        s.queries.toggle_column(reference);
                        s.open_menu = Some("query-columns");
                    }),
            );
        }
    }
    menu.build(k, layer)
}

fn editor(s: &App, k: &Kit, width: f32, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let q = &s.queries;
    let name = TextInput::new(&q.name)
        .plain()
        .width(None)
        .placeholder("Name this query to save it")
        .label("Query name")
        .on_edit(|s: &mut App| &mut s.queries.name)
        .on_submit(|s: &mut App, _| s.save_query())
        .build(k)
        .key(NAME_KEY);
    let local = q.local_of(&q.name.text);
    let empty_name = q.name.text.trim().is_empty();
    let compact = width < 780.0;
    let mut head = row()
        .key("query-head")
        .w_full()
        .h(44.0)
        .gap(8.0)
        .items_center()
        .child(col().w(0.0).grow(1.0).min_w(120.0).max_w(360.0).child(parts::field(k, q.name.focused, name)))
        .child(row().grow(1.0));
    if local.is_some() {
        head = head.child(pill(k, "Remove", Look::Outline).help(format!("Remove this query from {}", machine())).on_press(|s: &mut App| s.forget_query()).build(k).key("query-remove"));
    }
    let wrong = q.empty_value();
    let head = head
        .child(
            pill(k, &if local.is_some() || compact { "Save".to_owned() } else { format!("Save on {}", machine()) }, Look::Outline)
                .help(format!("Keeps the query on {}. Azure DevOps is not changed.", machine()))
                .disabled(empty_name)
                .on_press(|s: &mut App| s.save_query())
                .build(k)
                .key("query-save"),
        )
        .child(pill(k, if compact { "New" } else { "New query" }, Look::Outline).help("Start a new query").on_press(|s: &mut App| s.new_query()).build(k).key("query-new"))
        .child(
            pill(k, &if compact { "Run".to_owned() } else { format!("Run  {}", send_key()) }, Look::Primary)
                .disabled(q.running || wrong.is_some())
                .help(format!("Run this query ({})", send_key()))
                .on_press(|s: &mut App| s.run_query())
                .build(k)
                .key("query-run"),
        );
    let modes = SegmentedControl::new(&["Rows", "WIQL text"], Some(usize::from(q.show_text)))
        .key("query-mode")
        .segment_key(0, "mode-rows")
        .segment_key(1, "mode-text")
        .on_pick(|s: &mut App, i, _: &mut Tx| {
            s.queries.show_text = i == 1;
            if i == 0 {
                s.queries.rows_open = true;
            }
        })
        .build(k);
    let shape = SegmentedControl::new(&["Flat list", "Tree"], Some(usize::from(q.as_tree)))
        .key("query-shape")
        .segment_key(0, "shape-flat")
        .segment_key(1, "shape-tree")
        .on_pick(|s: &mut App, i, _: &mut Tx| s.queries.set_tree(i == 1))
        .build(k);
    let collapsed = !q.show_text && q.text_only.is_none() && q.ran.is_some() && q.run_error.is_none() && !q.rows_open;
    let body = if collapsed {
        let parts: Vec<String> = q
            .clauses
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let name = field(&c.field).map_or_else(|| c.field.clone(), |f| f.label.to_owned());
                let value = c.value.text.trim();
                let mut part = if c.op.takes_value() && !value.is_empty() {
                    if matches!(c.op, Op::In | Op::NotIn) {
                        let list: Vec<&str> = value.split(',').map(str::trim).filter(|v| !v.is_empty()).collect();
                        if list.is_empty() { format!("{name} {}", c.op.label()) } else { format!("{name} {} {}", c.op.label(), list.join(", ")) }
                    } else {
                        format!("{name} {} {value}", c.op.label())
                    }
                } else {
                    format!("{name} {}", c.op.label())
                };
                if i > 0 {
                    part = format!("{} {part}", if c.or { "or" } else { "and" });
                }
                part
            })
            .collect();
        let summary = if parts.is_empty() { "Every work item".to_owned() } else { parts.join(" ") };
        row()
            .key("query-summary")
            .w_full()
            .min_h(32.0)
            .gap(8.0)
            .items_center()
            .child(label("Where", t.second))
            .child(words(summary.clone(), BODY, t.ink).w(0.0).grow(1.0).min_w(0.0).truncate().help(summary))
            .child(pill(k, "Edit query", Look::Outline).on_press(|s: &mut App| s.queries.rows_open = true).build(k).key("query-edit"))
    } else if q.show_text {
        let input = TextArea::new(&q.text)
            .plain()
            .width(None)
            .auto_grow(6, 10)
            .return_inserts_newline(true)
            .label("WIQL text")
            .on_edit(|s: &mut App| &mut s.queries.text)
            .on_change(|s: &mut App, _| s.queries.text_changed())
            .on_key(App::on_confirm_key)
            .build(k)
            .key("query-text");
        let mut out = col().w_full().gap(6.0).child(parts::field(k, q.text.focused, input));
        if let Some(reason) = &q.text_only {
            out = out.child(words(format!("The rows cannot show this text. {reason} It can still run."), BODY, t.second).key("query-text-only").wrap());
        }
        out
    } else if let Some(reason) = &q.text_only {
        col().key("query-text-only").w_full().gap(8.0).items_start().child(words(format!("The rows cannot show this query. {reason}"), BODY, t.ink).wrap()).child(
            pill(k, "Show the WIQL text", Look::Outline).on_press(|s: &mut App| s.queries.show_text = true).build(k).key("query-show-text"),
        )
    } else {
        let mut out = col().key("query-clauses").w_full();
        for (i, row) in q.clauses.iter().enumerate() {
            out = out.child(clause(s, k, i, row, layer));
        }
        if q.clauses.is_empty() {
            out = out.child(note(k, "No rows: the query returns every item."));
        }
        out
    };
    let tools = if collapsed {
        let mut lead = row().gap(8.0).items_center();
        if q.text_only.is_none() {
            lead = lead.child(shape).child(column_menu(s, k, layer));
        }
        if width < 620.0 {
            col()
                .key("query-tools")
                .w_full()
                .gap(8.0)
                .child(row().w_full().min_h(32.0).gap(8.0).items_center().child(lead).child(row().grow(1.0)))
                .child(row().w_full().min_h(28.0).items_center().child(row().grow(1.0)).child(modes))
        } else {
            row().key("query-tools").w_full().h(40.0).gap(8.0).items_center().child(lead).child(row().grow(1.0)).child(modes)
        }
    } else {
        let mut lead = row().gap(8.0).items_center();
        if !q.show_text && q.text_only.is_none() {
            lead = lead.child(pill(k, "Add row", Look::Outline).on_press(|s: &mut App| s.queries.add_clause()).build(k).key("clause-add"));
        }
        if q.text_only.is_none() {
            lead = lead.child(shape).child(column_menu(s, k, layer));
        }
        if wrong.is_some() {
            lead = lead.child(words("Enter a value in each row.", BODY, t.danger).key("query-problem"));
        }
        if width < 720.0 {
            col()
                .key("query-tools")
                .w_full()
                .gap(8.0)
                .child(row().w_full().min_h(32.0).gap(8.0).items_center().child(lead).child(row().grow(1.0)))
                .child(row().w_full().min_h(28.0).items_center().child(row().grow(1.0)).child(modes))
        } else {
            row().key("query-tools").w_full().h(40.0).gap(8.0).items_center().child(lead).child(row().grow(1.0)).child(modes)
        }
    };
    col()
        .key("query-editor")
        .w_full()
        .px(16.0)
        .child(head)
        .child(col().key("query-body").w_full().max_h(224.0).scroll(ScrollSpec { stick_bottom: false }).child(body))
        .child(tools)
}

fn foot(s: &App, k: &Kit, dropped: usize, room: f32) -> El {
    let t = tone(k.dark);
    let q = &s.queries;
    let mut bar = row().key("query-foot").w_full().min_h(28.0).py(4.0).px(16.0).gap(12.0).items_center().fill(t.panel).border_sides([1.0, 0.0, 0.0, 0.0], t.hairline).clip_x();
    if q.ran.is_some() && q.run_error.is_none() && !q.running {
        bar = bar.child(words(format!("{} {}", q.found, if q.found == 1 { "item" } else { "items" }), DATA, t.ink).key("query-count"));
    }
    if q.is_stale() {
        bar = bar.child(row().key("query-stale").gap(6.0).items_center().child(dot(t.marker)).child(words("Changed since the last run", BODY, t.ink)));
    }
    if dropped > 0 {
        bar = bar.child(words(format!("{dropped} {} hidden", if dropped == 1 { "column" } else { "columns" }), BODY, t.second).key("query-dropped"));
    }
    if let Some(first) = q.notes.first() {
        bar = bar.child(words(first.clone(), BODY, t.danger).key("query-notes").w(0.0).grow(1.0).min_w(0.0).truncate().help(q.notes.join("\n")));
    } else {
        bar = bar.child(row().grow(1.0));
    }
    let _ = room;
    bar.child(crate::account_button(s, k))
}

fn results(s: &App, k: &Kit, room: f32) -> El {
    let t = tone(k.dark);
    let q = &s.queries;
    let mut cols: Vec<Col> = q.columns.iter().filter_map(|c| Col::field(c)).collect();
    if !cols.iter().any(|c| c.id == "System.Title") {
        cols.push(Col::new("System.Title", "TITLE", 0.0, 0));
    }
    let (cols, dropped) = fit(cols, room - 16.0);
    let body = if q.running {
        empty(k, "Running the query", "The items show when Azure DevOps answers.")
    } else if let Some(error) = &q.run_error {
        empty(k, "The query did not run", "The reason is below.").child(col().key("query-error").max_w(640.0).px(16.0).child(words(error.clone(), BODY, t.danger).wrap().selectable(true)))
    } else if q.ran.is_none() {
        empty(k, "No results yet", "Choose a saved query, or set the rows and press Run.")
    } else if q.rows.is_empty() {
        empty(k, "No items match", "Change a row and run it again.")
    } else {
        grid::table(s, k, Screen::Query, cols, true)
    };
    col().key("query-results").w_full().grow(1.0).min_h(0.0).child(body).child(foot(s, k, dropped, room))
}

pub fn view(s: &App, k: &Kit, window: f32, layer: &mut Vec<El>) -> El {
    let page = col().key("query").w_full().grow(1.0).min_h(0.0);
    if s.project.is_none() {
        return page.child(grid::choose_project(s, k, "Queries belong to one project."));
    }
    let span = window - s.rail_w();
    let main = span - 1.0 - panes::shown(s, Pane::Saved, window, span);
    let list = if s.selected.is_some() && !s.queries.rows.is_empty() {
        let pane = panes::shown(s, Pane::Preview, window, main);
        let room = main - 1.0 - pane;
        panes::split(s, k, Pane::Preview, window, main, results(s, k, room), work::detail(s, k, pane, layer))
    } else {
        results(s, k, main).w_full().grow(1.0).min_h(0.0)
    };
    let work = col().key("query-main").w_full().grow(1.0).min_h(0.0).h_full().child(editor(s, k, main, layer)).child(rule(k)).child(list);
    page.child(panes::split(s, k, Pane::Saved, window, span, work, saved(s, k)))
}
