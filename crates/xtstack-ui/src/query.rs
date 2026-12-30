use rune::{El, ScrollSpec, Tx, col, el, row};
use rune_kit::{
    Kit, Menu, MenuItem, TextArea, TextAreaMetrics, TextInput, Tree, TreeItem, TreeRow,
    TreeSelectCause, TreeStyle,
};
use xtstack_core::wiql::{FIELDS, Op, field};

use crate::app::{App, ClauseRow, Pane, QueryNode, Screen};
use crate::grid::{self, Col, fit};
use crate::icons;
use crate::panes;
use crate::parts::{
    self, Look, chevron, dot, icon_pill, label, machine, note, pill, rule, screen_title,
    section_title, send_key, words,
};
use crate::theme::{self, body_medium_style, body_style, code_style, data_style, space, tone};
use crate::work::{self, empty};

pub const NAME_KEY: &str = "query-name";

fn toggle(name: &'static str) -> impl Fn(&mut App) {
    move |s: &mut App| {
        s.open_menu = if s.open_menu == Some(name) {
            None
        } else {
            Some(name)
        }
    }
}

/// A quiet underline trigger for a menu: the caption sits on one hairline, with a chevron.
fn quiet_trigger(
    k: &Kit,
    key: String,
    caption: String,
    about: String,
    open: bool,
    width: f32,
) -> El {
    let t = tone(k.dark);
    row()
        .key(key)
        .w(width)
        .h(32.0)
        .px(space::SM)
        .gap(space::SM)
        .items_center()
        .border_sides(
            [0.0, 0.0, if open { 2.0 } else { 1.0 }, 0.0],
            if open { t.marker } else { t.hairline },
        )
        .hover_fill(t.ink.alpha(0.04))
        .role("button")
        .label(about)
        .focusable(true)
        .expanded(open)
        .child(
            words(caption, body_style(), t.ink)
                .w(0.0)
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        )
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
    style.indent = 14.0;
    style.padding = 10.0;
    style.guides = true;
    style.guide = t.hairline;
    let style = style.radius(0.0).label(body_style(), t.ink, t.ink);
    let marker = t.marker;
    let tree = Tree::new(
        |s: &App| &s.queries.tree,
        |s: &mut App| &mut s.queries.tree,
        QueryNode::label,
    )
    .name("Saved queries")
    .row(|node, _| TreeItem::new(node.name.clone()))
    .row_el(move |_: &App, _: &QueryNode, row: &TreeRow<'_>, el: El| {
        if row.selected {
            el.border_sides([0.0, 0.0, 0.0, 2.0], marker)
        } else {
            el
        }
    })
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
        .child(
            col()
                .w_full()
                .px(space::LG)
                .pt(space::DENSE)
                .pb(space::MD)
                .gap(space::SM)
                .child(
                    row()
                        .w_full()
                        .items_center()
                        .child(section_title("Saved queries", t.ink)),
                )
                .child(parts::field(k, s.queries.search.focused, input)),
        )
        .child(rule(k))
        .child(tree);
    if s.queries.loading {
        pane = pane.child(
            col()
                .px(space::LG)
                .py(space::MD)
                .child(note(k, "Reading the saved queries.")),
        );
    }
    if let Some(error) = &s.queries.error {
        pane = pane.child(
            col()
                .key("query-tree-error")
                .w_full()
                .gap(space::MD)
                .items_start()
                .px(space::LG)
                .py(space::DENSE)
                .border_sides([1.0, 0.0, 0.0, 0.0], t.hairline)
                .child(words(error.clone(), body_style(), t.danger).wrap())
                .child(
                    pill(k, "Try again", Look::Outline)
                        .on_press(|s: &mut App| {
                            if let Some(place) = s.queries.place.clone() {
                                s.load_queries(place);
                            }
                        })
                        .build(k)
                        .key("query-tree-retry"),
                ),
        );
    }
    pane
}

const FIELD_MENUS: [&str; 24] = [
    "clause-field-0",
    "clause-field-1",
    "clause-field-2",
    "clause-field-3",
    "clause-field-4",
    "clause-field-5",
    "clause-field-6",
    "clause-field-7",
    "clause-op-0",
    "clause-op-1",
    "clause-op-2",
    "clause-op-3",
    "clause-op-4",
    "clause-op-5",
    "clause-op-6",
    "clause-op-7",
    "clause-pick-0",
    "clause-pick-1",
    "clause-pick-2",
    "clause-pick-3",
    "clause-pick-4",
    "clause-pick-5",
    "clause-pick-6",
    "clause-pick-7",
];
const MENU_ROWS: usize = 8;

fn clause(s: &App, k: &Kit, i: usize, clause: &ClauseRow, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let known = field(&clause.field);
    let name = known.map_or_else(|| clause.field.clone(), |f| f.label.to_owned());
    let menu_key = |kind: usize| {
        FIELD_MENUS
            .get(kind * MENU_ROWS + i)
            .copied()
            .filter(|_| i < MENU_ROWS)
    };
    let is_open = |key: Option<&'static str>| key.is_some() && s.open_menu == key;
    let lead = if i == 0 {
        row().w(48.0).child(label("Where", t.second))
    } else {
        let word = if clause.or { "Or" } else { "And" };
        row()
            .key(format!("clause-join-{i}"))
            .w(48.0)
            .h(32.0)
            .center()
            .hover_fill(t.ink.alpha(0.06))
            .role("button")
            .label(format!("{word}, row {}", i + 1))
            .help("Switch between And and Or")
            .focusable(true)
            .on_press(move |s: &mut App| s.queries.toggle_or(i))
            .child(words(
                word,
                body_medium_style(),
                if clause.or { t.ink } else { t.second },
            ))
    };
    let group = if i == 0 {
        row().w(28.0)
    } else {
        row()
            .key(format!("clause-group-{i}"))
            .size(28.0, 28.0)
            .center()
            .hover_fill(t.ink.alpha(0.06))
            .role("checkbox")
            .checked(clause.grouped)
            .label(format!("Group row {} with the row above", i + 1))
            .help("Put this row in brackets with the row above")
            .focusable(true)
            .on_press(move |s: &mut App| s.queries.toggle_group(i))
            .child(words(
                "( )",
                body_style(),
                if clause.grouped { t.ink } else { t.second },
            ))
    };
    let field_key = menu_key(0);
    let mut fields = Menu::new(format!("clause-fields-{i}"))
        .trigger(match field_key {
            Some(key) => quiet_trigger(
                k,
                key.to_owned(),
                name.clone(),
                format!("Field: {name}"),
                is_open(field_key),
                124.0,
            )
            .on_press(toggle(key)),
            None => quiet_trigger(
                k,
                format!("clause-field-{i}"),
                name.clone(),
                format!("Field: {name}"),
                false,
                124.0,
            )
            .aria_disabled(true),
        })
        .open(is_open(field_key))
        .on_close(|s: &mut App| s.open_menu = None);
    if is_open(field_key) {
        for def in &FIELDS {
            let reference = def.reference;
            fields = fields.item(
                MenuItem::new(def.label)
                    .key(format!(
                        "field-{}",
                        def.label.to_lowercase().replace(' ', "-")
                    ))
                    .checked(clause.field == reference)
                    .on_select_tx(move |s: &mut App, _: &mut Tx| {
                        s.queries.set_field(i, reference);
                        s.open_menu = None;
                    }),
            );
        }
    }
    let op_key = menu_key(1);
    let mut ops = Menu::new(format!("clause-ops-{i}"))
        .trigger(match op_key {
            Some(key) => quiet_trigger(
                k,
                key.to_owned(),
                clause.op.label().into(),
                format!("Operator: {}", clause.op.label()),
                is_open(op_key),
                108.0,
            )
            .on_press(toggle(key)),
            None => quiet_trigger(
                k,
                format!("clause-op-{i}"),
                clause.op.label().into(),
                format!("Operator: {}", clause.op.label()),
                false,
                108.0,
            )
            .aria_disabled(true),
        })
        .open(is_open(op_key))
        .on_close(|s: &mut App| s.open_menu = None);
    if is_open(op_key) {
        let allowed = Op::for_kind(known.map_or(xtstack_core::wiql::Kind::Text, |f| f.kind));
        for (n, &op) in allowed.iter().enumerate() {
            ops = ops.item(
                MenuItem::new(op.label())
                    .key(format!("op-{n}"))
                    .checked(clause.op == op)
                    .on_select_tx(move |s: &mut App, _: &mut Tx| {
                        s.queries.set_op(i, op);
                        s.open_menu = None;
                    }),
            );
        }
    }
    let mut line = row()
        .key(format!("clause-{i}"))
        .w_full()
        .gap(space::SM)
        .items_center()
        .child(lead)
        .child(group)
        .child(fields.build(k, layer))
        .child(ops.build(k, layer));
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
        line = line.child(
            col()
                .w(0.0)
                .grow(1.0)
                .min_w(70.0)
                .max_w(420.0)
                .child(parts::field(k, clause.value.focused, input)),
        );
        let choices = if is_open(menu_key(2)) {
            s.value_choices(&clause.field)
        } else {
            Vec::new()
        };
        if let Some(key) = menu_key(2) {
            let open = is_open(Some(key));
            let trigger = row()
                .key(key)
                .size(28.0, 28.0)
                .center()
                .border_sides(
                    [0.0, 0.0, if open { 2.0 } else { 1.0 }, 0.0],
                    if open { t.marker } else { t.hairline },
                )
                .hover_fill(t.ink.alpha(0.04))
                .role("button")
                .label(format!("Choose a value for {name}"))
                .focusable(true)
                .expanded(open)
                .on_press(toggle(key))
                .child(chevron(t.second));
            let mut menu = Menu::new(format!("clause-picks-{i}"))
                .trigger(trigger)
                .open(open)
                .on_close(|s: &mut App| s.open_menu = None);
            if choices.is_empty() && open {
                menu = menu.item(
                    MenuItem::new("Type a value")
                        .key("none")
                        .aria_disabled(true),
                );
            }
            let list = matches!(clause.op, Op::In | Op::NotIn);
            for (n, choice) in choices.into_iter().enumerate() {
                let shown = choice.clone();
                menu = menu.item(MenuItem::new(shown).key(format!("pick-{n}")).on_select_tx(
                    move |s: &mut App, _: &mut Tx| {
                        let before = s
                            .queries
                            .clauses
                            .get(i)
                            .map(|c| c.value.text.trim().to_owned())
                            .unwrap_or_default();
                        let value = if list && !before.is_empty() {
                            format!("{before}, {choice}")
                        } else {
                            choice.clone()
                        };
                        s.queries.set_value(i, &value);
                        s.open_menu = None;
                    },
                ));
            }
            line = line.child(menu.build(k, layer));
        }
    }
    line = line.child(
        icon_pill(k, &icons::CLOSE, "Remove this row", "Remove this row")
            .key(format!("clause-remove-{i}"))
            .on_press(move |s: &mut App| s.queries.remove_clause(i)),
    );
    let next = s.queries.clauses.get(i + 1).is_some_and(|c| c.grouped);
    let accent = clause.grouped || next;
    row()
        .w_full()
        .py(space::XS)
        .pl(if accent { space::MD } else { space::DENSE })
        .border_sides([0.0, 0.0, 0.0, if accent { 2.0 } else { 0.0 }], t.marker)
        .child(line)
}

fn column_menu(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    grid::columns_control(s, k, Screen::Query, layer)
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
    // The Saira page title shares the toolbar row, so the collapsed editor never grows a tall band
    // and the results keep their room at 1100x640 with 125% text.
    let mut head = row()
        .key("query-head")
        .w_full()
        .h(56.0)
        .gap(space::MD)
        .items_center()
        .child(
            screen_title("Query", t.ink)
                .key("screen-title")
                .role("heading"),
        )
        .child(el().w(1.0).h(18.0).fill(t.hairline).a11y_hidden())
        .child(
            col()
                .w(0.0)
                .grow(1.0)
                .min_w(120.0)
                .max_w(360.0)
                .child(parts::field(k, q.name.focused, name)),
        )
        .child(row().grow(1.0));
    if local.is_some() {
        head = head.child(
            pill(k, "Remove", Look::Quiet)
                .help(format!("Remove this query from {}", machine()))
                .on_press(|s: &mut App| s.forget_query())
                .build(k)
                .key("query-remove"),
        );
    }
    let wrong = q.empty_value();
    let save = if local.is_some() || compact {
        "Save".to_owned()
    } else {
        format!("Save on {}", machine())
    };
    let run_blocked = q.running || wrong.is_some();
    let run_look = if run_blocked {
        Look::Outline
    } else {
        Look::Primary
    };
    let head = head
        .child(
            pill(k, &save, Look::Quiet)
                .help(format!(
                    "Keeps the query on {}. Azure DevOps is not changed.",
                    machine()
                ))
                .disabled(empty_name)
                .on_press(|s: &mut App| s.save_query())
                .build(k)
                .key("query-save"),
        )
        .child(
            pill(k, if compact { "New" } else { "New query" }, Look::Quiet)
                .help("Start a new query")
                .on_press(|s: &mut App| s.new_query())
                .build(k)
                .key("query-new"),
        )
        .child(
            pill(
                k,
                &if compact {
                    "Run".to_owned()
                } else {
                    format!("Run  {}", send_key())
                },
                run_look,
            )
            .disabled(run_blocked)
            .help(format!("Run this query ({})", send_key()))
            .on_press(|s: &mut App| s.run_query())
            .build(k)
            .key("query-run"),
        );
    // Rows/WIQL and Flat/Tree are view toggles, so they stay compact pill segmented controls;
    // page-level Backlog/Taskboard in Sprint are the underline tabs.
    let modes = parts::segmented(
        k,
        "query-mode",
        &[("Rows", "mode-rows"), ("WIQL text", "mode-text")],
        usize::from(q.show_text),
        None,
        |s: &mut App, i, _: &mut Tx| {
            s.queries.show_text = i == 1;
            if i == 0 {
                s.queries.rows_open = true;
            }
        },
    );
    let shape = parts::segmented(
        k,
        "query-shape",
        &[("Flat list", "shape-flat"), ("Tree", "shape-tree")],
        usize::from(q.as_tree),
        None,
        |s: &mut App, i, _: &mut Tx| s.queries.set_tree(i == 1),
    );
    let collapsed = !q.show_text
        && q.text_only.is_none()
        && q.ran.is_some()
        && q.run_error.is_none()
        && !q.rows_open;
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
                        let list: Vec<&str> = value
                            .split(',')
                            .map(str::trim)
                            .filter(|v| !v.is_empty())
                            .collect();
                        if list.is_empty() {
                            format!("{name} {}", c.op.label())
                        } else {
                            format!("{name} {} {}", c.op.label(), list.join(", "))
                        }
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
        let summary = if parts.is_empty() {
            "Every work item".to_owned()
        } else {
            parts.join(" ")
        };
        row()
            .key("query-summary")
            .w_full()
            .min_h(32.0)
            .gap(space::MD)
            .items_center()
            .child(label("Where", t.second))
            .child(
                words(summary.clone(), data_style(), t.ink)
                    .w(0.0)
                    .grow(1.0)
                    .min_w(0.0)
                    .truncate()
                    .help(summary),
            )
            .child(
                pill(k, "Edit query", Look::Quiet)
                    .on_press(|s: &mut App| s.queries.rows_open = true)
                    .build(k)
                    .key("query-edit"),
            )
    } else if q.show_text {
        let mut code = k.clone();
        code.metrics.text_area = Some(TextAreaMetrics {
            style: code_style(),
            padding: 0.0,
        });
        let input = TextArea::new(&q.text)
            .plain()
            .width(None)
            .auto_grow(6, 10)
            .return_inserts_newline(true)
            .label("WIQL text")
            .on_edit(|s: &mut App| &mut s.queries.text)
            .on_change(|s: &mut App, _| s.queries.text_changed())
            .on_key(App::on_confirm_key)
            .build(&code)
            .key("query-text");
        let mut out = col()
            .w_full()
            .gap(space::SM)
            .py(space::SM)
            .child(parts::field(k, q.text.focused, input));
        if let Some(reason) = &q.text_only {
            out = out.child(
                words(
                    format!("The rows cannot show this text. {reason} It can still run."),
                    body_style(),
                    t.second,
                )
                .key("query-text-only")
                .wrap(),
            );
        }
        out
    } else if let Some(reason) = &q.text_only {
        col()
            .key("query-text-only")
            .w_full()
            .gap(space::MD)
            .items_start()
            .px(space::LG)
            .py(space::MD)
            .child(
                words(
                    format!("The rows cannot show this query. {reason}"),
                    body_style(),
                    t.ink,
                )
                .wrap(),
            )
            .child(
                pill(k, "Show the WIQL text", Look::Quiet)
                    .on_press(|s: &mut App| s.queries.show_text = true)
                    .build(k)
                    .key("query-show-text"),
            )
    } else {
        let mut out = col().key("query-clauses").w_full();
        for (i, row) in q.clauses.iter().enumerate() {
            out = out.child(clause(s, k, i, row, layer));
            if i + 1 < q.clauses.len() {
                out = out.child(rule(k));
            }
        }
        if q.clauses.is_empty() {
            out = out.child(
                col()
                    .px(space::LG)
                    .py(space::MD)
                    .child(note(k, "No rows: the query returns every item.")),
            );
        }
        out
    };
    let tools = if collapsed {
        let mut lead = row().gap(space::MD).items_center();
        if q.text_only.is_none() {
            lead = lead.child(shape).child(column_menu(s, k, layer));
        }
        if width < 620.0 {
            col()
                .key("query-tools")
                .w_full()
                .gap(space::XS)
                .py(space::XXS)
                .border_sides([1.0, 0.0, 0.0, 0.0], t.hairline)
                .child(
                    row()
                        .w_full()
                        .min_h(28.0)
                        .gap(space::MD)
                        .items_center()
                        .child(lead)
                        .child(row().grow(1.0)),
                )
                .child(
                    row()
                        .w_full()
                        .min_h(28.0)
                        .items_center()
                        .child(row().grow(1.0))
                        .child(modes),
                )
        } else {
            row()
                .key("query-tools")
                .w_full()
                .h(42.0)
                .gap(space::LG)
                .items_center()
                .border_sides([1.0, 0.0, 0.0, 0.0], t.hairline)
                .child(lead)
                .child(row().grow(1.0))
                .child(modes)
        }
    } else {
        let mut lead = row().gap(space::MD).items_center();
        if !q.show_text && q.text_only.is_none() {
            lead = lead.child(
                pill(k, "Add row", Look::Quiet)
                    .on_press(|s: &mut App| s.queries.add_clause())
                    .build(k)
                    .key("clause-add"),
            );
        }
        if !q.show_text && q.text_only.is_none() {
            lead = lead.child(shape).child(column_menu(s, k, layer));
        }
        if wrong.is_some() {
            lead = lead.child(
                words("Enter a value in each row.", body_style(), t.danger).key("query-problem"),
            );
        }
        if width < 720.0 {
            col()
                .key("query-tools")
                .w_full()
                .gap(space::XS)
                .py(space::XXS)
                .border_sides([1.0, 0.0, 0.0, 0.0], t.hairline)
                .child(
                    row()
                        .w_full()
                        .min_h(28.0)
                        .gap(space::MD)
                        .items_center()
                        .child(lead)
                        .child(row().grow(1.0)),
                )
                .child(
                    row()
                        .w_full()
                        .min_h(28.0)
                        .items_center()
                        .child(row().grow(1.0))
                        .child(modes),
                )
        } else {
            row()
                .key("query-tools")
                .w_full()
                .h(42.0)
                .gap(space::LG)
                .items_center()
                .border_sides([1.0, 0.0, 0.0, 0.0], t.hairline)
                .child(lead)
                .child(row().grow(1.0))
                .child(modes)
        }
    };
    col()
        .key("query-editor")
        .w_full()
        .px(space::XL)
        .child(col().key("screen-head").w_full().child(head))
        .child(rule(k))
        .child(
            col()
                .key("query-body")
                .w_full()
                .max_h(224.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(body),
        )
        .child(tools)
}

fn foot(s: &App, k: &Kit, dropped: usize, room: f32) -> El {
    let t = tone(k.dark);
    let q = &s.queries;
    let mut bar = row()
        .key("query-foot")
        .w_full()
        .min_h(32.0)
        .py(space::XS)
        .px(space::XL)
        .gap(space::LG)
        .items_center()
        .fill(t.panel)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.hairline)
        .clip_x();
    if q.ran.is_some() && q.run_error.is_none() && !q.running {
        bar = bar.child(
            words(
                format!(
                    "{} {}",
                    q.found,
                    if q.found == 1 { "item" } else { "items" }
                ),
                data_style(),
                t.ink,
            )
            .key("query-count"),
        );
    }
    if q.is_stale() {
        bar = bar.child(
            row()
                .key("query-stale")
                .gap(space::SM)
                .items_center()
                .child(dot(t.marker))
                .child(words("Changed since the last run", body_style(), t.ink)),
        );
    }
    if dropped > 0 {
        bar = bar.child(
            words(
                format!(
                    "{dropped} {} hidden",
                    if dropped == 1 { "column" } else { "columns" }
                ),
                body_style(),
                t.second,
            )
            .key("query-dropped"),
        );
    }
    if let Some(first) = q.notes.first() {
        bar = bar.child(
            words(first.clone(), body_style(), t.danger)
                .key("query-notes")
                .w(0.0)
                .grow(1.0)
                .min_w(0.0)
                .truncate()
                .help(q.notes.join("\n")),
        );
    } else {
        bar = bar.child(row().grow(1.0));
    }
    let _ = room;
    bar.child(crate::account_button(s, k))
}

fn results(s: &App, k: &Kit, room: f32) -> El {
    let t = tone(k.dark);
    let q = &s.queries;
    let cols: Vec<Col> = grid::effective_query_columns(&q.columns)
        .iter()
        .filter_map(|c| Col::field(c))
        .collect();
    let (cols, dropped) = fit(cols, room - 16.0);
    let body = if q.running {
        empty(
            k,
            "Running the query",
            "The items show when Azure DevOps answers.",
        )
    } else if let Some(error) = &q.run_error {
        empty(k, "The query did not run", "The reason is below.").child(
            col().key("query-error").max_w(640.0).px(space::XL).child(
                words(error.clone(), body_style(), t.danger)
                    .wrap()
                    .selectable(true),
            ),
        )
    } else if q.ran.is_none() {
        empty(
            k,
            "No results yet",
            "Choose a saved query, or set the rows and press Run.",
        )
    } else if q.rows.is_empty() {
        empty(k, "No items match", "Change a row and run it again.")
    } else {
        grid::table(s, k, Screen::Query, cols, true)
    };
    col()
        .key("query-results")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(body)
        .child(foot(s, k, dropped, room))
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
        panes::split(
            s,
            k,
            Pane::Preview,
            window,
            main,
            results(s, k, room),
            work::detail(s, k, pane, layer),
        )
    } else {
        results(s, k, main).w_full().grow(1.0).min_h(0.0)
    };
    let work = col()
        .key("query-main")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .h_full()
        .child(editor(s, k, main, layer))
        .child(rule(k))
        .child(list);
    page.child(panes::split(
        s,
        k,
        Pane::Saved,
        window,
        span,
        work,
        saved(s, k),
    ))
}
