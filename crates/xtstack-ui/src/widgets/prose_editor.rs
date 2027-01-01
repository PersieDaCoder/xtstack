use std::collections::HashMap;

use rune::{Block, ClipboardContent, El, InlineImage, Mark, TextEdit, Tx, col, row};
use xtstack_core::html::is_blank;
use xtstack_kit::base::{ComboboxState, Kit};

use crate::app::App;
use crate::widgets::browse::browse;
use crate::work_items::field_picker_state::Slot;
use crate::work_items::field_picker_view::chooser;
use crate::work_items::item_draft_state::Body;
use crate::work_items::item_open_state::Pad;
use crate::work_items::item_preview_view::blocks;
use xtstack_kit::buttons::format_tool;
use xtstack_kit::controls::{Look, card, chip, field, note, pill, section_title};
use xtstack_kit::form_controls::{text_area, text_input};
use xtstack_kit::html_blocks;
use xtstack_kit::theme::{space, tone};
use xtstack_kit::type_styles::body_long_style;

pub fn tools(s: &App, k: &Kit, pad: Pad, key: &str, edit: &TextEdit, layer: &mut Vec<El>) -> El {
    let change = |apply: fn(&mut TextEdit), focus: String| {
        move |s: &mut App, tx: &mut Tx| {
            if let Some(edit) = s.pad_mut(pad) {
                apply(edit);
            }
            tx.focus(focus.clone(), false);
        }
    };
    let on = |mark: &Mark| edit.has_mark(mark);
    let here = edit.selection_in_list();
    let mut bar = row()
        .key(format!("{key}-tools"))
        .w_full()
        .gap(space::XXS)
        .items_center()
        .child(format_tool(k, format!("{key}-bold"), "B", "Bold", on(&Mark::Bold), change(|e| e.toggle_mark(Mark::Bold), key.to_owned())))
        .child(format_tool(
            k,
            format!("{key}-italic"),
            "I",
            "Italic",
            on(&Mark::Italic),
            change(|e| e.toggle_mark(Mark::Italic), key.to_owned()),
        ))
        .child(format_tool(
            k,
            format!("{key}-code"),
            "Code",
            "Code",
            on(&Mark::Code),
            change(|e| e.toggle_mark(Mark::Code), key.to_owned()),
        ))
        .child(format_tool(
            k,
            format!("{key}-heading"),
            "Heading",
            "Heading",
            false,
            change(|e| e.toggle_block(Block::Heading(3)), key.to_owned()),
        ))
        .child(format_tool(
            k,
            format!("{key}-list"),
            "List",
            "Bullet list",
            here,
            change(|e| e.toggle_block(Block::Bullet(0)), key.to_owned()),
        ))
        .child(format_tool(
            k,
            format!("{key}-numbers"),
            "1. 2.",
            "Numbered list",
            false,
            change(|e| e.toggle_block(Block::Numbered(0)), key.to_owned()),
        ));
    let linking = s.linking.as_ref().filter(|l| l.0 == pad);
    bar = bar
        .child(format_tool(
            k,
            format!("{key}-link"),
            "Link",
            "Link the selected text",
            linking.is_some(),
            move |s: &mut App, tx: &mut Tx| {
                s.linking = if s.linking.as_ref().is_some_and(|l| l.0 == pad) { None } else { Some((pad, TextEdit::new(""))) };
                if s.linking.is_some() {
                    tx.focus_when_shown("link-url", true);
                }
            },
        ))
        .child(chooser(s, k, Slot::Mention(pad), layer));
    let Some((_, url)) = linking else { return bar };
    let focus = key.to_owned();
    let (go, enter) = (focus.clone(), focus);
    let input = text_input(url, "Address of the link", "https://")
        .on_edit_opt(|s: &mut App| s.linking.as_mut().map(|l| &mut l.1))
        .on_key(move |s: &mut App, ev, tx: &mut Tx| {
            if ev.key == rune::Key::Enter && !ev.mods.cmd {
                s.set_link(&enter, tx);
                return true;
            }
            false
        })
        .build(k)
        .key("link-url");
    let add = pill(k, "Set link", Look::Outline).on_press(move |s: &mut App, tx: &mut Tx| s.set_link(&go, tx)).build(k).key("link-set");
    col().w_full().gap(space::SM).child(bar).child(
        row()
            .w_full()
            .gap(space::MD)
            .items_center()
            .child(col().w(0.0).grow(1.0).min_w(0.0).child(field(k, url.focused, input)))
            .child(add),
    )
}

#[allow(clippy::too_many_arguments)]
pub fn pad(
    s: &App,
    k: &Kit,
    which: Pad,
    key: String,
    name: &'static str,
    hint: &'static str,
    edit: &TextEdit,
    rows: (usize, usize),
    layer: &mut Vec<El>,
) -> El {
    let shots = if edit.pills().next().is_some() { s.pictures() } else { HashMap::new() };
    let input = text_area(edit, name, hint, (rows.0, rows.1))
        .return_inserts_newline(true)
        .on_edit_opt(move |s: &mut App| s.pad_mut(which))
        .on_key(App::on_confirm_key)
        .on_input_paste(move |s: &mut App, content: &ClipboardContent, _: &mut Tx| s.paste_into(which, content))
        .pill_inline_image(move |id| {
            let image = shots.get(id)?;
            let [w, h] = image.size()?.map(|v| v as f32);
            let scale = (320.0 / w).min(200.0 / h).min(1.0);
            Some(InlineImage::new(image.pixels().clone(), w * scale, h * scale, 0.0))
        })
        .build(k)
        .key(key.clone());
    let shell = field(k, edit.focused, input);
    let open = edit.focused
        || s.linking.as_ref().is_some_and(|l| l.0 == which)
        || s.choosers.get(&Slot::Mention(which)).is_some_and(ComboboxState::is_open);
    if open { col().w_full().gap(space::XS).child(tools(s, k, which, &key, edit, layer)).child(shell) } else { shell }
}

/// Markdown with the names of people, the pictures and the links of this app.
pub fn prose(s: &App, k: &Kit, source: &str, font: rune::TextStyle) -> El {
    xtstack_kit::prose::prose(k, s.name_mentions(source), font, s.pictures(), |s: &mut App, url, tx| browse(s, tx, url))
}

pub fn body(s: &App, k: &Kit, which: Body, key: &'static str, source: &str, rows: usize, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let markdown = s.selected_index().and_then(|i| s.form_of(i)).is_some_and(|f| f.is_markdown(which.field()));
    let rich = s.draft.as_ref().and_then(|d| d.body(which)).filter(|_| s.can_write() && !markdown);
    let head = row().w_full().min_h(28.0).items_center().gap(space::MD).child(section_title(which.name(), t.ink)).child(row().grow(1.0));
    let out = col().key(key).w_full().gap(space::DENSE);
    let empty_source = source.trim().is_empty() || (!markdown && html_blocks::blocks(source).is_empty());
    let Some(rich) = rich else {
        if empty_source {
            return row()
                .key(key)
                .w_full()
                .min_h(28.0)
                .gap(space::MD)
                .items_center()
                .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
                .child(section_title(which.name(), t.ink))
                .child(note(k, "No text."));
        }
        let shown = if markdown { prose(s, k, source, body_long_style()) } else { blocks(s, k, source) };
        // Reading-only prose closes on the same hairline an editable field draws under its text,
        // so every body section ends on one rule and the screen can space sections without doubles.
        let lined = col().w_full().pb(space::CARD).border_sides([0.0, 0.0, 1.0, 0.0], t.hairline).child(shown);
        if !markdown {
            return out.child(head).child(lined);
        }
        let note_line = note(k, "This text is stored as Markdown. Edit it in the browser.").w_full();
        return out.child(head.child(chip(k, "Read-only"))).child(note_line).child(lined);
    };
    let locked = rich.is_locked();
    let blank = rich.pieces.iter().all(|p| p.edit.as_ref().is_some_and(|e| e.text.trim().is_empty() && e.pills().next().is_none()));
    let out = if blank { col().key(key).w_full().gap(space::XXS) } else { out };
    let mut out = out.child(if locked { head.child(chip(k, "Part read-only")) } else { head });
    if locked {
        out = out.child(
            note(
                k,
                "The marked parts have formatting that this app cannot keep, so they stay as they are. You can edit the text around them.",
            )
            .w_full(),
        );
    }
    let mut first = true;
    for (i, piece) in rich.pieces.iter().enumerate() {
        match &piece.edit {
            Some(edit) => {
                let name = if first { format!("{key}-edit") } else { format!("{key}-edit-{i}") };
                first = false;
                let min_rows = if blank { 1 } else { 2 };
                out = out.child(pad(s, k, Pad::Body(which, i), name, which.name(), "No text", edit, (min_rows, rows), layer));
            }
            None if is_blank(piece.source()) => {}
            None => {
                // Formatting the app cannot keep: shown as it was, in a card.
                out = out.child(card(k).key(format!("{key}-locked-{i}")).px(space::MD).py(space::SM).child(blocks(s, k, piece.source())))
            }
        }
    }
    out
}
