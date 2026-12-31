use rune::{El, TextEdit, Tx, col, row};
use rune_kit::Kit;
use xtstack_core::connectors::provider::Provider;
use xtstack_core::model::{HistoryEntry, ItemDetail};

use crate::app::{App, short_time};
use crate::widgets::controls::{Look, note, person_avatar, person_avatar_fit, pill, words};
use crate::widgets::prose_editor;
use crate::widgets::theme::{corner, space, tone};
use crate::widgets::type_styles::{body_medium_style, body_semibold_style, body_style, data_style};
use crate::work_items::item_detail_view::section;
use crate::work_items::item_open_state::Pad;
use crate::work_items::item_preview_view::blocks;

fn change_line(field: &str, old: &str, new: &str) -> String {
    let day = |text: &str| {
        if field.ends_with("date") { text.get(..10).unwrap_or(text).to_owned() } else { text.to_owned() }
    };
    match (old.is_empty(), new.is_empty()) {
        (true, true) => format!("{field} changed"),
        (true, false) => format!("{field}: {}", day(new)),
        (false, true) => format!("{field}: {} removed", day(old)),
        (false, false) => format!("{field}: {} \u{2192} {}", day(old), day(new)),
    }
}

pub(crate) fn history(s: &App, k: &Kit, entries: &[HistoryEntry]) -> El {
    let t = tone(k.dark);
    let mut out = section(k, "History", None, "item-history");
    if entries.is_empty() {
        return out.child(note(k, "No history."));
    }
    let who = body_semibold_style();
    for entry in entries {
        let changes = entry.changes.iter().map(|c| words(change_line(&c.field, &c.old, &c.new), body_style(), t.ink).wrap());
        out = out.child(
            row()
                .w_full()
                .gap(space::LG)
                .pt(space::DENSE)
                .pb(space::CARD)
                .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
                .child(col().w(196.0).gap(space::XS).child(person_avatar_fit(s, k, &entry.author, who, t.ink, 24.0)).child(words(
                    short_time(&entry.when),
                    data_style(),
                    t.second,
                )))
                .child(col().w(0.0).grow(1.0).min_w(0.0).gap(space::XS).children(changes)),
        );
    }
    out
}

/// A quiet text action in a row: sentence case, a soft tint on hover.
pub(crate) fn small(k: &Kit, name: &str, key: String, spoken: String, act: impl Fn(&mut App, &mut Tx) + 'static) -> El {
    let t = tone(k.dark);
    row()
        .key(key)
        .h(24.0)
        .px(space::SM)
        .items_center()
        .radius(corner::CHIP)
        .hover_fill(t.ink.alpha(0.06))
        .role("button")
        .label(spoken)
        .focusable(true)
        .on_press(act)
        .child(words(name.to_owned(), body_medium_style(), t.second))
}

pub(crate) fn comment_hint(org: &str) -> &'static str {
    if Provider::of(org).abilities().files { "Write a comment. Paste a screenshot here." } else { "Write a comment." }
}

pub(crate) fn comments(s: &App, k: &Kit, detail: &ItemDetail, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let form = s.selected_index().and_then(|i| s.form_of(i));
    let count = form.map_or(detail.comments.len(), |f| f.comments.len());
    let total = count;
    let mut out = section(k, "Comments", Some(count.to_string()), "item-comments");
    let blank = TextEdit::new("");
    let talk = s.talk();
    if s.can_write() {
        let edit = talk.map_or(&blank, |t| &t.text);
        let pad =
            prose_editor::pad(s, k, Pad::Comment, Pad::Comment.tag(), "New comment", comment_hint(&detail.item.org), edit, (2, 14), layer);
        let add = pill(k, "Add comment", Look::Quiet)
            .disabled(!s.may_comment())
            .on_press(|s: &mut App| s.plan_comment())
            .build(k)
            .key("comment-add");
        out = out.child(pad).child(row().w_full().items_center().child(row().grow(1.0)).child(add));
    }
    if count == 0 {
        out = out.child(note(k, "No comments."));
    }
    let author = body_semibold_style();
    let shell = |i: usize, last: bool, name: &str, when: &str, buttons: Option<El>| {
        let head = row()
            .w_full()
            .min_h(28.0)
            .gap(space::MD)
            .items_center()
            .child(person_avatar(s, k, name, author, t.ink, 24.0))
            .child(words(short_time(when), data_style(), t.second))
            .child(row().grow(1.0))
            .children(buttons);
        let mut body = col().key(format!("comment-{i}")).w_full().pt(space::DENSE).pb(space::CARD).gap(space::SM);
        // The last row closes on the section hairline above the next section (or the view's end),
        // so the list and the section rule never double up.
        if !last {
            body = body.border_sides([0.0, 0.0, 1.0, 0.0], t.hairline);
        }
        body.child(head)
    };
    let Some(form) = form else {
        return out.children(
            detail
                .comments
                .iter()
                .enumerate()
                .map(|(i, c)| shell(i, i + 1 == total, &c.author, &c.when, None).child(blocks(s, k, &c.body))),
        );
    };
    for (i, comment) in form.comments.iter().enumerate() {
        let open = talk.and_then(|t| t.edit.as_ref()).filter(|e| e.0 == comment.id);
        if let Some((_, _, edit)) = open {
            let pad = prose_editor::pad(s, k, Pad::OldComment, Pad::OldComment.tag(), "Comment", "", edit, (2, 14), layer);
            let cancel = pill(k, "Cancel", Look::Quiet)
                .on_press(|s: &mut App| {
                    if let Some(talk) = s.talk_mut() {
                        talk.edit = None
                    }
                })
                .build(k)
                .key("comment-cancel");
            let blank = xtstack_core::html::is_blank(&crate::widgets::rich_text::export(edit));
            // A blank save is disabled and falls back to a quiet text action instead of a faded
            // filled pill; once there is text to save it is the one primary in the comment block.
            let save = if blank {
                pill(k, "Save comment", Look::Quiet)
                    .disabled(true)
                    .on_press(|s: &mut App| s.plan_edit_comment())
                    .build(k)
                    .key("comment-save")
            } else {
                pill(k, "Save comment", Look::Primary).on_press(|s: &mut App| s.plan_edit_comment()).build(k).key("comment-save")
            };
            let buttons = row()
                .w_full()
                .gap(space::MD)
                .items_center()
                .children(blank.then(|| words("Write a comment before saving.", body_style(), t.second).key("comment-edit-problem")))
                .child(row().grow(1.0))
                .child(cancel)
                .child(save);
            out = out.child(shell(i, i + 1 == total, &comment.author.name, &comment.when, None).child(pad).child(buttons));
            continue;
        }
        let buttons = (comment.mine && s.can_write()).then(|| {
            let (id, own) = (comment.id, comment.clone());
            row()
                .gap(space::XS)
                .child(small(
                    k,
                    "Edit",
                    format!("comment-change-{i}"),
                    format!("Edit your comment of {}", short_time(&comment.when)),
                    move |s, tx| s.edit_comment(&own, tx),
                ))
                .child(small(
                    k,
                    "Delete",
                    format!("comment-delete-{i}"),
                    format!("Delete your comment of {}", short_time(&comment.when)),
                    move |s, _| s.plan_delete_comment(id),
                ))
        });
        out = out.child(shell(i, i + 1 == total, &comment.author.name, &comment.when, buttons).child(blocks(s, k, &comment.html)));
    }
    out
}
