use rune::{El, Tx, col, row};
use rune_kit::{Dialog, Kit, TextInput};

use crate::app::{App, Screen, Slot, side_tag};
use crate::choose::chooser;
use crate::parts::{Look, chip, fact, field, label, note, pill, section_title, send_key, words};
use crate::theme::{body_style, data_style, space, tone};

pub fn many_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let t = tone(k.dark);
    let Some(many) = &s.many else { return };
    let mut menus = Vec::new();
    let hours = |name: &'static str,
                 key: &'static str,
                 edit: &rune::TextEdit,
                 get: fn(&mut App) -> Option<&mut rune::TextEdit>| {
        let input = TextInput::new(edit)
            .plain()
            .width(None)
            .label(name)
            .placeholder("Keep")
            .on_edit_opt(move |s: &mut App| get(s))
            .on_key(App::on_confirm_key)
            .build(k)
            .key(key);
        fact(k, name, field(k, edit.focused, input))
    };
    let mut facts = col().w_full().gap(space::XS);
    for slot in [
        Slot::ManyState,
        Slot::ManyAssignee,
        Slot::ManySprint,
        Slot::ManyArea,
        Slot::ManyPriority,
        Slot::ManyTag,
    ] {
        facts = facts.child(fact(
            k,
            if slot == Slot::ManyTag {
                "Add tag"
            } else {
                slot.name()
            },
            chooser(s, k, slot, &mut menus),
        ));
    }
    let facts = facts
        .child(hours("Remaining", "many-remaining", &many.remaining, |s| {
            s.many.as_mut().map(|m| &mut m.remaining)
        }))
        .child(hours("Estimate", "many-estimate", &many.estimate, |s| {
            s.many.as_mut().map(|m| &mut m.estimate)
        }));
    let mut names = col().key("many-items").w_full();
    for key in many.items.iter().take(12) {
        if let Some(item) = s.index_of(key).map(|i| &s.items[i]) {
            names = names.child(
                row()
                    .w_full()
                    .h(28.0)
                    .gap(space::LG)
                    .items_center()
                    .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
                    .child(
                        row()
                            .w(64.0)
                            .child(words(item.id.to_string(), data_style(), t.second)),
                    )
                    .child(
                        col()
                            .w(0.0)
                            .grow(1.0)
                            .min_w(0.0)
                            .child(words(item.title.clone(), body_style(), t.ink).truncate()),
                    ),
            );
        }
    }
    if many.items.len() > 12 {
        names = names.child(note(k, format!("{} more", many.items.len() - 12)));
    }
    let items = col()
        .w_full()
        .gap(space::SM)
        .child(section_title("Items", t.ink))
        .child(names);
    let body = col()
        .key("many-body")
        .w_full()
        .px(space::XXL)
        .pb(space::XXL)
        .gap(space::LG)
        .child(note(
            k,
            "Only the fields that you set here change. The next step shows each item.",
        ))
        .child(facts)
        .child(items);
    let problem = many.problem();
    let look = if problem.is_some() {
        Look::Outline
    } else {
        Look::Primary
    };
    let foot = row()
        .w_full()
        .gap(space::MD)
        .items_center()
        .children(problem.map(|p| words(p, body_style(), t.second).key("many-problem")))
        .child(row().grow(1.0))
        .child(
            pill(k, "Cancel", Look::Quiet)
                .on_press(|s: &mut App| s.many = None)
                .build(k)
                .key("many-cancel"),
        )
        .child(
            pill(k, &format!("Review  {}", send_key()), look)
                .disabled(problem.is_some())
                .on_press(|s: &mut App| s.plan_many())
                .build(k)
                .key("many-review"),
        );
    let title = format!("CHANGE {} ITEMS", many.items.len());
    Dialog::new("many", title)
        .open(true)
        .width(640.0)
        .fit()
        .body_scrollable(true)
        .child(body)
        .footer(foot)
        .on_close(|s: &mut App| s.many = None)
        .build(k, layer);
    layer.append(&mut menus);
}

pub fn split_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let t = tone(k.dark);
    let Some(split) = &s.split else { return };
    let Some(parent) = s.index_of(&split.parent).map(|i| &s.items[i]) else {
        return;
    };
    let head = |name: &'static str, width: f32| {
        if width > 0.0 {
            row().w(width).child(label(name, t.second))
        } else {
            row()
                .w(0.0)
                .grow(1.0)
                .min_w(0.0)
                .child(label(name, t.second))
        }
    };
    let mut table = col().key("split-rows").w_full().gap(space::XS).child(
        row()
            .w_full()
            .h(24.0)
            .gap(space::LG)
            .items_center()
            .child(head("Task", 0.0))
            .child(head("Done when", 220.0))
            .child(head("Hours", 64.0))
            .child(row().w(24.0)),
    );
    for (i, line) in split.rows.iter().enumerate() {
        let cell =
            move |name: &'static str,
                  key: &'static str,
                  hint: &'static str,
                  edit: &rune::TextEdit,
                  of: fn(&mut crate::app::SplitRow) -> &mut rune::TextEdit| {
                let input = TextInput::new(edit)
                    .plain()
                    .width(None)
                    .label(format!("{name}, task {}", i + 1))
                    .placeholder(hint)
                    .on_edit_opt(move |s: &mut App| {
                        s.split.as_mut().and_then(|p| p.rows.get_mut(i)).map(of)
                    })
                    .on_change(|s: &mut App, _| s.grow_split())
                    .on_key(App::on_confirm_key)
                    .build(k)
                    .key(format!("split-{key}-{i}"));
                field(k, edit.focused, input)
            };
        let tag = side_tag(&line.title.text).map(|tag| chip(k, tag));
        table = table.child(
            row()
                .key(format!("split-row-{i}"))
                .w_full()
                .gap(space::LG)
                .items_center()
                .child(
                    row()
                        .w(0.0)
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(space::MD)
                        .items_center()
                        .child(col().w(0.0).grow(1.0).min_w(0.0).child(cell(
                            "Title",
                            "title",
                            "FE: ..., BE: ... or AI: ...",
                            &line.title,
                            |r| &mut r.title,
                        )))
                        .children(tag),
                )
                .child(col().w(220.0).child(cell(
                    "Done when",
                    "done",
                    "Optional",
                    &line.done,
                    |r| &mut r.done,
                )))
                .child(
                    col()
                        .w(64.0)
                        .child(cell("Hours", "hours", "6", &line.hours, |r| &mut r.hours)),
                )
                .child(
                    row()
                        .key(format!("split-drop-{i}"))
                        .size(24.0, 24.0)
                        .items_center()
                        .justify_center()
                        .radius(2.0)
                        .hover_fill(t.ink.alpha(0.08))
                        .role("button")
                        .label(format!("Remove task {}", i + 1))
                        .focusable(true)
                        .on_press(move |s: &mut App| s.drop_split_row(i))
                        .child(words("\u{00D7}", body_style(), t.second)),
                ),
        );
    }
    let body = col()
        .key("split-body")
        .w_full()
        .px(space::XXL)
        .pb(space::XXL)
        .gap(space::LG)
        .child(words(format!("{} {} \u{00B7} {}", parent.org, parent.id, parent.title), body_style(), t.second).key("split-parent").wrap())
        .child(note(k, "Each row becomes a task. It takes the sprint and area of this item, and you as assignee. FE, BE or AI at the start of a title becomes a tag."))
        .child(table);
    let problem = split.problem();
    let look = if problem.is_some() {
        Look::Outline
    } else {
        Look::Primary
    };
    let foot = row()
        .w_full()
        .gap(space::MD)
        .items_center()
        .child(
            words(
                problem
                    .clone()
                    .unwrap_or_else(|| format!("{} h in total", split.total())),
                body_style(),
                t.second,
            )
            .key("split-problem"),
        )
        .child(row().grow(1.0))
        .child(
            pill(k, "Close", Look::Quiet)
                .on_press(|s: &mut App| s.close_split())
                .build(k)
                .key("split-close"),
        )
        .child(
            pill(k, &format!("Review  {}", send_key()), look)
                .disabled(problem.is_some())
                .on_press(|s: &mut App, _: &mut Tx| s.plan_split())
                .build(k)
                .key("split-review"),
        );
    Dialog::new("split", "BREAK DOWN")
        .open(true)
        .width(860.0)
        .fit()
        .body_scrollable(true)
        .child(body)
        .footer(foot)
        .on_close(|s: &mut App| s.close_split())
        .build(k, layer);
}

pub fn bar(s: &App, k: &Kit) -> Option<El> {
    let t = tone(k.dark);
    if s.marked.is_empty() || !matches!(s.screen, Screen::Work | Screen::Sprint | Screen::Query) {
        return None;
    }
    let count = s.marked.len();
    let bar = row()
        .key("marks")
        .w_full()
        .h(44.0)
        .px(space::XL)
        .gap(space::MD)
        .items_center()
        .fill(t.panel)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.outline)
        .child(words(format!("{count} marked"), body_style(), t.ink))
        .child(
            words(
                "X marks the row. The review shows each item before anything is sent.",
                body_style(),
                t.second,
            )
            .w(0.0)
            .grow(1.0)
            .min_w(0.0)
            .truncate(),
        )
        .child(
            pill(k, "Clear marks", Look::Quiet)
                .on_press(|s: &mut App| s.marked.clear())
                .build(k)
                .key("marks-clear"),
        )
        .child(
            pill(
                k,
                "Change marked",
                if s.can_write() {
                    Look::Primary
                } else {
                    Look::Outline
                },
            )
            .disabled(!s.can_write())
            .on_press(|s: &mut App| s.open_many())
            .build(k)
            .key("marks-change"),
        );
    Some(bar)
}
