use rune::{El, Tx, row};
use rune_kit::Kit;

use crate::app::App;
use crate::widgets::controls::{Look, pill, words};
use crate::widgets::theme::{corner, space, tone};
use crate::widgets::type_styles::body_medium_style;

/// A secondary text action with no pill padding: sentence case, a cell tint on
/// hover, and a 28px row so the touch target stays comfortable while the ink lines up with the
/// column edge. Decision pills (Resolve, Comment, Submit, Complete) keep their pill outline.
pub(crate) fn quiet(k: &Kit, key: impl Into<String>, name: &str, help: &str, act: impl Fn(&mut App, &mut Tx) + 'static) -> El {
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
pub(crate) fn quiet_if(
    k: &Kit,
    key: impl Into<String>,
    name: &str,
    help: &str,
    enabled: bool,
    act: impl Fn(&mut App, &mut Tx) + 'static,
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
pub(crate) fn primary_or_outline(k: &Kit, name: &str, enabled: bool) -> rune_kit::Button {
    pill(k, name, if enabled { Look::Primary } else { Look::Outline })
}
