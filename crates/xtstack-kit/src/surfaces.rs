//! Cards, panels, dialogs and messages: what holds the other components.

use rune::{Color, El, IntoTextStr, Shape, Tx, col, el, row};
use rune_kit::{Dialog, Kit};

use crate::buttons::close_button;
use crate::controls::{Look, card, note, pill, rule, section_title, words};
use crate::design_tokens::{DOT_PITCH, DOT_SIZE, dot_ink};
use crate::theme::{corner, space, tone};
use crate::type_styles::{body_small_style, body_style, data_style, item_title_style};

/// The width of the name column of a settings group.
const NAME_W: f32 = 200.0;

/// An open dialog that takes the height of its content and scrolls when it is too long. Add the
/// body, the foot and `on_close`.
pub fn dialog(key: impl Into<String>, title: impl Into<String>, width: f32) -> Dialog {
    Dialog::new(key, title).open(true).width(width).fit().body_scrollable(true)
}

/// The padded column inside a dialog.
pub fn dialog_body(key: &'static str) -> El {
    col().key(key).w_full().px(space::XXL).pb(space::XXL).gap(space::LG)
}

/// The buttons of a dialog, at its right edge.
pub fn dialog_foot() -> El {
    row().w_full().gap(space::MD).child(row().grow(1.0))
}

/// What a screen or a list shows when it has nothing.
pub fn empty(k: &Kit, title: impl IntoTextStr, hint: impl IntoTextStr) -> El {
    let t = tone(k.dark);
    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .items_center()
        .justify_center()
        .gap(space::MD)
        .child(words(title, item_title_style(), t.ink))
        .child(note(k, hint))
}

/// A short message about what the app did. `act` is one more button, such as Undo.
pub fn toast<S: 'static>(
    k: &Kit,
    key: &'static str,
    text: impl IntoTextStr,
    act: Option<El>,
    close: impl Fn(&mut S, &mut Tx) + 'static,
) -> El {
    let t = tone(k.dark);
    row()
        .key(key)
        .max_w(560.0)
        .min_h(36.0)
        .pl(space::XL)
        .pr(space::SM)
        .py(space::SM)
        .gap(space::LG)
        .items_center()
        .radius(corner::CARD)
        .fill(t.panel)
        .border(1.0, t.hairline)
        .role("status")
        .child(col().min_w(0.0).shrink().child(words(text, body_style(), t.ink).wrap()))
        .children(act)
        .child(close_button(k, format!("{key}-close"), "Close the message", close))
}

/// The bar below a list with checked rows. Add the actions after it.
pub fn selection_bar<S: 'static>(k: &Kit, key: &'static str, count: usize, hint: &'static str, clear: fn(&mut S)) -> El {
    let t = tone(k.dark);
    row()
        .key(key)
        .w_full()
        .h(44.0)
        .px(space::XL)
        .gap(space::MD)
        .items_center()
        .fill(t.panel)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.outline)
        .child(words(format!("{count} selected"), body_style(), t.ink))
        .child(words(hint, body_style(), t.second).w(0.0).grow(1.0).min_w(0.0).truncate())
        .child(pill(k, "Clear", Look::Quiet).on_press(clear).build(k).key(format!("{key}-clear")))
}

/// A card for one part of the overview, like Reviewers: a head with the title, an optional count
/// and quiet tools, then the body under a hairline. The card clips its body to its corners.
pub fn section_card(k: &Kit, title: &str, count: Option<usize>, key: &'static str, tools: Vec<El>, body: El) -> El {
    let t = tone(k.dark);
    let mut head = row()
        .w_full()
        .min_h(44.0)
        .px(space::LG)
        .py(space::SM)
        .gap(space::SM)
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
        .child(section_title(title.to_owned(), t.ink));
    if let Some(n) = count {
        head = head.child(words(n.to_string(), data_style(), t.second));
    }
    head = head.child(row().grow(1.0)).children(tools);
    card(k).key(key).child(head).child(body)
}

/// The rows of a card. A hairline sits between two rows, never above the first or below the last.
pub fn card_rows(k: &Kit, list: Vec<El>) -> El {
    let mut out = col().w_full();
    for (i, item) in list.into_iter().enumerate() {
        if i > 0 {
            out = out.child(rule(k));
        }
        out = out.child(item);
    }
    out
}

/// A section head with an optional mono count beside it.
pub fn list_section(k: &Kit, title: &str, count: Option<String>, key: &'static str) -> El {
    let t = tone(k.dark);
    let mut head = row().w_full().min_h(30.0).gap(space::MD).items_center().child(section_title(title, t.ink));
    if let Some(count) = count {
        head = head.child(words(count, data_style(), t.second));
    }
    col().key(key).w_full().gap(space::MD).child(head)
}

/// One settings group: its name and a short note on the left, its controls on the right.
pub fn settings_section(k: &Kit, key: &'static str, name: &str, note: &str, controls: El) -> El {
    let t = tone(k.dark);
    let mut head = col().w(NAME_W).gap(space::XS).child(section_title(name.to_owned(), t.ink));
    if !note.is_empty() {
        head = head.child(words(note.to_owned(), body_small_style(), t.second).wrap());
    }
    row().key(key).w_full().gap(space::XXXL).items_start().child(head).child(col().w(0.0).grow(1.0).min_w(0.0).child(controls))
}

/// A card of Home: its name and a count above the rows.
pub fn panel(k: &Kit, key: &'static str, name: &'static str, count: usize) -> El {
    let t = tone(k.dark);
    let head = row()
        .w_full()
        .h(40.0)
        .px(space::XL)
        .gap(space::LG)
        .items_center()
        .child(section_title(name, t.ink).role("heading"))
        .children((count > 0).then(|| words(count.to_string(), data_style(), t.second)));
    card(k).key(key).role("group").label(name).child(head)
}

/// The dot grid of a canvas: one shape, one point for each dot.
pub fn dot_grid(k: &Kit) -> El {
    let ink: Color = dot_ink(tone(k.dark).ink, k.dark);
    el().a11y_hidden().shape_with(move |[w, h], _| {
        let (across, down) = ((w / DOT_PITCH) as usize, (h / DOT_PITCH) as usize);
        let mut shape = Shape::with_capacity((across + 1) * (down + 1));
        for i in 0..=across {
            for j in 0..=down {
                shape = shape.rect([i as f32 * DOT_PITCH, j as f32 * DOT_PITCH, DOT_SIZE, DOT_SIZE], ink);
            }
        }
        shape
    })
}
