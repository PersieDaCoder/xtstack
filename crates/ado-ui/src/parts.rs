use rune::text::TextCase;
use rune::{Color, El, IntoTextStr, Key, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{Button, ButtonSkin, ButtonVariant, ControlSize, Kit, Menu, MenuItem};

use crate::app::App;
use crate::theme::{self, AMBER, AMBER_HI, BUTTON, LABEL, NAVY_INK, Tone, tone};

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

pub fn pill(k: &Kit, name: &str, look: Look) -> Button {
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
        let word = text(caption.clone()).font(BUTTON).color(color).text_case(TextCase::Uppercase);
        if look == Look::Primary { word.group_color(NAVY_INK.color()) } else { word }
    })
}

pub fn dot(color: Color) -> El {
    el().size(6.0, 6.0).radius(3.0).fill(color)
}

pub fn state_color(t: &Tone, state: &str) -> (Color, Color) {
    match state {
        "Active" | "Committed" | "In Progress" | "Doing" => (t.active_dot, t.active),
        "Closed" | "Done" | "Resolved" => (t.ink, t.ink),
        "Removed" => (t.third, t.second),
        _ => (t.second, t.second),
    }
}

pub fn status(k: &Kit, name: &str) -> El {
    let (mark, ink) = state_color(&tone(k.dark), name);
    row().gap(6.0).items_center().child(dot(mark)).child(words(name.to_owned(), theme::BODY, ink).truncate())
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
    row().w_full().px(6.0).child(words(content, font, color).wrap())
}

pub fn fact(k: &Kit, name: impl IntoTextStr, value: El) -> El {
    row().w_full().min_h(28.0).gap(12.0).items_center().child(col().w(96.0).child(label(name, tone(k.dark).second).wrap())).child(col().w(0.0).grow(1.0).min_w(0.0).child(value))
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
        "macOS Keychain"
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
    button.on_key_preview(|_: &mut App, ev, _| ev.key == Key::Enter && !ev.mods.cmd)
}

pub struct Picker {
    pub key: &'static str,
    pub name: &'static str,
    pub caption: String,
    pub options: Vec<(String, bool)>,
    pub choose: fn(&mut App, usize),
}

pub fn picker(s: &App, k: &Kit, picker: Picker, layer: &mut Vec<El>) -> El {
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
        .role("button")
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
