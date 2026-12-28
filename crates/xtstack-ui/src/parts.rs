use rune::text::TextCase;
use rune::{Color, El, IntoTextStr, Key, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{Button, ButtonSkin, ButtonVariant, ControlSize, Kit, Menu, MenuItem};

use crate::app::App;
use crate::icons;
use crate::theme::{self, AMBER, AMBER_HI, BUTTON, Hex, LABEL, NAVY_INK, tone};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Primary,
    Outline,
    Danger,
}

pub fn words(content: impl IntoTextStr, font: TextStyle, color: Color) -> El {
    text(content).font(font).color(color)
}

pub fn label(content: impl IntoTextStr, color: Color) -> El {
    words(content, LABEL, color).text_case(TextCase::Uppercase)
}

fn pill_with(k: &Kit, name: &str, look: Look, upper: bool) -> Button {
    let t = tone(k.dark);
    let caption = name.to_owned();
    let (fill, ink, ring) = match look {
        Look::Primary => (t.fill, t.on_fill, None),
        Look::Outline => (Color::TRANSPARENT, t.ink, Some((1.0, t.outline))),
        Look::Danger => (Color::TRANSPARENT, t.danger, Some((1.0, t.danger))),
    };
    let base = if look == Look::Primary { ButtonVariant::Contrast } else { ButtonVariant::Outline };
    let (hover, pressed) = match look {
        Look::Primary => (AMBER.color(), AMBER_HI.color()),
        _ => (t.ink.alpha(0.08), t.ink.alpha(0.12)),
    };
    let skin = ButtonSkin::for_variant(k, base).fill(fill).sheen(None).shadows(Vec::new()).ring(ring).hover(hover).pressed(pressed).ink(ink).disabled_opacity(0.45);
    Button::new(name).variant(base).control_size(ControlSize::Regular).skin(skin).label_with(move |_, color| {
        let word = text(caption.clone()).font(BUTTON).color(color);
        let word = if upper { word.text_case(TextCase::Uppercase) } else { word };
        if look == Look::Primary { word.group_color(NAVY_INK.color()) } else { word }
    })
}

pub fn pill(k: &Kit, name: &str, look: Look) -> Button {
    pill_with(k, name, look, true)
}

/// A button whose caption keeps the original casing of user data and names.
pub fn pill_exact(k: &Kit, name: &str, look: Look) -> Button {
    pill_with(k, name, look, false)
}

pub fn dot(color: Color) -> El {
    el().size(6.0, 6.0).radius(3.0).fill(color)
}

fn mark_color(dark: bool, hue: &str) -> Color {
    let hex = match (dark, hue) {
        (true, "red") => 0xFF8A80,
        (false, "red") => 0xB42318,
        (true, "blue") => 0x79B8FF,
        (false, "blue") => 0x0B5CAD,
        (true, "gold") => 0xE3B341,
        (false, "gold") => 0x7A5A00,
        (true, "purple") => 0xC297FF,
        (false, "purple") => 0x6B3FA0,
        (true, "orange") => 0xFFA657,
        (false, "orange") => 0x9A4A00,
        (true, "green") => 0x56D364,
        (false, "green") => 0x1A7F37,
        (true, "teal") => 0x56D4DD,
        (false, "teal") => 0x0F6664,
        (true, _) => 0xA9B4CC,
        (false, _) => 0x4A5670,
    };
    Hex(hex).color()
}

fn kind_style(name: &str) -> (&'static rune::Icon, &'static str) {
    match name.trim().to_lowercase().as_str() {
        "bug" | "defect" => (&icons::BUG, "red"),
        "user story" | "story" | "product backlog item" => (&icons::STORY, "blue"),
        "task" => (&icons::TASK, "gold"),
        "feature" => (&icons::FEATURE, "purple"),
        "epic" => (&icons::EPIC, "orange"),
        "issue" | "impediment" => (&icons::ISSUE, "teal"),
        "test case" | "test plan" | "test suite" | "shared steps" => (&icons::TEST, "purple"),
        _ => (&icons::TASK, "muted"),
    }
}

fn state_style(name: &str) -> (&'static rune::Icon, &'static str) {
    match name.trim().to_lowercase().as_str() {
        "new" | "proposed" | "to do" | "todo" | "open" | "approved" => (&icons::STATUS_NEW, "blue"),
        "active" | "in progress" | "inprogress" | "doing" | "committed" | "in review" | "testing" => (&icons::STATUS_ACTIVE, "blue"),
        "resolved" | "ready" | "ready for release" => (&icons::STATUS_RESOLVED, "gold"),
        "closed" | "done" | "completed" | "complete" => (&icons::STATUS_CLOSED, "green"),
        "removed" | "cancelled" | "canceled" | "abandoned" => (&icons::STATUS_REMOVED, "red"),
        "blocked" | "failed" => (&icons::STATUS_REMOVED, "red"),
        _ => (&icons::STATUS_NEW, "muted"),
    }
}

pub fn status_mark(k: &Kit, name: &str, size: f32) -> El {
    let (glyph, hue) = state_style(name);
    icon(glyph, size).color(mark_color(k.dark, hue))
}

pub fn kind_chip(k: &Kit, name: impl IntoTextStr) -> El {
    let name = name.into_text_str();
    let (glyph, hue) = kind_style(&name);
    let color = mark_color(k.dark, hue);
    row()
        .h(20.0)
        .px(6.0)
        .gap(4.0)
        .items_center()
        .radius(2.0)
        .border(1.0, color.alpha(0.75))
        .fill(color.alpha(0.12))
        .child(icon(glyph, 12.0).color(color))
        .child(label(name, color))
}

pub fn status(k: &Kit, name: &str) -> El {
    let (glyph, hue) = state_style(name);
    let ink = mark_color(k.dark, hue);
    row().gap(5.0).items_center().child(icon(glyph, 13.0).color(ink)).child(words(name.to_owned(), theme::BODY, ink).truncate())
}

fn initials(name: &str) -> String {
    let base = name.split('@').next().unwrap_or(name);
    let parts: Vec<&str> = base.split(|c: char| c.is_whitespace() || matches!(c, '.' | '_' | '-' | '/' | '\\')).filter(|p| !p.is_empty()).collect();
    let caps = |part: &str| part.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_ascii_uppercase());
    match parts.as_slice() {
        [] => "?".to_owned(),
        [only] => only.chars().filter(|c| c.is_alphanumeric()).take(2).map(|c| c.to_ascii_uppercase()).collect(),
        [first, ..] => [caps(first), caps(parts[parts.len() - 1])].into_iter().flatten().collect(),
    }
}

fn avatar_color(name: &str) -> Color {
    const COLORS: [u32; 8] = [0x1D4ED8, 0x6D28D9, 0x0F766E, 0xB91C1C, 0xB45309, 0x9D174D, 0x115E59, 0x374151];
    let key = name.trim().to_lowercase();
    let mut hash: u32 = 2_166_136_261;
    for byte in key.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(16_777_619);
    }
    Hex(COLORS[(hash as usize) % COLORS.len()]).color()
}

pub fn avatar_at(s: &App, k: &Kit, name: &str, size: f32) -> El {
    let name = name.trim();
    if let Some(image) = s.avatar(name) {
        return el()
            .size(size, size)
            .radius(size * 0.5)
            .clip_rounded(size * 0.5)
            .a11y_hidden()
            .pixels_fit(image.pixels(), rune::SurfaceFit::Fill);
    }
    avatar_fallback(k, name, size)
}

pub fn avatar_fallback(k: &Kit, name: &str, size: f32) -> El {
    let _ = k;
    let letters = initials(name);
    let count = letters.chars().count();
    let px = if count >= 2 { size * 0.34 } else { size * 0.44 };
    let font = TextStyle { size: px.max(7.0), weight: 600.0, line_height: size * 0.9, ..theme::BODY };
    row()
        .size(size, size)
        .center()
        .radius(size * 0.5)
        .fill(avatar_color(name))
        .a11y_hidden()
        .child(words(letters, font, Color::WHITE))
}

pub fn person_avatar(s: &App, k: &Kit, name: &str, font: TextStyle, color: Color, size: f32) -> El {
    let name = name.trim();
    if name.is_empty() || name.eq_ignore_ascii_case("nobody") || name.eq_ignore_ascii_case("unassigned") {
        return words(name.to_owned(), font, color).truncate();
    }
    row().gap(6.0).min_w(0.0).items_center().child(avatar_at(s, k, name, size)).child(words(name.to_owned(), font, color).truncate())
}

/// Avatar and name inside a bounded width: the name truncates instead of overflowing into the next cell.
pub fn person_avatar_fit(s: &App, k: &Kit, name: &str, font: TextStyle, color: Color, size: f32) -> El {
    let name = name.trim();
    if name.is_empty() || name.eq_ignore_ascii_case("nobody") || name.eq_ignore_ascii_case("unassigned") {
        return row().w_full().min_w(0.0).child(words(name.to_owned(), font, color).w(0.0).grow(1.0).min_w(0.0).truncate());
    }
    row()
        .w_full()
        .min_w(0.0)
        .gap(6.0)
        .items_center()
        .child(avatar_at(s, k, name, size))
        .child(words(name.to_owned(), font, color).w(0.0).grow(1.0).min_w(0.0).truncate())
}

pub fn icon_pill(k: &Kit, glyph: &'static rune::Icon, name: impl Into<String>, help: impl Into<String>) -> El {
    let t = tone(k.dark);
    row()
        .h(28.0)
        .w(28.0)
        .center()
        .radius(999.0)
        .border(1.0, t.outline)
        .hover_fill(t.ink.alpha(0.08))
        .role("button")
        .label(name.into())
        .help(help.into())
        .focusable(true)
        .child(icon(glyph, 15.0).color(t.ink))
}

pub fn chip(k: &Kit, name: impl IntoTextStr) -> El {
    let t = tone(k.dark);
    row().h(20.0).px(6.0).items_center().radius(2.0).border(1.0, t.outline).child(label(name, t.ink))
}

pub fn rule(k: &Kit) -> El {
    el().w_full().h(1.0).fill(tone(k.dark).hairline)
}

pub fn field(k: &Kit, focused: bool, input: El) -> El {
    let t = tone(k.dark);
    let (width, color) = if focused { (2.0, t.marker) } else { (1.0, t.outline) };
    col().w_full().border_sides([0.0, 0.0, width, 0.0], color).child(input)
}

pub fn value(content: impl IntoTextStr, font: TextStyle, color: Color) -> El {
    row().w_full().min_w(0.0).px(6.0).child(words(content, font, color).w(0.0).grow(1.0).min_w(0.0).wrap_anywhere())
}

/// Picks the longest hint whose measured text fits inside a single-line field of `width`.
pub fn hint_for(width: f32, options: &[&'static str]) -> &'static str {
    let room = (width - 22.0).max(0.0);
    options
        .iter()
        .copied()
        .find(|text| rune::text::measure(text, &[], theme::BODY, None).0 <= room)
        .or_else(|| options.last().copied())
        .unwrap_or("")
}

pub fn fact(k: &Kit, name: impl IntoTextStr, value: El) -> El {
    row().w_full().min_h(28.0).gap(12.0).items_center().child(col().w(128.0).child(label(name, tone(k.dark).second).wrap())).child(col().w(0.0).grow(1.0).min_w(0.0).child(value))
}

pub fn note(k: &Kit, content: impl IntoTextStr) -> El {
    words(content, theme::BODY, tone(k.dark).second).wrap()
}

pub fn send_key() -> &'static str {
    if cfg!(target_os = "macos") { "\u{2318}\u{23CE}" } else { "Ctrl+Enter" }
}

pub fn copy_key() -> &'static str {
    if cfg!(target_os = "macos") { "\u{21E7}\u{2318}C" } else { "Ctrl+Shift+C" }
}

pub fn combo(key: &str) -> String {
    format!("{}+{key}", if cfg!(target_os = "macos") { "Cmd" } else { "Ctrl" })
}

pub fn machine() -> &'static str {
    if cfg!(target_os = "macos") { "this Mac" } else { "this computer" }
}

pub fn vault() -> &'static str {
    if cfg!(target_os = "macos") {
        "credential file"
    } else if cfg!(windows) {
        "Windows Credential Manager"
    } else {
        "keyring of your desktop"
    }
}

pub fn chevron(color: Color) -> El {
    icon(&rune_kit::glyphs::CHEVRON_DOWN, 12.0).color(color)
}

pub fn picture(image: &rune::Image, width: f32, height: f32, name: &str) -> El {
    let [w, h] = image.size().unwrap_or([1, 1]).map(|v| v as f32);
    let scale = (width / w).min(height / h).min(1.0);
    el().size((w * scale).max(1.0), (h * scale).max(1.0)).pixels(image.pixels()).role("img").label(if name.is_empty() { "Picture".to_owned() } else { name.to_owned() })
}

pub fn never_enter(button: El) -> El {
    button.no_press_on_return().on_key_preview(|_: &mut App, ev, _| ev.key == Key::Enter && !ev.mods.cmd)
}

pub struct Picker {
    pub key: &'static str,
    pub name: &'static str,
    pub caption: String,
    pub options: Vec<(String, bool)>,
    pub choose: fn(&mut App, usize),
}

pub fn picker(s: &App, k: &Kit, picker: Picker, layer: &mut Vec<El>) -> El {
    picker_with_role(s, k, picker, layer, "button")
}

/// A picker exposed as a combobox (used by dialogs that describe their option
/// controls as inputs). The trigger still opens the same menu.
pub fn picker_combobox(s: &App, k: &Kit, picker: Picker, layer: &mut Vec<El>) -> El {
    picker_with_role(s, k, picker, layer, "combobox")
}

fn picker_with_role(s: &App, k: &Kit, picker: Picker, layer: &mut Vec<El>, role: &'static str) -> El {
    let t = tone(k.dark);
    let Picker { key, name, caption, options, choose } = picker;
    let open = s.open_menu == Some(key);
    let trigger = row()
        .key(key)
        .h(28.0)
        .max_w(320.0)
        .px(8.0)
        .gap(6.0)
        .items_center()
        .radius(2.0)
        .border(1.0, t.outline)
        .hover_fill(t.ink.alpha(0.06))
        .role(role)
        .label(format!("{name}: {caption}"))
        .focusable(true)
        .expanded(open)
        .on_press(move |s: &mut App| s.open_menu = if s.open_menu == Some(key) { None } else { Some(key) })
        .child(words(caption, theme::BODY, t.ink).truncate())
        .child(chevron(t.second));
    let mut menu = Menu::new(format!("{key}-menu")).trigger(trigger).open(open).on_close(|s: &mut App| s.open_menu = None);
    if open {
        for (i, (option, checked)) in options.into_iter().enumerate() {
            menu = menu.item(MenuItem::new(option).key(format!("{key}-{i}")).checked(checked).on_select_tx(move |s: &mut App, _: &mut Tx| {
                s.open_menu = None;
                choose(s, i);
            }));
        }
    }
    menu.build(k, layer)
}
