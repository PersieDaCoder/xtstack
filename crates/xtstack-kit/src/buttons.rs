use rune::{El, Icon, Tx, icon, row};
use rune_kit::Kit;

use crate::controls::{Look, pill, words};
use crate::rows::NAV_ROW_H;
use crate::theme::{corner, space, tone};
use crate::type_styles::{body_long_style, body_medium_style, body_semibold_style};

/// A secondary text action with no pill padding: sentence case, a cell tint on
/// hover, and a 28px row so the touch target stays comfortable while the ink lines up with the
/// column edge. Decision pills (Resolve, Comment, Submit, Complete) keep their pill outline.
pub fn quiet<S: 'static>(k: &Kit, key: impl Into<String>, name: &str, help: &str, act: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    let t = tone(k.dark);
    let action = row()
        .key(key.into())
        .min_w(28.0)
        .h(28.0)
        .px(space::XS)
        .items_center()
        .radius(corner::ROW)
        .hover_fill(t.ink.alpha(if t.dark { 0.06 } else { 0.05 }))
        .role("button")
        .label(name.to_owned())
        .focusable(true)
        .on_press(act)
        .child(words(name.to_owned(), body_medium_style(), t.second));
    if help.is_empty() { action } else { action.help(help) }
}

/// A quiet action that may be unavailable; an unavailable action takes no focus and no press.
pub fn quiet_if<S: 'static>(
    k: &Kit,
    key: impl Into<String>,
    name: &str,
    help: &str,
    enabled: bool,
    act: impl Fn(&mut S, &mut Tx) + 'static,
) -> El {
    if enabled {
        quiet(k, key, name, help, act)
    } else {
        let t = tone(k.dark);
        let action = row()
            .key(key.into())
            .min_w(28.0)
            .h(28.0)
            .px(space::XS)
            .items_center()
            .radius(corner::ROW)
            .role("button")
            .label(name.to_owned())
            .disabled(true)
            .child(words(name.to_owned(), body_medium_style(), t.second));
        if help.is_empty() { action } else { action.help(help) }
    }
}

/// A filled Primary pill while it can act; when unavailable it becomes an outline pill with
/// readable Dim ink instead of a 45%-opacity wash, so a disabled action never looks like a
/// smudged button. Keys, labels and press behaviour stay the same.
pub fn primary_or_outline(k: &Kit, name: &str, enabled: bool) -> rune_kit::Button {
    pill(k, name, if enabled { Look::Primary } else { Look::Outline })
}

/// A quiet text action in a row: sentence case, a soft tint on hover.
pub fn small_action<S: 'static>(k: &Kit, name: &str, key: String, spoken: String, act: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    let t = tone(k.dark);
    row()
        .key(key)
        .h(24.0)
        .px(space::SM)
        .items_center()
        .radius(corner::CHIP)
        .hover_fill(t.ink.alpha(0.06))
        .role("button")
        .label(spoken)
        .focusable(true)
        .on_press(act)
        .child(words(name.to_owned(), body_medium_style(), t.second))
}

/// A compact quiet text action for tight rows (the preview head and the sync strip). Host
/// Grotesk sentence case, no outline, a soft cell tint on hover: the quiet look without the
/// pill's wide side padding.
pub fn quiet_action(k: &Kit, name: impl Into<String>) -> El {
    let t = tone(k.dark);
    let name = name.into();
    let spoken = name.clone();
    row()
        .h(24.0)
        .px(space::SM)
        .gap(space::XS)
        .items_center()
        .radius(corner::PILL)
        .hover_fill(t.ink.alpha(0.06))
        .role("button")
        .label(spoken)
        .focusable(true)
        .child(words(name, body_medium_style(), t.second))
}

/// A quiet destructive action: sentence case, danger ink, no ring, with a soft danger tint on
/// hover. Abandon stays a secondary action but is visibly different from neutral chrome.
pub fn quiet_danger<S: 'static>(
    k: &Kit,
    key: &'static str,
    name: &'static str,
    help: &'static str,
    act: impl Fn(&mut S, &mut Tx) + 'static,
) -> El {
    let t = tone(k.dark);
    let action = row()
        .key(key)
        .min_w(28.0)
        .h(28.0)
        .px(space::XS)
        .items_center()
        .radius(corner::CHIP)
        .hover_fill(t.danger.alpha(if k.dark { 0.08 } else { 0.06 }))
        .role("button")
        .label(name.to_owned())
        .focusable(true)
        .on_press(act)
        .child(words(name.to_owned(), body_medium_style(), t.danger));
    if help.is_empty() { action } else { action.help(help) }
}

/// A formatting control in the composer toolbar: a quiet text action on the canvas. The mark it
/// turns on takes a grey fill. No outline, no pill.
pub fn format_tool<S: 'static>(
    k: &Kit,
    key: String,
    face: &'static str,
    name: &'static str,
    on: bool,
    act: impl Fn(&mut S, &mut Tx) + 'static,
) -> El {
    let t = tone(k.dark);
    let mark = words(face, if on { body_semibold_style() } else { body_medium_style() }, if on { t.ink } else { t.second });
    let mut cell = row()
        .key(key)
        .h(24.0)
        .min_w(24.0)
        .px(space::SM)
        .items_center()
        .justify_center()
        .radius(corner::CHIP)
        .hover_fill(t.ink.alpha(0.06))
        .role("button")
        .label(name)
        .help(name)
        .focusable(true)
        .on_press(act)
        .child(mark);
    if on {
        cell = cell.fill(t.chosen);
    }
    cell
}

/// An icon button of the sidebar.
pub fn nav_tool<S: 'static>(
    k: &Kit,
    key: &'static str,
    glyph: &'static Icon,
    name: &'static str,
    act: impl Fn(&mut S, &mut Tx) + 'static,
) -> El {
    let t = tone(k.dark);
    row()
        .key(key)
        .size(36.0, NAV_ROW_H)
        .center()
        .radius(corner::ROW)
        .hover_fill(t.ink.alpha(0.06))
        .role("button")
        .label(name)
        .help(name)
        .focusable(true)
        .focus_ring(2.0, -2.0, t.marker)
        .on_press(move |s: &mut S, tx: &mut Tx| act(s, tx))
        .child(icon(glyph, 18.0).color(t.second))
}

/// The cross that closes a message.
pub fn close_button<S: 'static>(k: &Kit, key: impl Into<String>, name: &'static str, act: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    let t = tone(k.dark);
    row()
        .key(key.into())
        .size(24.0, 24.0)
        .items_center()
        .justify_center()
        .radius(corner::ROW)
        .hover_fill(t.ink.alpha(0.08))
        .role("button")
        .label(name)
        .focusable(true)
        .on_press(act)
        .child(words("\u{00D7}", body_long_style(), t.second))
}
