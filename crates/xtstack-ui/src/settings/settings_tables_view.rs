use rune::{El, Tx, col, icon, row};
use rune_kit::{Kit, glyphs};
use xtstack_core::storage::saved_settings::TableDensity;

use crate::app::App;
use crate::settings::settings_state::TableTab;
use crate::settings::settings_view::check_control;
use crate::widgets::controls::{Look, label, pill, words};
use crate::widgets::data_table;
use crate::widgets::theme::{corner, space, tone};
use crate::widgets::type_styles::{body_small_style, body_style};

/// A column every table keeps: shown as a static locked row rather than a disabled checkbox, so
/// assistive technology reads it in the normal flow and the reason is on the row.
fn always_row(k: &Kit, key: String, name: &str, note: &str) -> El {
    let t = tone(k.dark);
    let mut line = row()
        .key(key)
        .min_h(28.0)
        .gap(space::MD)
        .items_center()
        .label(format!("{name}, always shown"))
        .child(row().size(16.0, 16.0).items_center().justify_center().child(icon(&glyphs::LOCK, 12.0).color(t.second)))
        .child(words(name.to_owned(), body_style(), t.ink))
        .child(words("Always shown", body_small_style(), t.second));
    if !note.is_empty() {
        line = line.help(note.to_owned());
    }
    line
}

fn move_button(
    k: &Kit,
    key: String,
    glyph: &'static rune::Icon,
    name: &str,
    enabled: bool,
    act: impl Fn(&mut App, &mut Tx) + 'static,
) -> El {
    let t = tone(k.dark);
    row()
        .key(key)
        .size(28.0, 28.0)
        .items_center()
        .justify_center()
        .radius(corner::PILL)
        .hover_fill(t.ink.alpha(if enabled { 0.06 } else { 0.0 }))
        .role("button")
        .label(name.to_owned())
        .help(name.to_owned())
        .focusable(enabled)
        .aria_disabled(!enabled)
        .disabled(!enabled)
        .on_press(act)
        .child(icon(glyph, 12.0).color(if enabled { t.second } else { t.third }))
}

fn density_key(density: TableDensity) -> &'static str {
    match density {
        TableDensity::Compact => "compact",
        TableDensity::Comfortable => "comfortable",
        TableDensity::Spacious => "spacious",
    }
}

fn density_name(density: TableDensity) -> &'static str {
    match density {
        TableDensity::Compact => "Compact",
        TableDensity::Comfortable => "Comfortable",
        TableDensity::Spacious => "Spacious",
    }
}

pub(crate) fn table_section(s: &App, k: &Kit) -> El {
    let t = tone(k.dark);
    let tab = s.settings.as_ref().map_or(TableTab::Work, |form| form.table);
    let home = tab.home();
    let density = s.dash.settings.tables.density;
    let mut densities = row().w_full().gap(space::LG).items_center();
    for option in [TableDensity::Compact, TableDensity::Comfortable, TableDensity::Spacious] {
        let on = density == option;
        let look = if on { Look::Primary } else { Look::Outline };
        let (row_h, header_h) = data_table::density_metrics(option);
        densities = densities.child(
            pill(k, density_name(option), look)
                .help(format!(
                    "{} rows: {row_h} px high with a {header_h} px header, for Work, Sprint backlog, Query results and Pull requests",
                    density_name(option)
                ))
                .on_press(move |s: &mut App, _: &mut Tx| s.set_table_density(option))
                .build(k)
                .key(format!("table-density-{}", density_key(option)))
                .a11y_selected(on),
        );
    }
    let (row_h, header_h) = data_table::density_metrics(density);
    let density_hint =
        words(format!("{} · {row_h} px rows · {header_h} px header · all tables", density_name(density)), body_small_style(), t.second)
            .key("density-hint")
            .wrap();
    let mut tabs = row().w_full().gap(space::LG).items_center();
    for option in TableTab::ALL {
        let on = tab == option;
        let look = if on { Look::Primary } else { Look::Outline };
        tabs = tabs.child(
            pill(k, option.label(), look)
                .on_press(move |s: &mut App, _: &mut Tx| {
                    if let Some(form) = &mut s.settings {
                        form.table = option;
                    }
                })
                .build(k)
                .key(format!("table-tab-{}", option.key()))
                .a11y_selected(on),
        );
    }
    let choices = s.table_columns(home);
    let optional = choices.iter().filter(|choice| !choice.locked).count();
    let shown = choices.iter().filter(|choice| !choice.locked && choice.visible).count();
    let query_editable = home != crate::app::Screen::Query || (!s.queries.show_text && s.queries.text_only.is_none());
    // Pair columns into explicit rows so the visual reading order matches the stored order and a
    // lone last column keeps the same slot width (stable target positions across toggles).
    let mut columns = col().key("table-columns").w_full().gap(space::XXS);
    for pair in choices.chunks(2) {
        let mut line = row().w_full().gap(space::HUGE).items_center();
        for choice in pair {
            let base = format!("{}-{}", tab.key(), data_table::column_slug(choice.label));
            let id = choice.id.clone();
            let toggle = if choice.locked {
                always_row(k, format!("table-fixed-{base}"), choice.label, choice.note)
            } else {
                let on = choice.visible;
                check_control(
                    k,
                    format!("table-col-{base}"),
                    choice.label,
                    on,
                    choice.note,
                    query_editable,
                    move |s: &mut App, _: &mut Tx| s.set_table_column(home, &id, !on),
                )
            };
            let up = move_button(
                k,
                format!("table-up-{base}"),
                &glyphs::CHEVRON_UP,
                &format!("Move {} up", choice.label),
                query_editable && s.table_can_move(home, &choice.id, true),
                {
                    let id = choice.id.clone();
                    move |s: &mut App, _: &mut Tx| s.move_table_column(home, &id, true)
                },
            );
            let down = move_button(
                k,
                format!("table-down-{base}"),
                &glyphs::CHEVRON_DOWN,
                &format!("Move {} down", choice.label),
                query_editable && s.table_can_move(home, &choice.id, false),
                {
                    let id = choice.id.clone();
                    move |s: &mut App, _: &mut Tx| s.move_table_column(home, &id, false)
                },
            );
            line = line.child(
                row()
                    .w(0.0)
                    .grow(1.0)
                    .min_w(0.0)
                    .h(30.0)
                    .gap(space::XXS)
                    .items_center()
                    .child(toggle.grow(1.0).min_w(0.0))
                    .child(up)
                    .child(down),
            );
        }
        if pair.len() == 1 {
            line = line.child(row().w(0.0).grow(1.0));
        }
        columns = columns.child(line);
    }
    let count = match home {
        crate::app::Screen::Query => {
            format!("{shown} of {optional} optional columns shown. These columns belong to the current query; Save on this Mac keeps them.")
        }
        _ => format!("{shown} of {optional} optional columns shown. Changes save automatically on this computer."),
    };
    let query = s.queries.name.text.trim();
    let hint = if !query_editable {
        if s.queries.text_only.is_some() {
            "Query columns are locked because the WIQL text has a problem. Fix the text in Query, switch back to Rows, then return here to change columns.".to_owned()
        } else {
            "Query columns are locked while the WIQL text is shown. Switch Query back to Rows, then return here to change columns."
                .to_owned()
        }
    } else {
        match home {
        crate::app::Screen::Work => "ID and Title always show. Org only shows while viewing all projects. Missing plan replaces Changed while the missing-plan filter is on. On narrow windows optional columns fold away. Drag a header to reorder, drag its edge to resize, or double-click an edge to reset its width.".to_owned(),
        crate::app::Screen::PrList => "ID and Title always show. Org only shows while viewing all projects. Drag a header to reorder, or drag its edge to resize; double-click an edge to reset its width. On narrow windows optional columns fold away.".to_owned(),
        crate::app::Screen::Sprint => "ID and Title always show. Drag a header to reorder, or drag its edge to resize; double-click an edge to reset its width. On narrow windows optional columns fold away.".to_owned(),
        _ if query.is_empty() => "ID and Title always show. These columns belong to the unsaved query: changing them edits its definition and updates the table; run it again to refresh live data. Drag a header to reorder, drag its edge to resize, or double-click an edge to reset its width.".to_owned(),
        _ => format!("ID and Title always show. These columns belong to the query \"{query}\": changing them edits its definition and updates the table; run it again to refresh live data. Drag a header to reorder, drag its edge to resize, or double-click an edge to reset its width."),
        }
    };
    let show_all = pill(k, "Show all", Look::Quiet)
        .disabled(!query_editable || !s.table_has_hidden(home))
        .help("Show every optional column in this table")
        .on_press(move |s: &mut App, _: &mut Tx| s.show_all_table_columns(home))
        .build(k)
        .key("table-show-all");
    let reset = pill(k, "Reset table", Look::Quiet)
        .disabled(!query_editable || !s.table_customized(home))
        .help("Restore the default columns, order and widths for this table")
        .on_press(move |s: &mut App, _: &mut Tx| s.reset_table_layout(home))
        .build(k)
        .key("table-reset");
    col()
        .w_full()
        .gap(space::MD)
        .child(label("Row density", t.second))
        .child(densities)
        .child(density_hint)
        .child(label("Columns for", t.second))
        .child(tabs)
        .child(words(count, body_style(), t.ink).key("table-count").wrap())
        .child(columns)
        .child(row().w_full().gap(space::MD).items_center().child(row().grow(1.0)).child(show_all).child(reset))
        .child(words(hint, body_small_style(), t.second).key("table-hint").wrap())
}
