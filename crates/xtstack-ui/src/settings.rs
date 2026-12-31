use xtstack_core::store::{FontChoice, TableDensity, ThemeChoice};

use rune::{El, Tx, col, el, icon, row};
use rune_kit::{Dialog, Kit, glyphs};

use crate::app::{App, InstallState, SCALES, TableTab, UpdateState};
use crate::grid;
use crate::parts::{Look, label, pill, rule, section_title, words};
use crate::theme::{body_small_style, body_style, data_style, space, tone};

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
    let mut densities = row().w_full().gap(space::MD).items_center();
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
                    "{} rows: {row_h} px high with a {header_h} px header, for Work, Sprint backlog and Query results",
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
    let mut tabs = row().w_full().gap(space::MD).items_center();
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
        let mut line = row().w_full().gap(space::SM).items_center();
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
                    .w(270.0)
                    .h(30.0)
                    .gap(space::XXS)
                    .items_center()
                    .child(toggle.grow(1.0).min_w(0.0))
                    .child(up)
                    .child(down),
            );
        }
        if pair.len() == 1 {
            line = line.child(row().w(270.0));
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
        .key("settings-tables")
        .w_full()
        .gap(space::MD)
        .child(section_title("Tables", t.ink))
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
    let mut block = col()
        .key("settings-updates")
        .w_full()
        .gap(space::MD)
        .child(section_title("Updates", t.ink))
        .child(head)
        .child(status);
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

pub fn dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    if s.settings.is_none() {
        return;
    }
    let t = tone(k.dark);
    let mut sizes = row().w_full().gap(space::MD);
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
    let size = col()
        .w_full()
        .gap(space::MD)
        .child(section_title("Text size", t.ink))
        .child(sizes);
    let current_theme = s.dash.settings.theme;
    let current_font = s.dash.settings.font;
    let mut palettes = row()
        .key("theme-palettes")
        .w_full()
        .gap(space::MD)
        .flex_wrap()
        .items_center();
    for choice in ThemeChoice::ALL {
        let on = current_theme == choice;
        let look = if on { Look::Primary } else { Look::Outline };
        palettes = palettes.child(
            pill(k, choice.label(), look)
                .help(format!("{} colours", choice.label()))
                .on_press(move |s: &mut App, _: &mut Tx| s.set_palette(choice))
                .build(k)
                .key(format!("palette-{}", choice.key()))
                .a11y_selected(on),
        );
    }
    let mut themes = row().w_full().gap(space::MD).items_center();
    for dark in [true, false] {
        let on = k.dark == dark;
        let look = if on { Look::Primary } else { Look::Outline };
        let name = current_theme.mode_label(dark);
        let mode = format!(
            "{} {} · {} mode",
            current_theme.label(),
            name,
            if dark { "dark" } else { "light" }
        );
        themes = themes.child(
            pill(k, name, look)
                .help(mode)
                .on_press(move |s: &mut App, tx: &mut Tx| s.set_theme(dark, tx))
                .build(k)
                .key(if dark { "theme-dark" } else { "theme-light" })
                .a11y_selected(on),
        );
    }
    let mut swatches = row()
        .key("theme-preview")
        .gap(space::XS)
        .items_center()
        .role("group")
        .label(format!(
            "{} {} preview: canvas, panel, text and marker colours",
            current_theme.label(),
            current_theme.mode_label(k.dark)
        ));
    for color in [t.canvas, t.panel, t.ink, t.marker] {
        swatches = swatches.child(
            el().size(14.0, 14.0)
                .radius(2.0)
                .fill(color)
                .border(1.0, t.outline.alpha(0.55))
                .a11y_hidden(),
        );
    }
    themes = themes.child(row().grow(1.0)).child(swatches);
    let theme = col()
        .w_full()
        .gap(space::MD)
        .child(section_title("Theme", t.ink))
        .child(palettes)
        .child(themes);

    let mut fonts = row()
        .key("font-family")
        .w_full()
        .gap(space::MD)
        .flex_wrap()
        .items_center();
    for choice in FontChoice::ALL {
        let on = current_font == choice;
        let look = if on { Look::Primary } else { Look::Outline };
        fonts = fonts.child(
            pill(k, choice.label(), look)
                .help(choice.detail())
                .on_press(move |s: &mut App, tx: &mut Tx| s.set_font_family(choice, tx))
                .build(k)
                .key(format!("font-{}", choice.key()))
                .a11y_selected(on),
        );
    }
    let font = col()
        .key("settings-font")
        .w_full()
        .gap(space::MD)
        .child(section_title("Font family", t.ink))
        .child(fonts)
        .child(
            words(
                current_font.detail().to_owned(),
                body_small_style(),
                t.second,
            )
            .key("font-detail")
            .wrap(),
        );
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
    let mut tell = col()
        .w_full()
        .gap(space::MD)
        .child(section_title("Notifications", t.ink));
    for (i, (name, on)) in SWITCHES.iter().zip(states).enumerate() {
        tell = tell.child(check_line(
            k,
            format!("switch-{i}"),
            name,
            on,
            move |s: &mut App, _: &mut Tx| s.flip_switch(i),
        ));
    }
    let live = s.dash.notifier.is_some();
    tell = tell.child(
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
        _ if s.dash.tested => Some("Sent. No banner? Look at the system settings, and turn off Focus or Do Not Disturb."),
        _ => None,
    };
    tell = tell.children(answer.map(|text| words(text.to_owned(), body_small_style(), t.second).key("banner-answer").wrap()));
    let body = col()
        .key("settings-body")
        .w_full()
        .px(space::XXL)
        .pb(space::XXL)
        .gap(space::XL)
        .child(theme)
        .child(font)
        .child(size)
        .child(table_section(s, k))
        .child(tell)
        .child(rule(k))
        .child(update_block(s, k));
    Dialog::new("settings", "SETTINGS")
        .open(true)
        .width(600.0)
        .fit()
        .body_scrollable(true)
        .child(body)
        .on_close_tx(|s: &mut App, tx: &mut Tx| s.close_settings(tx))
        .build(k, layer);
}
