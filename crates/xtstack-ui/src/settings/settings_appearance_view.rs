use rune::{El, Tx, col, row};
use xtstack_core::storage::saved_settings::{FontPrefs, ThemeChoice};
use xtstack_kit::base::{Combobox, ComboboxOption, Kit};
use xtstack_kit::form_controls::menu_trigger;

use crate::app::App;
use crate::settings::settings_state::{FontSlot, SCALES};
use xtstack_kit::controls::{Look, chevron, label, pill, words};
use xtstack_kit::surfaces::settings_section;
use xtstack_kit::theme::{corner, space, tone};
use xtstack_kit::theme_cards::theme_card;
use xtstack_kit::theme_fonts::{font_options, font_present};
use xtstack_kit::type_styles::{body_small_style, body_style, data_style, font_sample_style, item_title_style};

/// Four theme cards share one row from this width of the control column.
const FOUR_CARDS_W: f32 = 760.0;

pub(crate) fn mode_section(k: &Kit) -> El {
    let mut modes = row().w_full().gap(space::LG).items_center();
    for (dark, name, key) in [(true, "Dark", "theme-dark"), (false, "Light", "theme-light")] {
        let on = k.dark == dark;
        let look = if on { Look::Primary } else { Look::Outline };
        modes = modes
            .child(pill(k, name, look).on_press(move |s: &mut App, tx: &mut Tx| s.set_theme(dark, tx)).build(k).key(key).a11y_selected(on));
    }
    settings_section(k, "settings-mode", "Mode", "Follows the system by default.", modes)
}

pub(crate) fn theme_section(s: &App, k: &Kit, room: f32) -> El {
    let per_row = if room >= FOUR_CARDS_W { 4 } else { 2 };
    let mut cards = col().key("theme-cards").w_full().gap(space::XL);
    for some in ThemeChoice::ALL.chunks(per_row) {
        let mut line = row().w_full().gap(space::XL).items_start();
        for &choice in some {
            line = line.child(theme_card(k, choice, s.dash.settings.theme == choice, move |s: &mut App, _| s.set_palette(choice)));
        }
        cards = cards.child(line);
    }
    settings_section(k, "settings-theme", "Theme", "Each picture shows the theme in the current mode.", cards)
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
        FontSlot::Text => "XTStack default (system font)",
        FontSlot::Data => "XTStack default (JetBrains Mono)",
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
    let mut out = vec![ComboboxOption::new(DEFAULT_FONT, default_font(slot)), ComboboxOption::new(system, system_name)];
    let option = |o: &xtstack_kit::theme_fonts::FontOption| {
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
    let trigger = menu_trigger(k, slot.key(), format!("{}: {caption}", slot.label()), open)
        .w_full()
        .child(col().w(0.0).grow(1.0).min_w(0.0).child(words(caption, body_style(), t.ink).truncate()))
        .child(chevron(if open { t.ink } else { t.second }));
    let ink = t.second;
    let picker = Combobox::new(slot.key(), state, &options, move |s: &mut App| &mut s.font_picks[at])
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
    let mut out = col().w(0.0).grow(1.0).min_w(0.0).gap(space::XS).child(label(slot.label(), t.second)).child(picker);
    if let Some(name) = picked_font(s, slot).filter(|name| !font_present(name)) {
        out = out.child(
            words(format!("{name} is not installed on this computer. The default font shows instead."), body_small_style(), t.danger)
                .key(format!("{}-missing", slot.key()))
                .wrap(),
        );
    }
    out
}

pub(crate) fn font_section(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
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
        .radius(corner::ROW)
        .child(words("Room picker for the new office", item_title_style(), t.ink).wrap())
        .child(
            words("The list shows free rooms first. Pick a room to see its calendar.", body_style(), t.ink).key("font-sample-text").wrap(),
        )
        .child(words("#1042  2026-01-31  0O 1lI  if (a != b) { return x; }", data_style(), t.second).key("font-sample-data").wrap());
    settings_section(
        k,
        "settings-font",
        "Font family",
        "All fonts installed on this computer. Restart XTStack to see a font you install now.",
        col().w_full().gap(space::LG).child(pickers).child(sample),
    )
}

pub(crate) fn size_section(s: &App, k: &Kit) -> El {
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
    settings_section(k, "settings-size", "Text size", "", sizes)
}
