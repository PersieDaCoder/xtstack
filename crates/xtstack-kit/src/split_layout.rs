//! Two panes with a handle between them, and the buttons that hide and show the side pane.

use rune::{Color, El, Tx, el, row};
use rune_kit::{Kit, SplitAxis, SplitPane};

use crate::controls::words;
use crate::theme::{corner, space, tone};
use crate::type_styles::data_style;

/// The side pane of a split: where it is, how wide it is now and how narrow the panes may get.
pub struct Side {
    pub key: &'static str,
    pub label: &'static str,
    /// The side pane is at the left edge.
    pub leads: bool,
    pub width: f32,
    pub least: f32,
    pub main_least: f32,
    /// The divider shows when nobody drags it.
    pub ruled: bool,
}

/// `change` gets the new width of the side pane, or `None` for its first width.
pub fn split_layout<S: 'static>(
    k: &Kit,
    span: f32,
    pane: Side,
    main: El,
    side: El,
    change: impl Fn(&mut S, Option<f32>) + Copy + 'static,
) -> El {
    let t = tone(k.dark);
    let room = (span - 1.0).max(1.0);
    let Side { key, label, leads, width, least, main_least, ruled } = pane;
    let ratio = if leads { width / room } else { 1.0 - width / room };
    let (first, second, mins) = if leads { (side, main, (least, main_least)) } else { (main, side, (main_least, least)) };
    SplitPane::new(SplitAxis::Horizontal, ratio, first, second)
        .key(key)
        .min_sizes(mins.0, mins.1)
        .divider_color(if ruled { t.hairline } else { Color::TRANSPARENT })
        .hover_color(t.outline)
        .active_color(t.marker)
        .handle_size(9.0)
        .label(label)
        .help("Drag to resize. Double-click to reset.")
        .tab_stop(true)
        .on_change(move |s: &mut S, ratio| change(s, Some(if leads { ratio * room } else { (1.0 - ratio) * room })))
        .on_double_press(move |s: &mut S| change(s, None))
        .build(k)
        .w_full()
        .grow(1.0)
        .min_h(0.0)
}

fn icon(leads: bool, ink: Color, on: bool) -> El {
    let bar = el().w(5.0).h_full().fill(if on { ink } else { Color::TRANSPARENT });
    let bar = if leads { bar.border_sides([0.0, 1.0, 0.0, 0.0], ink) } else { bar.border_sides([0.0, 0.0, 0.0, 1.0], ink) };
    let shell = row().size(16.0, 12.0).radius(corner::MARK).border(1.0, ink).clip_x();
    if leads { shell.child(bar).child(row().grow(1.0)) } else { shell.child(row().grow(1.0)).child(bar) }
}

/// The button in the side pane that hides it. `name` is the plural noun, such as "files".
pub fn hide_pane<S: 'static>(k: &Kit, leads: bool, name: &str, press: &str, act: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    let t = tone(k.dark);
    row()
        .key(format!("hide-{name}"))
        .size(24.0, 24.0)
        .items_center()
        .justify_center()
        .radius(corner::ROW)
        .hover_fill(t.ink.alpha(0.08))
        .role("button")
        .label(format!("Hide the {name}"))
        .help(format!("Hide the {name} ({press})"))
        .focusable(true)
        .on_press(act)
        .child(icon(leads, t.second, true))
}

/// The button that shows a hidden side pane, with what the pane holds.
pub fn show_pane<S: 'static>(
    k: &Kit,
    leads: bool,
    name: &str,
    press: &str,
    caption: String,
    act: impl Fn(&mut S, &mut Tx) + 'static,
) -> El {
    let t = tone(k.dark);
    row()
        .key(format!("show-{name}"))
        .h(28.0)
        .px(space::DENSE)
        .gap(space::SM)
        .items_center()
        .radius(corner::PILL)
        .border(1.0, t.outline)
        .hover_fill(t.ink.alpha(0.08))
        .role("button")
        .label(format!("Show the {name}: {caption}"))
        .help(format!("Show the {name} ({press})"))
        .focusable(true)
        .on_press(act)
        .child(icon(leads, t.ink, false))
        .child(words(caption, data_style(), t.ink))
}
