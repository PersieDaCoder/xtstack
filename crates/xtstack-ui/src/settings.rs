use xtstack_core::store::{FontPrefs, TableDensity, ThemeChoice};

use rune::{El, Tx, col, el, icon, row};
use rune_kit::{Combobox, ComboboxOption, Dialog, Kit, glyphs};

use crate::app::{App, FontSlot, InstallState, SCALES, TableTab, UpdateState};
use crate::grid;
use crate::parts::{Look, chevron, label, never_enter, pill, rule, section_title, words};
use crate::theme::{
    body_medium_style, body_small_style, body_style, data_style, font_options, font_present,
    font_sample_style, item_title_style, space, tone, tone_for,
};

const WIDTH: f32 = 1120.0;
/// Clear space between the dialog and the window edges.
const MARGIN: f32 = 24.0;
const NAME_W: f32 = 200.0;
/// Four theme cards share one row from this width of the control column.
const FOUR_CARDS_W: f32 = 760.0;

const SWITCHES: [&str; 9] = [
    "New comments on my pull requests",
    "Failed checks and conflicts",
    "Merged pull requests",
    "Reviews that need me",
    "The author answered my comments",
    "Votes on my pull requests",
    "Somebody mentions me",
    "Work items assigned to me",
    "Comments and new states on my work items",
];

/// A flat square checkbox: a hairline square at rest, a marker square and tick when on.
pub fn check_line(
    k: &Kit,
    key: String,
    name: &str,
    on: bool,
    act: impl Fn(&mut App, &mut Tx) + 'static,
) -> El {
    check_control(k, key, name, on, "", true, act)
}

fn check_control(
    k: &Kit,
    key: String,
    name: &str,
    on: bool,
    help: &str,
    enabled: bool,
    act: impl Fn(&mut App, &mut Tx) + 'static,
) -> El {
    let t = tone(k.dark);
    let ink = if enabled { t.ink } else { t.second };
    let mark = if enabled { t.marker } else { t.second };
    let mut line = row()
        .key(key)
        .min_h(28.0)
        .gap(space::MD)
        .items_center()
        .hover_fill(t.ink.alpha(0.04))
        .role("checkbox")
        .label(name.to_owned())
        .checked(on)
        .focusable(enabled)
        .aria_disabled(!enabled)
        .disabled(!enabled)
        .on_press(move |s: &mut App, tx: &mut Tx| {
            if enabled {
                act(s, tx);
            }
        })
        .child(
            row()
                .size(16.0, 16.0)
                .items_center()
                .justify_center()
                .radius(2.0)
                .border(1.0, if on { mark } else { t.hairline })
                .children(on.then(|| words("\u{2713}", body_style(), mark))),
        )
        .child(words(name.to_owned(), body_style(), ink));
    if !help.is_empty() {
        line = line.help(help.to_owned());
    }
    line
}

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
        .child(
            row()
                .size(16.0, 16.0)
                .items_center()
                .justify_center()
                .child(icon(&glyphs::LOCK, 12.0).color(t.second)),
        )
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
        .radius(999.0)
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

fn table_section(s: &App, k: &Kit) -> El {
    let t = tone(k.dark);
    let tab = s
        .settings
        .as_ref()
        .map_or(TableTab::Work, |form| form.table);
    let home = tab.home();
    let density = s.dash.settings.tables.density;
    let mut densities = row().w_full().gap(space::LG).items_center();
    for option in [
        TableDensity::Compact,
        TableDensity::Comfortable,
        TableDensity::Spacious,
    ] {
        let on = density == option;
        let look = if on { Look::Primary } else { Look::Outline };
        let (row_h, header_h) = grid::density_metrics(option);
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
    let (row_h, header_h) = grid::density_metrics(density);
    let density_hint = words(
        format!(
            "{} · {row_h} px rows · {header_h} px header · all tables",
            density_name(density)
        ),
        body_small_style(),
        t.second,
    )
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
    let shown = choices
        .iter()
        .filter(|choice| !choice.locked && choice.visible)
        .count();
    let query_editable = home != crate::app::Screen::Query
        || (!s.queries.show_text && s.queries.text_only.is_none());
    // Pair columns into explicit rows so the visual reading order matches the stored order and a
    // lone last column keeps the same slot width (stable target positions across toggles).
    let mut columns = col().key("table-columns").w_full().gap(space::XXS);
    for pair in choices.chunks(2) {
        let mut line = row().w_full().gap(space::HUGE).items_center();
        for choice in pair {
            let base = format!("{}-{}", tab.key(), grid::column_slug(choice.label));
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
        crate::app::Screen::Query => format!(
            "{shown} of {optional} optional columns shown. These columns belong to the current query; Save on this Mac keeps them."
        ),
        _ => format!(
            "{shown} of {optional} optional columns shown. Changes save automatically on this computer."
        ),
    };
    let query = s.queries.name.text.trim();
    let hint = if !query_editable {
        if s.queries.text_only.is_some() {
            "Query columns are locked because the WIQL text has a problem. Fix the text in Query, switch back to Rows, then return here to change columns.".to_owned()
        } else {
            "Query columns are locked while the WIQL text is shown. Switch Query back to Rows, then return here to change columns.".to_owned()
        }
    } else {
        match home {
        crate::app::Screen::Work => "ID and Title always show. Org only shows while viewing all projects. Missing plan replaces Changed while the missing-plan filter is on. On narrow windows optional columns fold away. Drag a header to reorder, drag its edge to resize, or double-click an edge to reset its width.".to_owned(),
        crate::app::Screen::Inbox => "ID and Title always show. Org only shows while viewing all projects. Drag a header to reorder, or drag its edge to resize; double-click an edge to reset its width. On narrow windows optional columns fold away.".to_owned(),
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
        .child(
            row()
                .w_full()
                .gap(space::MD)
                .items_center()
                .child(row().grow(1.0))
                .child(show_all)
                .child(reset),
        )
        .child(
            words(hint, body_small_style(), t.second)
                .key("table-hint")
                .wrap(),
        )
}

fn update_block(s: &App, k: &Kit) -> El {
    let t = tone(k.dark);
    let (message, ink) = match &s.update {
        UpdateState::Idle => ("Not checked yet.".to_owned(), t.second),
        UpdateState::Checking => ("Checking for updates...".to_owned(), t.second),
        UpdateState::Latest { version, .. } => {
            (format!("You have the latest version, {version}."), t.second)
        }
        UpdateState::Newer { version, .. } => (
            format!(
                "Version {version} is available. You have {}.",
                crate::VERSION
            ),
            t.ink,
        ),
        UpdateState::Failed(error) => (format!("Update check failed: {error}."), t.danger),
    };
    let check = if s.update.checking() {
        "Checking..."
    } else {
        "Check for updates"
    };
    let head = row()
        .w_full()
        .gap(space::LG)
        .items_center()
        .child(
            words(format!("XTStack {}", crate::VERSION), data_style(), t.ink)
                .key("current-version"),
        )
        .child(row().grow(1.0))
        .child(
            pill(k, check, Look::Quiet)
                .disabled(s.update.checking())
                .on_press(|s: &mut App, _: &mut Tx| s.check_update())
                .build(k)
                .key("update-check"),
        );
    let mut status = row().w_full().gap(space::LG).items_center().child(
        words(message, body_style(), ink)
            .key("update-status")
            .wrap(),
    );
    if s.update.url().is_some() {
        status = status.child(row().grow(1.0)).child(
            pill(k, "Open release", Look::Quiet)
                .help("Open the release page in the browser")
                .on_press(|s: &mut App, tx: &mut Tx| s.open_update(tx))
                .build(k)
                .key("update-open"),
        );
    }
    let mut block = col().w_full().gap(space::MD).child(head).child(status);
    let newer = s.update.available_version();
    match &s.install {
        InstallState::Idle => {
            if let Some(version) = newer {
                block = block.child(
                    row()
                        .w_full()
                        .gap(space::LG)
                        .items_center()
                        .child(row().grow(1.0))
                        .child(
                            pill(k, &format!("Update to {version}"), Look::Primary)
                                .help("Download and install this version")
                                .on_press(|s: &mut App, _: &mut Tx| s.install_update())
                                .build(k)
                                .key("update-install"),
                        ),
                );
            }
        }
        InstallState::Downloading { version } => {
            block = block.child(
                words(
                    format!("Downloading XTStack {version}..."),
                    body_style(),
                    t.second,
                )
                .key("update-install-status")
                .wrap(),
            );
        }
        InstallState::Ready { version, .. } => {
            block = block
                .child(
                    words(
                        format!("XTStack {version} is ready. Restart and update."),
                        body_style(),
                        t.ink,
                    )
                    .key("update-install-status")
                    .wrap(),
                )
                .child(
                    row()
                        .w_full()
                        .gap(space::LG)
                        .items_center()
                        .child(row().grow(1.0))
                        .child(
                            pill(k, "Restart and update", Look::Primary)
                                .on_press(|s: &mut App, tx: &mut Tx| s.restart_update(tx))
                                .build(k)
                                .key("update-restart"),
                        ),
                );
            if let Some(error) = &s.update_restart_error {
                block = block.child(
                    words(error.clone(), body_style(), t.danger)
                        .key("update-restart-error")
                        .wrap(),
                );
            }
        }
        InstallState::Installing { version } => {
            block = block.child(
                words(
                    format!("Installing XTStack {version}. The app will restart."),
                    body_style(),
                    t.second,
                )
                .key("update-install-status")
                .wrap(),
            );
        }
        InstallState::Failed { version, error } => {
            block = block.child(
                words(
                    format!("The update to {version} did not finish: {error}"),
                    body_style(),
                    t.danger,
                )
                .key("update-install-error")
                .wrap(),
            );
            if let Some(version) = newer {
                block = block.child(
                    row()
                        .w_full()
                        .gap(space::LG)
                        .items_center()
                        .child(row().grow(1.0))
                        .child(
                            pill(k, &format!("Try update to {version} again"), Look::Outline)
                                .on_press(|s: &mut App, _: &mut Tx| s.install_update())
                                .build(k)
                                .key("update-install"),
                        ),
                );
            }
        }
    }
    match &s.update_open_error {
        Some(error) => block.child(
            words(error.clone(), body_style(), t.danger)
                .key("update-open-error")
                .wrap(),
        ),
        None => block,
    }
}

/// One settings group: its name and a short note on the left, its controls on the right.
fn section(k: &Kit, key: &'static str, name: &str, note: &str, controls: El) -> El {
    let t = tone(k.dark);
    let mut head = col()
        .w(NAME_W)
        .gap(space::XS)
        .child(section_title(name.to_owned(), t.ink));
    if !note.is_empty() {
        head = head.child(words(note.to_owned(), body_small_style(), t.second).wrap());
    }
    row()
        .key(key)
        .w_full()
        .gap(space::XXXL)
        .items_start()
        .child(head)
        .child(col().w(0.0).grow(1.0).min_w(0.0).child(controls))
}

fn mode_section(k: &Kit) -> El {
    let mut modes = row().w_full().gap(space::LG).items_center();
    for (dark, name, key) in [
        (true, "Dark", "theme-dark"),
        (false, "Light", "theme-light"),
    ] {
        let on = k.dark == dark;
        let look = if on { Look::Primary } else { Look::Outline };
        modes = modes.child(
            pill(k, name, look)
                .on_press(move |s: &mut App, tx: &mut Tx| s.set_theme(dark, tx))
                .build(k)
                .key(key)
                .a11y_selected(on),
        );
    }
    section(
        k,
        "settings-mode",
        "Mode",
        "Follows the system by default.",
        modes,
    )
}

/// A small copy of the My work screen in a theme's own colours: rail, title, primary action, a
/// selected row, a link and a failure.
fn theme_picture(choice: ThemeChoice, dark: bool) -> El {
    let p = tone_for(choice, dark);
    let mut rail = col()
        .w(28.0)
        .h_full()
        .py(space::DENSE)
        .gap(space::MD)
        .fill(p.panel)
        .border_sides([0.0, 1.0, 0.0, 0.0], p.hairline);
    for on in [true, false, false, false] {
        rail = rail.child(
            row()
                .w_full()
                .h(10.0)
                .gap(space::SM)
                .items_center()
                .child(
                    el().w(2.0)
                        .h_full()
                        .children(on.then(|| el().w(2.0).h_full().fill(p.marker))),
                )
                .child(
                    el().size(10.0, 10.0)
                        .radius(2.0)
                        .fill(if on { p.ink } else { p.third }),
                ),
        );
    }
    let title = row()
        .w_full()
        .h(34.0)
        .px(space::MD)
        .items_center()
        .child(words("My work", body_medium_style(), p.ink))
        .child(row().grow(1.0))
        .child(
            row()
                .h(18.0)
                .px(space::MD)
                .items_center()
                .radius(999.0)
                .fill(p.fill)
                .child(words("New", body_small_style(), p.on_fill)),
        );
    let line = |id: &'static str, name: &'static str, ink, dot| {
        row()
            .w_full()
            .h(28.0)
            .px(space::MD)
            .gap(space::SM)
            .items_center()
            .border_sides([1.0, 0.0, 0.0, 0.0], p.hairline)
            .child(words(id, data_style(), p.second))
            .child(
                col()
                    .w(0.0)
                    .grow(1.0)
                    .min_w(0.0)
                    .child(words(name, body_small_style(), ink).truncate()),
            )
            .child(el().size(8.0, 8.0).radius(999.0).fill(dot))
    };
    row()
        .w_full()
        .h(120.0)
        .fill(p.canvas)
        .clip_rounded(2.0)
        .a11y_hidden()
        .child(rail)
        .child(
            col()
                .w(0.0)
                .grow(1.0)
                .min_w(0.0)
                .h_full()
                .child(title)
                .child(line("1042", "Room picker", p.ink, p.active).fill(p.lift))
                .child(line("1043", "Linked item", p.active, p.marker))
                .child(line("1044", "Failed check", p.danger, p.danger)),
        )
}

fn theme_card(k: &Kit, choice: ThemeChoice, on: bool) -> El {
    let t = tone(k.dark);
    let name = choice.label();
    // Some families name their dark and light variants; "Dark" and "Light" are the Mode control.
    let variant = match choice.mode_label(k.dark) {
        "Dark" | "Light" => "",
        named => named,
    };
    let (width, edge) = if on {
        (2.0, t.marker)
    } else {
        (1.0, t.outline)
    };
    let mut caption = row()
        .w_full()
        .h(20.0)
        .gap(space::SM)
        .items_center()
        .child(words(name, body_medium_style(), t.ink));
    if !variant.is_empty() {
        caption = caption.child(words(variant, body_small_style(), t.second));
    }
    if on {
        caption = caption
            .child(row().grow(1.0))
            .child(words("\u{2713}", body_style(), t.marker).a11y_hidden());
    }
    col()
        .key(format!("palette-{}", choice.key()))
        .w(0.0)
        .grow(1.0)
        .min_w(0.0)
        .gap(space::SM)
        .role("button")
        .label(format!("{name} {variant}").trim().to_owned())
        .focusable(true)
        .a11y_selected(on)
        .on_press(move |s: &mut App, _: &mut Tx| s.set_palette(choice))
        .child(
            col()
                .w_full()
                .px(space::XS)
                .py(space::XS)
                .radius(2.0)
                .border(width, edge)
                .child(theme_picture(choice, k.dark)),
        )
        .child(caption)
}

fn theme_section(s: &App, k: &Kit, room: f32) -> El {
    let per_row = if room >= FOUR_CARDS_W { 4 } else { 2 };
    let mut cards = col().key("theme-cards").w_full().gap(space::XL);
    for some in ThemeChoice::ALL.chunks(per_row) {
        let mut line = row().w_full().gap(space::XL).items_start();
        for &choice in some {
            line = line.child(theme_card(k, choice, s.dash.settings.theme == choice));
        }
        cards = cards.child(line);
    }
    section(
        k,
        "settings-theme",
        "Theme",
        "Each picture shows the theme in the current mode.",
        cards,
    )
}

/// The first entry of each font list. No family can have this name: it holds a line break.
const DEFAULT_FONT: &str = "xtstack\ndefault";

fn system_font(slot: FontSlot) -> (&'static str, &'static str) {
    match slot {
        FontSlot::Text => (FontPrefs::SYSTEM_TEXT, "System font"),
        FontSlot::Data => (FontPrefs::SYSTEM_DATA, "System monospaced font"),
    }
}

fn default_font(slot: FontSlot) -> &'static str {
    match slot {
        FontSlot::Text => "XTStack default (Saira, Host Grotesk)",
        FontSlot::Data => "XTStack default (Martian Mono)",
    }
}

fn picked_font(s: &App, slot: FontSlot) -> Option<&str> {
    match slot {
        FontSlot::Text => s.dash.settings.fonts.text.as_deref(),
        FontSlot::Data => s.dash.settings.fonts.data.as_deref(),
    }
}

fn font_name(s: &App, slot: FontSlot) -> String {
    match picked_font(s, slot) {
        None => default_font(slot).to_owned(),
        Some(name) if name == system_font(slot).0 => system_font(slot).1.to_owned(),
        Some(name) => name.to_owned(),
    }
}

/// Every family on this computer. Data and code list the monospaced families first; the others
/// stay available below them.
fn font_choices(slot: FontSlot) -> Vec<ComboboxOption> {
    let (system, system_name) = system_font(slot);
    let mut out = vec![
        ComboboxOption::new(DEFAULT_FONT, default_font(slot)),
        ComboboxOption::new(system, system_name),
    ];
    let option = |o: &crate::theme::FontOption| {
        let detail = match (o.mono, o.included) {
            (true, true) => "Monospaced \u{00B7} included",
            (true, false) => "Monospaced",
            (false, true) => "Included",
            (false, false) => "",
        };
        ComboboxOption::new(o.name, o.name).detail(detail)
    };
    let all = font_options();
    if slot == FontSlot::Data {
        out.extend(all.iter().filter(|o| o.mono).map(option));
        out.extend(all.iter().filter(|o| !o.mono).map(option));
    } else {
        out.extend(all.iter().map(option));
    }
    out
}

fn font_picker(s: &App, k: &Kit, slot: FontSlot, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let at = slot as usize;
    let state = &s.font_picks[at];
    let open = state.is_open();
    let options = if open { font_choices(slot) } else { Vec::new() };
    let caption = font_name(s, slot);
    let trigger = row()
        .key(slot.key())
        .w_full()
        .h(30.0)
        .px(space::SM)
        .gap(space::SM)
        .items_center()
        .border_sides(
            [0.0, 0.0, 1.0, 0.0],
            if open { t.marker } else { t.outline },
        )
        .hover_fill(t.ink.alpha(0.06))
        .role("button")
        .label(format!("{}: {caption}", slot.label()))
        .focusable(true)
        .child(
            col()
                .w(0.0)
                .grow(1.0)
                .min_w(0.0)
                .child(words(caption, body_style(), t.ink).truncate()),
        )
        .child(chevron(if open { t.ink } else { t.second }));
    let ink = t.second;
    let picker = Combobox::new(slot.key(), state, &options, move |s: &mut App| {
        &mut s.font_picks[at]
    })
    .label(slot.label())
    .search_placeholder("Type a font name")
    .empty_message("No installed font matches")
    .current(Some(picked_font(s, slot).unwrap_or(DEFAULT_FONT)))
    .trigger(trigger)
    .menu_width(400.0)
    .max_height(336.0)
    .option_trailing(move |option, _| {
        // Only the rows on screen are built, so only their fonts load.
        let known = font_options().iter().find(|o| o.name == option.id)?;
        Some(words("Aa Bb 123", font_sample_style(known.name), ink).a11y_hidden())
    })
    .on_choose(move |s: &mut App, id, tx: &mut Tx| {
        s.set_font(slot, (id != DEFAULT_FONT).then(|| id.to_owned()), tx);
    })
    .build(k, layer);
    let mut out = col()
        .w(0.0)
        .grow(1.0)
        .min_w(0.0)
        .gap(space::XS)
        .child(label(slot.label(), t.second))
        .child(picker);
    if let Some(name) = picked_font(s, slot).filter(|name| !font_present(name)) {
        out = out.child(
            words(
                format!(
                    "{name} is not installed on this computer. The default font shows instead."
                ),
                body_small_style(),
                t.danger,
            )
            .key(format!("{}-missing", slot.key()))
            .wrap(),
        );
    }
    out
}

fn font_section(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let mut pickers = row().w_full().gap(space::HUGE).items_start();
    for slot in FontSlot::ALL {
        pickers = pickers.child(font_picker(s, k, slot, layer));
    }
    let sample = col()
        .key("font-sample")
        .w_full()
        .px(space::XL)
        .py(space::LG)
        .gap(space::XS)
        .fill(t.canvas)
        .border(1.0, t.hairline)
        .child(words("Room picker for the new office", item_title_style(), t.ink).wrap())
        .child(
            words(
                "The list shows free rooms first. Pick a room to see its calendar.",
                body_style(),
                t.ink,
            )
            .key("font-sample-text")
            .wrap(),
        )
        .child(
            words(
                "#1042  2026-01-31  0O 1lI  if (a != b) { return x; }",
                data_style(),
                t.second,
            )
            .key("font-sample-data")
            .wrap(),
        );
    section(
        k,
        "settings-font",
        "Font family",
        "All fonts installed on this computer. Restart XTStack to see a font you install now.",
        col().w_full().gap(space::LG).child(pickers).child(sample),
    )
}

fn size_section(s: &App, k: &Kit) -> El {
    let mut sizes = row().w_full().gap(space::LG).items_center();
    for percent in SCALES {
        let on = s.scale() == percent;
        let look = if on { Look::Primary } else { Look::Outline };
        sizes = sizes.child(
            pill(k, &format!("{percent}%"), look)
                .on_press(move |s: &mut App, _: &mut Tx| s.set_scale(percent))
                .build(k)
                .key(format!("scale-{percent}"))
                .a11y_selected(on),
        );
    }
    section(k, "settings-size", "Text size", "", sizes)
}

fn notification_section(s: &App, k: &Kit) -> El {
    let on = s.dash.settings.switches;
    let states = [
        on.comments,
        on.checks,
        on.merged,
        on.review,
        on.answered,
        on.votes,
        on.mentions,
        on.assigned,
        on.items,
    ];
    let mut lines = col().w_full().gap(space::XS);
    let all: Vec<(usize, &str, bool)> = SWITCHES
        .iter()
        .zip(states)
        .enumerate()
        .map(|(i, (name, on))| (i, *name, on))
        .collect();
    for pair in all.chunks(2) {
        let mut line = row().w_full().gap(space::HUGE).items_center();
        for &(i, name, on) in pair {
            line = line.child(
                check_line(k, format!("switch-{i}"), name, on, move |s: &mut App, _| {
                    s.flip_switch(i)
                })
                .w(0.0)
                .grow(1.0)
                .min_w(0.0),
            );
        }
        if pair.len() == 1 {
            line = line.child(row().w(0.0).grow(1.0));
        }
        lines = lines.child(line);
    }
    let t = tone(k.dark);
    let live = s.dash.notifier.is_some();
    lines = lines.child(
        row()
            .w_full()
            .gap(space::MD)
            .items_center()
            .child(
                pill(k, "Send a test banner", Look::Outline)
                    .disabled(!live)
                    .on_press(|s: &mut App, _: &mut Tx| s.test_banner())
                    .build(k)
                    .key("banner-test"),
            )
            .child(
                pill(k, "System settings", Look::Quiet)
                    .help("Open the notification settings of the system")
                    .disabled(!live)
                    .on_press(|s: &mut App, _: &mut Tx| {
                        if let Some(notifier) = &s.dash.notifier {
                            notifier.settings();
                        }
                    })
                    .build(k)
                    .key("banner-settings"),
            ),
    );
    let answer = match s.dash.banners {
        Some(false) => Some("Your system blocks the banners of XTStack."),
        _ if s.dash.tested => Some(
            "Sent. No banner? Look at the system settings, and turn off Focus or Do Not Disturb.",
        ),
        _ => None,
    };
    lines = lines.children(answer.map(|text| {
        words(text.to_owned(), body_small_style(), t.second)
            .key("banner-answer")
            .wrap()
    }));
    section(k, "settings-notifications", "Notifications", "", lines)
}

fn agent_section(s: &App, k: &Kit) -> El {
    let t = tone(k.dark);
    let on = s.dash.settings.agents;
    let hint = if on {
        "On. Agents use the xtstack gui commands. Click to turn it off at once."
    } else {
        "Off. The xtstack gui commands do nothing in this window."
    };
    section(
        k,
        "settings-agents",
        "Agents",
        "Claude Code, Codex and other command line agents.",
        col()
            .w_full()
            .gap(space::XS)
            .child(check_line(
                k,
                "agents-switch".into(),
                "Let agents move this window",
                on,
                |s: &mut App, _| s.flip_agents(),
            ))
            .child(words(hint, body_small_style(), t.second).key("agents-hint").wrap()),
    )
}

/// The warning before agents may move the window.
fn agents_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    if !s.settings.as_ref().is_some_and(|form| form.ask_agents) {
        return;
    }
    let t = tone(k.dark);
    let mut body = col()
        .key("agents-body")
        .w_full()
        .px(space::XXL)
        .pb(space::XXL)
        .gap(space::LG);
    for line in [
        "Every program that runs as you on this computer can then move this window and read the IDs, titles and states that it shows.",
        "A move looks the same as your own click. There is no notice, it can occur while you type, and an item or pull request that an agent opens counts as seen.",
        "Agents cannot send changes to Azure DevOps from this window. Your unsent text is kept.",
    ] {
        body = body.child(words(line, body_style(), t.ink).wrap());
    }
    let foot = row()
        .w_full()
        .gap(space::MD)
        .child(row().grow(1.0))
        .child(
            pill(k, "Keep it off", Look::Quiet)
                .on_press(|s: &mut App, tx: &mut Tx| s.answer_agents(false, tx))
                .build(k)
                .key("agents-cancel")
                .autofocus(),
        )
        .child(never_enter(
            pill(k, "Let agents move it", Look::Danger)
                .on_press(|s: &mut App, tx: &mut Tx| s.answer_agents(true, tx))
                .build(k)
                .key("agents-confirm"),
        ));
    Dialog::new("agents", "LET AGENTS MOVE THIS WINDOW")
        .open(true)
        .width(560.0)
        .fit()
        .body_scrollable(true)
        .child(body)
        .footer(foot)
        .on_close_tx(|s: &mut App, tx: &mut Tx| s.answer_agents(false, tx))
        .build(k, layer);
}

pub fn dialog(s: &App, k: &Kit, window: f32, layer: &mut Vec<El>) {
    if s.settings.is_none() {
        return;
    }
    let width = (window - 2.0 * MARGIN).min(WIDTH);
    let room = width - 2.0 * space::XXL - NAME_W - space::XXXL;
    let mut lists = Vec::new();
    let groups = [
        mode_section(k),
        theme_section(s, k, room),
        font_section(s, k, &mut lists),
        size_section(s, k),
        section(
            k,
            "settings-tables",
            "Tables",
            "Row height and columns.",
            table_section(s, k),
        ),
        notification_section(s, k),
        agent_section(s, k),
        section(k, "settings-updates", "Updates", "", update_block(s, k)),
    ];
    let mut body = col()
        .key("settings-body")
        .w_full()
        .px(space::XXL)
        // The scroll area cuts at its edge; the focus ring reaches 5px above the first row.
        .pt(space::MD)
        .pb(space::XXL)
        .gap(space::XXL);
    for (i, group) in groups.into_iter().enumerate() {
        if i > 0 {
            body = body.child(rule(k));
        }
        body = body.child(group);
    }
    Dialog::new("settings", "SETTINGS")
        .open(true)
        .width(width)
        .fit()
        .body_scrollable(true)
        .child(body)
        .on_close_tx(|s: &mut App, tx: &mut Tx| s.close_settings(tx))
        .build(k, layer);
    layer.append(&mut lists);
    agents_dialog(s, k, layer);
}
