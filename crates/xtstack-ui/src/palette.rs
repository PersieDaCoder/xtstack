use rune::{Color, El, ScrollSpec, Tx, col, el, row};
use rune_kit::{Dialog, Kit, TextInput};
use xtstack_core::live::parse_link;

use crate::app::{App, Hit, PALETTE_KEY};
use crate::parts::{dot, field, note, words};
use crate::theme::{
    ROW_H, body_long_style, data_style, item_title_style, search_style, space, tone,
};

pub fn dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(palette) = &s.palette else { return };
    let t = tone(k.dark);
    let input = TextInput::new(&palette.text)
        .plain()
        .width(None)
        .label("Command, title, ID or URL")
        .placeholder("Type a command, a title, an ID, or paste a URL")
        .text_style(search_style())
        .height(40.0)
        .on_edit_opt(|s: &mut App| s.palette.as_mut().map(|p| &mut p.text))
        .on_change(|s: &mut App, _| s.palette_typed())
        .on_key_preview(|s: &mut App, ev, tx: &mut Tx| s.palette_key(ev, tx))
        .autofocus()
        .build(k)
        .key(PALETTE_KEY);
    // Keep the option list inside the panel when a large text size shrinks the window's layout
    // height: at 125% in the smallest window the dialog is capped, so the list gets what is left.
    let room = rune::memo::window_height().map_or(460.0, |h| (h - 160.0).clamp(160.0, 460.0));
    let mut list = col()
        .key("palette-list")
        .w_full()
        .px(1.0)
        .max_h(room)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .role("listbox")
        .label("Results");
    let hits = s.palette_hits();
    let typed = palette.text.text.trim();
    let local = hits.iter().any(|(hit, ..)| {
        matches!(
            hit,
            Hit::Item(_) | Hit::Pr(_) | Hit::FoundItem(_) | Hit::FoundPr(_)
        )
    });
    let no_local = parse_link(typed).is_some()
        && !local
        && !palette.waiting
        && palette.answered.as_deref() != Some(typed);
    let empty = hits.is_empty() && !palette.waiting;
    for (i, (_, name, about)) in hits.into_iter().enumerate() {
        let on = i == palette.at;
        let mut line = row()
            .key(format!("hit-{i}"))
            .w_full()
            .h(ROW_H)
            .items_center()
            .role("option")
            .focusable(true)
            .label(format!("{name}, {about}"))
            .hover_fill(t.ink.alpha(0.04))
            .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
            .on_press(move |s: &mut App, tx: &mut Tx| s.run_hit(i, tx))
            .child(
                el().w(2.0)
                    .h(ROW_H)
                    .fill(if on { t.marker } else { Color::TRANSPARENT }),
            )
            .child(
                row()
                    .w(0.0)
                    .grow(1.0)
                    .min_w(0.0)
                    .h(ROW_H)
                    .px(space::LG)
                    .gap(space::LG)
                    .items_center()
                    .child(
                        col()
                            .w(0.0)
                            .grow(1.0)
                            .min_w(0.0)
                            .child(words(name, body_long_style(), t.ink).truncate()),
                    )
                    .child(
                        col()
                            .max_w(260.0)
                            .child(words(about, data_style(), t.second).truncate()),
                    ),
            );
        if on {
            line = line
                .fill(if k.dark { t.chosen } else { t.panel })
                .a11y_selected(true);
        }
        list = list.child(line);
    }
    if empty {
        list = list.child(
            col()
                .key("palette-empty")
                .w_full()
                .px(space::XL)
                .py(space::XL)
                .gap(space::XS)
                .child(words("No results", item_title_style(), t.ink))
                .child(note(
                    k,
                    "No matches found. Try an ID, a URL, or search titles and descriptions.",
                )),
        );
    }
    let mut body = col()
        .key("palette-body")
        .w_full()
        .pb(space::LG)
        .gap(space::MD)
        .child(col().w_full().px(space::XXL).pt(space::XXS).child(field(
            k,
            palette.text.focused,
            input,
        )))
        .child(list);
    if no_local {
        body = body.child(
            col()
                .key("palette-local-none")
                .w_full()
                .px(space::XXL)
                .child(note(
                    k,
                    "No local match. Press Enter to look for it in Azure DevOps.",
                )),
        );
    }
    if palette.waiting {
        body = body.child(
            row()
                .key("palette-wait")
                .px(space::XXL)
                .gap(space::MD)
                .items_center()
                .child(dot(t.marker))
                .child(note(k, "Reading Azure DevOps.")),
        );
    }
    for (i, text) in palette.notes.iter().enumerate() {
        body = body.child(
            col()
                .key(format!("palette-note-{i}"))
                .w_full()
                .px(space::XXL)
                .child(note(k, text.clone())),
        );
    }
    Dialog::new("palette", "GO TO")
        .open(true)
        .width(680.0)
        .fit()
        .child(body)
        .on_close_tx(|s: &mut App, tx: &mut Tx| s.close_palette(tx))
        .build(k, layer);
}
