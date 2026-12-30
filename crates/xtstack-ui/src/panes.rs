use rune::{El, Tx, el, row};
use rune_kit::{Kit, SplitAxis, SplitPane};

use crate::app::{App, Pane};
use crate::parts::words;
use crate::theme::{data_style, space, tone};

pub fn split(s: &App, k: &Kit, pane: Pane, window: f32, span: f32, main: El, side: El) -> El {
    if s.widths.hides(pane, window) {
        return main.w_full().grow(1.0).min_h(0.0);
    }
    let t = tone(k.dark);
    let room = (span - 1.0).max(1.0);
    let width = s.widths.get(pane, window);
    let (least, _) = pane.limits();
    let leads = pane.leads();
    let ratio = if leads {
        width / room
    } else {
        1.0 - width / room
    };
    let (first, second, mins) = if leads {
        (side, main, (least, pane.main_min()))
    } else {
        (main, side, (pane.main_min(), least))
    };
    SplitPane::new(SplitAxis::Horizontal, ratio, first, second)
        .key(pane.key())
        .min_sizes(mins.0, mins.1)
        .divider_color(if pane == Pane::Home {
            rune::Color::TRANSPARENT
        } else {
            t.hairline
        })
        .hover_color(t.outline)
        .active_color(t.marker)
        .handle_size(9.0)
        .label(pane.label())
        .help("Drag to resize. Double-click to reset.")
        .tab_stop(true)
        .on_change(move |s: &mut App, ratio| {
            let width = if leads {
                ratio * room
            } else {
                (1.0 - ratio) * room
            };
            s.widths.set(pane, Some(width));
        })
        .on_double_press(move |s: &mut App| s.widths.set(pane, None))
        .build(k)
        .w_full()
        .grow(1.0)
        .min_h(0.0)
}

fn icon(leads: bool, ink: rune::Color, on: bool) -> El {
    let bar = el()
        .w(5.0)
        .h_full()
        .fill(if on { ink } else { rune::Color::TRANSPARENT });
    let bar = if leads {
        bar.border_sides([0.0, 1.0, 0.0, 0.0], ink)
    } else {
        bar.border_sides([0.0, 0.0, 0.0, 1.0], ink)
    };
    let shell = row().size(16.0, 12.0).radius(2.0).border(1.0, ink).clip_x();
    if leads {
        shell.child(bar).child(row().grow(1.0))
    } else {
        shell.child(row().grow(1.0)).child(bar)
    }
}

fn name(pane: Pane) -> (&'static str, &'static str) {
    if pane == Pane::Files {
        ("files", "F")
    } else {
        ("threads", "Shift+T")
    }
}

pub fn hide(k: &Kit, pane: Pane) -> El {
    let t = tone(k.dark);
    let (name, key) = name(pane);
    row()
        .key(format!("hide-{name}"))
        .size(24.0, 24.0)
        .items_center()
        .justify_center()
        .radius(2.0)
        .hover_fill(t.ink.alpha(0.08))
        .role("button")
        .label(format!("Hide the {name}"))
        .help(format!("Hide the {name} ({key})"))
        .focusable(true)
        .on_press(move |s: &mut App, tx: &mut Tx| s.toggle_pane(pane, tx))
        .child(icon(pane.leads(), t.second, true))
}

pub fn show(k: &Kit, pane: Pane, caption: String) -> El {
    let t = tone(k.dark);
    let (name, key) = name(pane);
    row()
        .key(format!("show-{name}"))
        .h(28.0)
        .px(space::DENSE)
        .gap(space::SM)
        .items_center()
        .radius(999.0)
        .border(1.0, t.outline)
        .hover_fill(t.ink.alpha(0.08))
        .role("button")
        .label(format!("Show the {name}: {caption}"))
        .help(format!("Show the {name} ({key})"))
        .focusable(true)
        .on_press(move |s: &mut App, tx: &mut Tx| s.toggle_pane(pane, tx))
        .child(icon(pane.leads(), t.ink, false))
        .child(words(caption, data_style(), t.ink))
}

pub fn shown(s: &App, pane: Pane, window: f32, span: f32) -> f32 {
    if s.widths.hides(pane, window) {
        return 0.0;
    }
    let (least, _) = pane.limits();
    s.widths
        .get(pane, window)
        .min((span - 1.0 - pane.main_min()).max(least))
}
