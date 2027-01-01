//! The colour themes as small pictures of a window, to pick from.

use rune::{El, Tx, col, el, row};
use rune_kit::Kit;
use xtstack_core::storage::saved_settings::ThemeChoice;

use crate::controls::words;
use crate::theme::{corner, space, tone, tone_for};
use crate::type_styles::{body_medium_style, body_small_style, body_style, data_style};

/// A window drawn in the colours of one theme.
/// A small copy of the My work screen in a theme's own colours: rail, title, primary action, a
/// selected row, a link and a failure.
pub fn theme_picture(choice: ThemeChoice, dark: bool) -> El {
    let p = tone_for(choice, dark);
    let mut rail =
        col().w(28.0).h_full().px(space::XS).py(space::DENSE).gap(space::MD).fill(p.panel).border_sides([0.0, 1.0, 0.0, 0.0], p.hairline);
    // The selected item of the rail sits on a filled chip, as the app marks its current screen.
    for on in [true, false, false, false] {
        rail = rail.child(
            row()
                .w_full()
                .h(14.0)
                .px(space::XS)
                .items_center()
                .radius(corner::MARK)
                .fill(if on { p.chosen } else { p.panel })
                .child(el().size(10.0, 10.0).radius(corner::PILL).fill(if on { p.ink } else { p.third })),
        );
    }
    let title = row()
        .w_full()
        .h(34.0)
        .px(space::MD)
        .items_center()
        .child(words("My work", body_medium_style(), p.ink))
        .child(row().grow(1.0))
        .child(row().h(18.0).px(space::MD).items_center().radius(corner::PILL).fill(p.fill).child(words(
            "New",
            body_small_style(),
            p.on_fill,
        )));
    let line = |id: &'static str, name: &'static str, ink, dot| {
        row()
            .w_full()
            .h(28.0)
            .px(space::MD)
            .gap(space::SM)
            .items_center()
            .border_sides([1.0, 0.0, 0.0, 0.0], p.hairline)
            .child(words(id, data_style(), p.second))
            .child(col().w(0.0).grow(1.0).min_w(0.0).child(words(name, body_small_style(), ink).truncate()))
            .child(el().size(8.0, 8.0).radius(corner::PILL).fill(dot))
    };
    row().w_full().h(120.0).fill(p.canvas).clip_rounded(corner::ROW).a11y_hidden().child(rail).child(
        col()
            .w(0.0)
            .grow(1.0)
            .min_w(0.0)
            .h_full()
            .child(title)
            .child(line("1042", "Room picker", p.ink, p.active).fill(p.lift))
            .child(line("1043", "Linked item", p.active, p.marker))
            .child(line("1044", "Failed check", p.danger, p.danger)),
    )
}

/// One theme to pick: its picture and its name. The picked one has a stronger border and a tick.
pub fn theme_card<S: 'static>(k: &Kit, choice: ThemeChoice, on: bool, pick: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    let t = tone(k.dark);
    let name = choice.label();
    // Some families name their dark and light variants; "Dark" and "Light" are the Mode control.
    let variant = match choice.mode_label(k.dark) {
        "Dark" | "Light" => "",
        named => named,
    };
    let (width, edge) = if on { (2.0, t.marker) } else { (1.0, t.outline) };
    let mut caption = row().w_full().h(20.0).gap(space::SM).items_center().child(words(name, body_medium_style(), t.ink));
    if !variant.is_empty() {
        caption = caption.child(words(variant, body_small_style(), t.second));
    }
    if on {
        caption = caption.child(row().grow(1.0)).child(words("\u{2713}", body_style(), t.marker).a11y_hidden());
    }
    col()
        .key(format!("palette-{}", choice.key()))
        .w(0.0)
        .grow(1.0)
        .min_w(0.0)
        .gap(space::SM)
        .role("button")
        .label(format!("{name} {variant}").trim().to_owned())
        .focusable(true)
        .a11y_selected(on)
        .on_press(pick)
        .child(col().w_full().px(space::XS).py(space::XS).radius(corner::CARD).border(width, edge).child(theme_picture(choice, k.dark)))
        .child(caption)
}
