use rune::{Color, El, TextHighlight, Tx, col, row};
use rune_kit::{Dialog, Kit, TextInput};
use xtstack_core::connectors::provider::{item_name, revision};

use crate::app::App;
use crate::shell::urls::item_tag;
use crate::shell::write_plan_view::{mark, snag, who};
use crate::widgets::controls::{Look, callout, card, fact, field, kind_chip, label, never_enter, note, pill, rule, send_key, value, words};
use crate::widgets::theme::{Role, corner, diff_grounds, space, tone};
use crate::widgets::type_styles::{body_long_style, body_style, data_style};
use crate::work_items::item_draft_state::{Change, is_long};
use crate::work_items::item_save_state::DELETE_KEY;
use crate::work_items::text_diff;
use crate::work_items::text_diff::Line;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mark {
    Removed,
    Added,
}

fn ground(k: &Kit, mark: Mark, word: bool) -> rune::Color {
    let at = if mark == Mark::Added { 1 } else { 4 } + if word { 2 } else { 0 };
    diff_grounds(k.dark)[at].1
}

fn marked(k: &Kit, content: &str, mark: Mark, ranges: &[std::ops::Range<usize>]) -> El {
    let t = tone(k.dark);
    let shade = ground(k, mark, true);
    let line = words(content.to_owned(), body_style(), t.ink)
        .wrap()
        .text_highlights(ranges.iter().map(|r| TextHighlight::new(r.clone(), shade).radius(corner::MARK)));
    if mark == Mark::Removed { line.strikes(ranges.iter().map(|r| (r.start, r.end, Some(t.danger)))) } else { line }
}

fn text_changes(k: &Kit, old: &str, new: &str) -> El {
    let t = tone(k.dark);
    let mut out = card(k);
    for (i, line) in text_diff::lines(old, new).into_iter().enumerate() {
        let base = row().w_full().items_stretch().border_sides([if i > 0 { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0], t.hairline);
        let sign = |mark: &'static str, ink| {
            row().w(24.0).px(space::MD).py(space::XS).border_sides([0.0, 1.0, 0.0, 0.0], t.hairline).child(words(mark, data_style(), ink))
        };
        let content = |body: El| col().w(0.0).grow(1.0).min_w(0.0).px(space::MD).py(space::XS).child(body);
        out = out.child(match line {
            Line::Folded(count) => base.fill(t.lift).child(sign(" ", t.second)).child(content(words(
                format!("{count} lines without a change"),
                body_style(),
                t.second,
            ))),
            Line::Same(text) => base.child(sign(" ", t.second)).child(content(words(text, body_style(), t.second).wrap())),
            Line::Removed(text, ranges) => base
                .fill(ground(k, Mark::Removed, false))
                .child(sign("\u{2212}", t.ink))
                .child(content(marked(k, &text, Mark::Removed, &ranges))),
            Line::Added(text, ranges) => {
                base.fill(ground(k, Mark::Added, false)).child(sign("+", t.ink)).child(content(marked(k, &text, Mark::Added, &ranges)))
            }
        });
    }
    out
}

const FIELD_W: f32 = 112.0;

fn change_key(change: &Change) -> String {
    format!("change-{}", change.field.to_lowercase().replace(' ', "-"))
}

fn field_name(k: &Kit, change: &Change) -> El {
    let t = tone(k.dark);
    let name = col().gap(space::XS).items_start().child(words(change.field.clone(), body_style(), t.ink));
    if change.server.is_some() && change.mine { name.child(words("Both changed", body_style(), t.danger).key("both")) } else { name }
}

fn field_cell(k: &Kit, change: &Change) -> El {
    let t = tone(k.dark);
    col().w(FIELD_W).px(space::MD).py(space::MD).border_sides([0.0, 1.0, 0.0, 0.0], t.hairline).child(field_name(k, change))
}

fn value_cell(k: &Kit, content: El, tint: Option<Color>, rule: bool) -> El {
    let t = tone(k.dark);
    let mut c = col().w(0.0).grow(1.0).min_w(0.0).px(space::MD).py(space::MD).child(content);
    if rule {
        c = c.border_sides([0.0, 1.0, 0.0, 0.0], t.hairline);
    }
    if let Some(tint) = tint {
        c = c.fill(tint);
    }
    c
}

fn short_change(k: &Kit, change: &Change, conflict: bool) -> El {
    let t = tone(k.dark);
    let (gone, added) = text_diff::words(&change.old, &change.new);
    let empty = |ink| col().w_full().child(words("Empty", body_style(), ink));
    let no_change = || col().w_full().child(words("\u{2013}", body_style(), t.second).label("No change"));
    let before = if change.old.is_empty() {
        value_cell(k, empty(t.second), None, true)
    } else if conflict {
        value_cell(k, words(change.old.clone(), body_style(), t.second).wrap(), Some(ground(k, Mark::Removed, false)), true)
    } else {
        value_cell(k, marked(k, &change.old, Mark::Removed, &gone), Some(ground(k, Mark::Removed, false)), true)
    };
    let mut line = row().key(change_key(change)).w_full().items_stretch().child(field_cell(k, change)).child(before);
    if conflict {
        line = line.child(match &change.server {
            Some(server) if !server.is_empty() => value_cell(
                k,
                marked(k, server, Mark::Added, &text_diff::words(&change.old, server).1),
                Some(ground(k, Mark::Added, false)),
                true,
            ),
            Some(_) => value_cell(k, empty(t.ink), None, true),
            None => value_cell(k, no_change(), None, true),
        });
    }
    let after = if !change.mine {
        value_cell(k, no_change(), None, !conflict)
    } else if change.new.is_empty() {
        value_cell(k, empty(t.ink), None, !conflict)
    } else {
        value_cell(k, marked(k, &change.new, Mark::Added, &added), Some(ground(k, Mark::Added, false)), !conflict)
    };
    let line = line.child(after);
    if conflict { line } else { line.child(col().w(28.0).py(space::MD).items_center().child(drop_button(k, change))) }
}

fn drop_button(k: &Kit, change: &Change) -> El {
    let t = tone(k.dark);
    let field = change.field.clone();
    row()
        .key(format!("drop-{}", change_key(change)))
        .size(24.0, 24.0)
        .items_center()
        .justify_center()
        .radius(corner::CHIP)
        .hover_fill(t.ink.alpha(0.08))
        .role("button")
        .label(format!("Take {field} out of this update"))
        .help("Take this change out and restore the old value")
        .focusable(true)
        .on_press(move |s: &mut App| s.drop_change(&field))
        .child(words("\u{00D7}", body_long_style(), t.second))
}

fn long_change(k: &Kit, change: &Change) -> El {
    let t = tone(k.dark);
    let mut head =
        row().w_full().items_start().gap(space::MD).child(col().w(0.0).grow(1.0).min_w(0.0).items_start().child(field_name(k, change)));
    if change.server.is_none() {
        head = head.child(drop_button(k, change));
    }
    let mut out = col().key(change_key(change)).w_full().py(space::MD).gap(space::SM).child(head);
    if let Some(server) = &change.server {
        out = out.child(row().w_full().pl(space::MD).child(label("On server", t.second))).child(text_changes(k, &change.old, server));
        if change.mine {
            out = out.child(row().w_full().pl(space::MD).child(label("Your draft", t.ink)));
        }
    }
    if change.mine && change.old == change.new {
        return out.child(note(k, "Only the formatting changes. The words stay the same."));
    }
    if change.mine { out.child(text_changes(k, &change.old, &change.new)) } else { out }
}

pub fn review_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let t = tone(k.dark);
    let Some(review) = &s.review else { return };
    let Some(item) = s.index_of(&review.item).map(|i| &s.items[i]) else {
        return;
    };
    let expired = s.review_expired();
    let conflict = review.conflict.is_some();
    let heading = |content: &'static str, rule: bool| {
        let h = row().w(0.0).grow(1.0).min_w(0.0).h(28.0).px(space::MD).items_center();
        let h = if rule { h.border_sides([0.0, 1.0, 0.0, 0.0], t.hairline) } else { h };
        h.child(label(content, t.second))
    };
    let mut head = row()
        .w_full()
        .items_stretch()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
        .child(
            row()
                .w(FIELD_W)
                .h(28.0)
                .px(space::MD)
                .items_center()
                .border_sides([0.0, 1.0, 0.0, 0.0], t.hairline)
                .child(label("Field", t.second)),
        )
        .child(heading("Old", true));
    if conflict {
        head = head.child(heading("On server", true));
    }
    let head = head.child(heading(if conflict { "Your draft" } else { "New" }, !conflict)).children((!conflict).then(|| row().w(28.0)));
    let (long, short): (Vec<&Change>, Vec<&Change>) = review.changes.iter().partition(|c| is_long(&c.field));
    let mut body = col()
        .key("review-body")
        .w_full()
        .px(space::XXL)
        .pb(space::XXL)
        .gap(space::LG)
        .child(who(s, k, &[(item.org.clone(), item.project.clone())], false))
        .child(
            words(
                format!(
                    "{} · {}{}",
                    item_tag(&item.org, item.id),
                    item.title,
                    revision(&item.org, item.rev).map(|rev| format!(" · rev {rev}")).unwrap_or_default()
                ),
                body_style(),
                t.second,
            )
            .wrap(),
        )
        .children(snag(s, k));
    if let Some(rev) = review.conflict {
        let by = review.by.clone().unwrap_or("Someone".into());
        let what = revision(&item.org, rev).map_or("a newer version".to_owned(), |rev| format!("rev {rev}"));
        body = body.child(callout(k, Role::Red).key("conflict").child(
            words(format!("Nothing was sent. {by} saved {what} while you edited. Your draft is safe."), body_style(), t.danger).wrap(),
        ));
    } else if expired {
        body = body.child(
            callout(k, Role::Red)
                .key("expired")
                .child(words("This review is older than 15 minutes. Build it again before you send it.", body_style(), t.danger).wrap()),
        );
    }
    if !short.is_empty() {
        let mut table = card(k).child(head);
        for (i, change) in short.into_iter().enumerate() {
            // A separate line, because the tint of a cell would cover a border of its row.
            table = table.children((i > 0).then(|| rule(k))).child(short_change(k, change, conflict));
        }
        body = body.child(table);
    }
    let body = body.child(col().w_full().children(long.into_iter().map(|c| long_change(k, c))));
    let cancel = pill(k, "Cancel", Look::Outline)
        .disabled(s.is_sending())
        .on_press(|s: &mut App| s.close_review())
        .build(k)
        .key("review-cancel")
        .autofocus();
    let send = if conflict {
        pill(k, "Review on new revision", Look::Primary).on_press(|s: &mut App| s.rebase_review()).build(k).key("review-rebase")
    } else if expired {
        pill(k, "Build review again", Look::Primary).on_press(|s: &mut App| s.open_review()).build(k).key("review-rebuild")
    } else {
        let name = if s.out.unsure.is_some() { "Check and send" } else { "Update" };
        let ready = s.may_send(&item.org, &item.project, false);
        let look = if ready { Look::Primary } else { Look::Outline };
        never_enter(
            pill(k, &format!("{name} {}  {}", item_name(&item.org, item.id), send_key()), look)
                .disabled(!ready)
                .on_press(|s: &mut App, tx: &mut Tx| s.send_review(tx))
                .build(k)
                .key("review-confirm"),
        )
    };
    let foot = row().w_full().gap(space::MD).items_center().child(mark(s, k)).child(row().grow(1.0)).child(cancel).child(send);
    Dialog::new("review", "Review changes")
        .open(true)
        .width(if conflict { 880.0 } else { 720.0 })
        .fit()
        .body_scrollable(true)
        .child(body)
        .footer(foot)
        .on_close(|s: &mut App| s.close_review())
        .build(k, layer);
}

pub fn delete_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let t = tone(k.dark);
    let Some(dialog) = &s.delete else { return };
    let Some(index) = s.index_of(&dialog.item) else {
        return;
    };
    let item = &s.items[index];
    let children = s.child_count(index).map_or("Not loaded".to_owned(), |n| n.to_string());
    let id = item.id.to_string();
    let input = TextInput::new(&dialog.typed)
        .plain()
        .width(None)
        .label("Work item ID")
        .placeholder(format!("Type {id}"))
        .on_edit_opt(|s: &mut App| s.delete.as_mut().map(|d| &mut d.typed))
        .autofocus()
        .on_key(App::on_confirm_key)
        .build(k)
        .key(DELETE_KEY);
    let body = col()
        .key("delete-body")
        .w_full()
        .px(space::XXL)
        .pb(space::XXL)
        .gap(space::LG)
        .child(who(s, k, &[(item.org.clone(), item.project.clone())], false))
        .children(snag(s, k))
        .child(
            col()
                .w_full()
                .child(fact(k, "ID", value(id.clone(), data_style(), t.ink)))
                .child(fact(k, "Type", row().w_full().min_w(0.0).px(space::MD).child(kind_chip(k, item.kind.clone()))))
                .child(fact(k, "Title", value(item.title.clone(), body_style(), t.ink)))
                .child(fact(k, "Children", value(children, body_style(), t.ink))),
        )
        .child(note(k, "The item goes to the Recycle Bin. You can restore it. This app never deletes for good."))
        .child(col().w_full().gap(space::XS).child(words(format!("Type {id} to confirm"), body_style(), t.ink)).child(field(
            k,
            dialog.typed.focused,
            input,
        )));
    let foot = row()
        .w_full()
        .gap(space::MD)
        .items_center()
        .child(mark(s, k))
        .child(row().grow(1.0))
        .child(
            pill(k, "Cancel", Look::Outline)
                .disabled(s.is_sending())
                .on_press(|s: &mut App| s.close_delete())
                .build(k)
                .key("delete-cancel"),
        )
        .child(never_enter(
            pill(k, &format!("Delete {id}"), Look::Danger)
                .disabled(!s.can_delete() || !s.may_send(&item.org, &item.project, false))
                .on_press(|s: &mut App| s.confirm_delete())
                .build(k)
                .key("delete-confirm"),
        ));
    Dialog::new("delete", "Delete work item")
        .open(true)
        .width(520.0)
        .fit()
        .body_scrollable(true)
        .child(body)
        .footer(foot)
        .on_close(|s: &mut App| s.close_delete())
        .build(k, layer);
}
