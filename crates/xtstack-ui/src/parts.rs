use rune::text::TextCase;
use rune::{Color, El, IntoTextStr, Key, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{Button, ButtonSkin, ButtonVariant, ControlSize, Kit, Menu, MenuItem};
use xtstack_core::model::PrStatus;

use crate::app::App;
use crate::icons;
use crate::theme::{self, BUTTON, DATA, LABEL, NAVY_INK, tone};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Primary,
    Outline,
    Danger,
    /// A secondary text action: Host Grotesk sentence case, no outline, a cell tint on hover.
    /// Used for Edit / Open / Unlink / Remove / Status / Reply in the review screen so they do
    /// not compete with the pills that carry a decision.
    Quiet,
}

pub fn words(content: impl IntoTextStr, font: TextStyle, color: Color) -> El {
    text(content).font(font).color(color)
}

pub fn label(content: impl IntoTextStr, color: Color) -> El {
    words(content, LABEL, color).text_case(TextCase::Uppercase)
}

/// Section heads in the review screen take Saira's 125% uppercase voice.
pub fn section_title(content: impl IntoTextStr, color: Color) -> El {
    words(content, theme::SECTION_TITLE, color).text_case(TextCase::Uppercase)
}

/// The screen's own title: Saira 125%, mixed case, one line.
pub fn screen_title(content: impl IntoTextStr, color: Color) -> El {
    words(content, theme::SCREEN_TITLE, color)
}

/// A page-level underline tab. The caller wraps tabs in a `tablist` row and adds `on_press`.
/// Active ink is a 2px marker rule (amber on night, Brand Navy on daylight), flush with the
/// header hairline; counts are machine data and never take the marker colour.
pub fn page_tab(k: &Kit, key: &'static str, name: impl Into<String>, count: Option<usize>, on: bool) -> El {
    let t = tone(k.dark);
    let name = name.into();
    let ink = if on { t.ink } else { t.second };
    let full = count.map_or_else(|| name.clone(), |n| format!("{name} {n}"));
    let mut tab = row()
        .key(key)
        .h(30.0)
        .gap(5.0)
        .items_center()
        .hover_fill(t.ink.alpha(0.04))
        .role("tab")
        .label(full)
        .a11y_selected(on)
        .focusable(true)
        .child(label(name, ink));
    if let Some(n) = count {
        tab = tab.child(words(n.to_string(), DATA, t.second));
    }
    if on {
        tab = tab.border_sides([0.0, 0.0, 2.0, 0.0], t.marker);
    }
    tab
}

fn pill_with(k: &Kit, name: &str, look: Look, upper: bool) -> Button {
    let t = tone(k.dark);
    let caption = name.to_owned();
    let (fill, ink, ring) = match look {
        Look::Primary => (t.fill, t.on_fill, None),
        Look::Outline => (Color::TRANSPARENT, t.ink, Some((1.0, t.outline))),
        Look::Danger => (Color::TRANSPARENT, t.danger, Some((1.0, t.danger))),
        Look::Quiet => (Color::TRANSPARENT, t.second, None),
    };
    let base = if look == Look::Primary { ButtonVariant::Contrast } else { ButtonVariant::Outline };
    let (hover, pressed) = match look {
        // Hover feedback is neutral (never amber): the Snow primary shifts to Limb Pale and
        // Mist on night; daylight keeps Brand Navy and deepens to Navy Ink while pressed.
        Look::Primary if k.dark => (theme::LIMB_PALE.color(), theme::MIST.color()),
        Look::Primary => (t.fill, NAVY_INK.color()),
        Look::Quiet => (t.ink.alpha(0.06), t.ink.alpha(0.10)),
        _ => (t.ink.alpha(0.08), t.ink.alpha(0.12)),
    };
    let skin = ButtonSkin::for_variant(k, base).fill(fill).sheen(None).shadows(Vec::new()).ring(ring).hover(hover).pressed(pressed).ink(ink).disabled_opacity(0.45);
    Button::new(name).variant(base).control_size(ControlSize::Regular).skin(skin).label_with(move |_, color| {
        let quiet = look == Look::Quiet;
        let font = if quiet { TextStyle { weight: 500.0, ..theme::BODY } } else { BUTTON };
        let word = text(caption.clone()).font(font).color(color);
        let word = if upper && !quiet { word.text_case(TextCase::Uppercase) } else { word };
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
    let t = tone(dark);
    match hue {
        "red" => t.danger,
        "blue" => t.active,
        _ => t.second,
    }
}

fn kind_style(name: &str) -> (&'static rune::Icon, &'static str) {
    match name.trim().to_lowercase().as_str() {
        "bug" | "defect" => (&icons::BUG, "red"),
        "user story" | "story" | "product backlog item" => (&icons::STORY, "blue"),
        "task" => (&icons::TASK, "muted"),
        "feature" => (&icons::FEATURE, "muted"),
        "epic" => (&icons::EPIC, "muted"),
        "issue" | "impediment" => (&icons::ISSUE, "red"),
        "test case" | "test plan" | "test suite" | "shared steps" => (&icons::TEST, "muted"),
        _ => (&icons::TASK, "muted"),
    }
}

fn state_style(name: &str) -> (&'static rune::Icon, &'static str) {
    match name.trim().to_lowercase().as_str() {
        "new" | "proposed" | "to do" | "todo" | "open" | "approved" => (&icons::STATUS_NEW, "blue"),
        "active" | "in progress" | "inprogress" | "doing" | "committed" | "in review" | "testing" => (&icons::STATUS_ACTIVE, "blue"),
        "resolved" | "ready" | "ready for release" => (&icons::STATUS_RESOLVED, "muted"),
        "closed" | "done" | "completed" | "complete" => (&icons::STATUS_CLOSED, "muted"),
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
    let t = tone(k.dark);
    let (glyph, hue) = kind_style(&name);
    let color = mark_color(k.dark, hue);
    row()
        .h(20.0)
        .px(6.0)
        .gap(4.0)
        .items_center()
        .radius(2.0)
        .border(1.0, t.outline)
        .child(icon(glyph, 12.0).color(color))
        .child(label(name, t.second))
}

pub fn status(k: &Kit, name: &str) -> El {
    let t = tone(k.dark);
    let (glyph, hue) = state_style(name);
    let ink = if hue == "red" { t.danger } else { t.ink };
    let mark = mark_color(k.dark, hue);
    row().gap(5.0).items_center().child(icon(glyph, 13.0).color(mark)).child(words(name.to_owned(), theme::BODY, ink).truncate())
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

pub fn avatar_at(s: &App, k: &Kit, name: &str, size: f32) -> El {
    let name = name.trim();
    if let Some(image) = s.avatar(name) {
        return el()
            .size(size, size)
            .radius(0.0)
            .clip_rounded(0.0)
            .a11y_hidden()
            .pixels_fit(image.pixels(), rune::SurfaceFit::Fill);
    }
    avatar_fallback(k, name, size)
}

pub fn avatar_fallback(k: &Kit, name: &str, size: f32) -> El {
    let letters = initials(name);
    let count = letters.chars().count();
    let px = if count >= 2 { size * 0.37 } else { size * 0.46 };
    let font = theme::avatar_text(px.max(8.0));
    row()
        .size(size, size)
        .center()
        .radius(0.0)
        .fill(theme::BRAND_NAVY.color())
        .border(1.0, if k.dark { theme::SNOW.alpha(0.10) } else { theme::NAVY_INK.alpha(0.08) })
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
        .hover_fill(t.ink.alpha(0.08))
        .role("button")
        .label(name.into())
        .help(help.into())
        .focusable(true)
        .child(icon(glyph, 15.0).color(t.second))
}

pub fn chip(k: &Kit, name: impl IntoTextStr) -> El {
    let t = tone(k.dark);
    row().h(20.0).px(6.0).items_center().radius(2.0).border(1.0, t.outline).child(label(name, t.ink))
}

/// The lifecycle a pull request is in, from the user's point of view. Draft and Auto-complete
/// are refinements of Active; Completed and Abandoned are closed. This is the single mapping the
/// Inbox rows and the review header share, so a PR never says "Active" in one place and
/// "Auto-complete" in another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrPhase {
    Active,
    Draft,
    AutoComplete,
    Completed,
    Abandoned,
}

impl PrPhase {
    pub fn of(status: PrStatus, draft: bool, auto_complete: bool) -> Self {
        match status {
            PrStatus::Completed => Self::Completed,
            PrStatus::Abandoned => Self::Abandoned,
            PrStatus::Active if draft => Self::Draft,
            PrStatus::Active if auto_complete => Self::AutoComplete,
            PrStatus::Active => Self::Active,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Active => "Active",
            Self::Draft => "Draft",
            Self::AutoComplete => "Auto-complete",
            Self::Completed => "Completed",
            Self::Abandoned => "Abandoned",
        }
    }
}

/// A visible pull-request status pill, the way Azure DevOps shows it: semantic icon, mono label
/// and a quiet tinted outline. The status is the thing itself here (not decoration), so it wears
/// the lifecycle hue — blue for Active/Auto-complete, muted for Completed, Error for Abandoned.
/// Text stays in ink except Abandoned, so it keeps AA contrast on both themes; amber is never
/// used, because status is not *you/now*.
pub fn pr_badge(k: &Kit, phase: PrPhase) -> El {
    let t = tone(k.dark);
    let (glyph, tint) = match phase {
        PrPhase::Active => (&icons::STATUS_ACTIVE, t.active),
        PrPhase::Draft => (&icons::DRAFT, t.ink),
        PrPhase::AutoComplete => (&icons::AUTO, t.active),
        PrPhase::Completed => (&icons::STATUS_CLOSED, t.second),
        PrPhase::Abandoned => (&icons::STATUS_REMOVED, t.danger),
    };
    let mark = if phase == PrPhase::Draft { t.second } else { tint };
    let ink = if phase == PrPhase::Abandoned { t.danger } else { t.ink };
    row()
        .h(20.0)
        .px(7.0)
        .gap(4.0)
        .items_center()
        .radius(2.0)
        .fill(tint.alpha(if k.dark { 0.12 } else { 0.09 }))
        .border(1.0, tint.alpha(if k.dark { 0.42 } else { 0.34 }))
        .help(format!("Pull request status: {}", phase.label()))
        .child(icon(glyph, 12.0).color(mark))
        .child(label(phase.label(), ink))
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
    row().w_full().min_h(34.0).gap(14.0).items_center().child(col().w(128.0).child(label(name, tone(k.dark).second).wrap())).child(col().w(0.0).grow(1.0).min_w(0.0).child(value))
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
        .h(30.0)
        .max_w(320.0)
        .px(4.0)
        .gap(6.0)
        .items_center()
        .radius(0.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], if open { t.marker } else { t.outline })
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
