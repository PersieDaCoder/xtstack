//! Checkbox rows, text fields and the trigger that every menu and picker shares.

use rune::{El, TextEdit, Tx, row};
use rune_kit::{Kit, TextArea, TextInput};

use crate::controls::{boxed, check_box, words};
use crate::theme::{corner, space, tone};
use crate::type_styles::body_style;

/// A checkbox with its name.
pub fn check_line<S: 'static>(k: &Kit, key: impl Into<String>, name: &str, on: bool, act: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    check_control(k, key, name, on, "", true, act)
}

/// A checkbox with its name that can be off limits, with a hint that says why.
pub fn check_control<S: 'static>(
    k: &Kit,
    key: impl Into<String>,
    name: &str,
    on: bool,
    help: &str,
    enabled: bool,
    act: impl Fn(&mut S, &mut Tx) + 'static,
) -> El {
    let t = tone(k.dark);
    let ink = if enabled { t.ink } else { t.second };
    let mut line = row()
        .key(key.into())
        .min_h(28.0)
        .gap(space::MD)
        .items_center()
        .radius(corner::ROW)
        .hover_fill(t.ink.alpha(0.04))
        .role("checkbox")
        .label(name.to_owned())
        .checked(on)
        .focusable(enabled)
        .aria_disabled(!enabled)
        .disabled(!enabled)
        .on_press(move |s: &mut S, tx: &mut Tx| {
            if enabled {
                act(s, tx);
            }
        })
        .child(check_box(k, on, enabled))
        .child(words(name.to_owned(), body_style(), ink));
    if !help.is_empty() {
        line = line.help(help.to_owned());
    }
    line
}

/// A one-line text field without its box. Put it in `controls::field` and add the edit handler.
pub fn text_input(edit: &TextEdit, name: impl Into<String>, hint: impl Into<String>) -> TextInput {
    TextInput::new(edit).plain().width(None).label(name).placeholder(hint)
}

/// A text field that grows from `rows.0` to `rows.1` lines, without its box.
pub fn text_area(edit: &TextEdit, name: impl Into<String>, hint: impl Into<String>, rows: (usize, usize)) -> TextArea {
    TextArea::new(edit).plain().width(None).auto_grow(rows.0, rows.1).label(name).placeholder(hint)
}

/// The closed face of a menu or a picker: a box with a stronger border while the menu is open. Add
/// the caption and a chevron.
pub fn menu_trigger(k: &Kit, key: impl Into<String>, spoken: impl Into<String>, open: bool) -> El {
    boxed(k, open, row())
        .key(key.into())
        .h(30.0)
        .px(space::MD)
        .gap(space::SM)
        .items_center()
        .hover_fill(tone(k.dark).ink.alpha(0.06))
        .role("button")
        .label(spoken.into())
        .focusable(true)
        .expanded(open)
}
