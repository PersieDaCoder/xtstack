//! One tab of the project strip: a mark, a name, a count and a cross.

use rune::{El, Icon, icon, row};

use crate::badges::count_badge;
use crate::controls::words;
use crate::icons;
use crate::theme::{corner, space, tone};
use crate::type_styles::{body_medium_style, body_style};

pub const TAB_H: f32 = 32.0;
const CLOSE_W: f32 = 24.0;
/// The space between the cross and the edges of the tab.
pub const TAB_CLOSE_IN: f32 = (TAB_H - CLOSE_W) / 2.0;

/// What a tab draws. A strip draws its tabs later, so this owns its text.
#[derive(Clone)]
pub struct TabFace {
    pub mark: &'static Icon,
    pub name: String,
    pub label: String,
    pub count: usize,
    pub width: f32,
    pub icon_only: bool,
}

/// The tab without its cross. `closable` keeps room for the cross on the selected tab.
pub fn tab_chip(dark: bool, face: &TabFace, selected: bool, closable: bool) -> El {
    let t = tone(dark);
    let ink = if selected { t.ink } else { t.second };
    let mut out = row()
        .w(face.width)
        .h(TAB_H)
        .items_center()
        .radius(corner::ROW)
        .hover_fill(t.ink.alpha(0.04))
        .focus_ring(2.0, -2.0, t.marker)
        .label(face.label.clone());
    if selected {
        out = out.fill(t.ink.alpha(if dark { 0.10 } else { 0.06 }));
    }
    let mark = icon(face.mark, 14.0).color(ink);
    if face.icon_only {
        return out.justify_center().child(mark);
    }
    let font = if selected { body_medium_style() } else { body_style() };
    out = out
        .pl(space::DENSE)
        .pr(if closable && selected { CLOSE_W + 2.0 * TAB_CLOSE_IN } else { space::DENSE })
        .gap(space::SM)
        .child(mark)
        .child(words(face.name.clone(), font, ink).w(0.0).grow(1.0).min_w(0.0).truncate());
    if face.count > 0 {
        let count = count_badge(dark, 18.0, face.count.to_string());
        // The cross takes the place of the count while the pointer is on the tab.
        out = out.child(if closable && !selected { count.group_opacity(1.0, 0.0) } else { count });
    }
    out
}

/// The cross of a tab. On a tab that is not selected it shows only under the pointer.
pub fn tab_close(dark: bool, name: &str, selected: bool) -> El {
    let t = tone(dark);
    let out = row()
        .size(CLOSE_W, CLOSE_W)
        .center()
        .radius(corner::CHIP)
        .hover_fill(t.ink.alpha(0.10))
        .label(format!("Close {name}"))
        .help(format!("Close {name}"))
        .child(icon(&icons::CLOSE, 11.0).color(t.second));
    if selected { out } else { out.group_opacity(0.0, 1.0) }
}
