//! Small marks with one fact each: tags, counters, dots with a word, and progress bars.

use rune::{Color, El, Icon, IntoTextStr, LineCap, Shape, TextStyle, el, icon, row};
use rune_kit::Kit;

use crate::controls::{dot, words};
use crate::theme::{Role, active, corner, space, tone};
use crate::type_styles::{body_semibold_style, body_small_medium_style, body_small_style, body_style, code_style};

/// A tinted pill with one fact.
pub fn tag(k: &Kit, role: Role, text: impl IntoTextStr) -> El {
    let hue = role.tone(active().theme, k.dark);
    row().h(22.0).px(space::DENSE).items_center().radius(corner::PILL).fill(hue.tint).border(1.0, hue.stroke.alpha(0.4)).child(words(
        text,
        body_small_medium_style(),
        hue.label,
    ))
}

/// A number or a short word in a grey pill, for news on a row or a tab.
pub fn count_badge(dark: bool, height: f32, text: impl IntoTextStr) -> El {
    let t = tone(dark);
    row()
        .h(height)
        .min_w(height)
        .px(if height < 20.0 { space::XS } else { space::SM })
        .center()
        .radius(corner::PILL)
        .fill(t.ink.alpha(if dark { 0.12 } else { 0.07 }))
        .child(words(text, body_small_style(), t.ink))
}

/// A coloured dot and a word, for a vote or an access result.
pub fn dot_line(mark: Color, text: impl IntoTextStr, ink: Color) -> El {
    row().gap(space::SM).items_center().min_w(0.0).child(dot(mark)).child(words(text, body_style(), ink).truncate())
}

/// A small icon and a word of the same colour.
pub fn icon_line(glyph: &'static Icon, text: impl IntoTextStr, font: TextStyle, ink: Color) -> El {
    row().gap(space::XS).items_center().child(icon(glyph, 13.0).color(ink)).child(words(text, font, ink))
}

/// One bar for each step. The steps up to `done` are filled.
pub fn step_bars(k: &Kit, done: usize, total: usize, color: Color) -> El {
    let rest = tone(k.dark).ink.alpha(0.12);
    let bar = |at| el().h(4.0).w(0.0).grow(1.0).radius(corner::PILL).fill(if at < done { color } else { rest });
    row().w_full().gap(space::XS).a11y_hidden().children((0..total).map(bar))
}

/// A solid disc with a tick or a cross.
pub fn disc_mark(color: Color, good: bool, size: f32) -> El {
    let shape = Shape::new().view_box(20.0, 20.0).fill_svg("M0 10A10 10 0 1 1 20 10A10 10 0 1 1 0 10Z", color);
    let sign = if good { "M5.8 10.4L8.8 13.3L14.3 7.2" } else { "M6.8 6.8L13.2 13.2M13.2 6.8L6.8 13.2" };
    el().size(size, size).a11y_hidden().shape(shape.stroke_svg(sign, size * 0.09, LineCap::Round, Color::WHITE))
}

/// A count as a share of a total: a name, a bar, a disc and the numbers.
pub fn share_bar(k: &Kit, name: &'static str, count: usize, total: usize, role: Role) -> El {
    let (t, hue) = (tone(k.dark), role.tone(active().theme, k.dark));
    let share = if total == 0 { 0.0 } else { count as f32 / total as f32 };
    let filled = if count == 0 { 0.0 } else { (300.0 * share).max(20.0) };
    row()
        .w_full()
        .h(28.0)
        .gap(space::LG)
        .items_center()
        .child(words(name, body_semibold_style(), t.ink).w(30.0))
        .child(
            el().size(300.0, 20.0)
                .radius(corner::PILL)
                .fill(t.ink.alpha(0.07))
                .child(el().size(filled, 20.0).radius(corner::PILL).fill(hue.solid)),
        )
        .child(disc_mark(hue.solid, role == Role::Green, 20.0))
        .child(words(format!("{count} of {total}"), code_style(), t.ink))
}
