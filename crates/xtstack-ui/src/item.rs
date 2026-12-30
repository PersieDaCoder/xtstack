use rune::{El, TextEdit, Tx, col, row};
use rune_kit::{Kit, TextArea, TextAreaMetrics, TextInput};
use xtstack_core::model::{HistoryEntry, ItemDetail, ItemLink, ItemRef, LinkTarget, Relation};
use xtstack_core::write::{ItemRel, LinkEdit};

use crate::app::{
    App, Body, Field, Mode, Pad, Pane, RELS, link_name, rel_name, repo_url, short_time, size_text,
};
use crate::panes;
use crate::parts::{
    Look, Picker, combo, dot, field, icon_pill, kind_chip, note, person_avatar, person_avatar_fit,
    picker, picture, pill, rule, section_title, status, words,
};
use crate::text;
use crate::theme::{
    body_medium_style, body_semibold_style, body_style, data_style, pr_route_narrow_style,
    pr_route_style, screen_title_narrow_style, screen_title_style, space, tone,
};
use crate::work::{blocks, facts, more_menu, pending, review_button};

fn nav(s: &App, k: &Kit, index: usize) -> El {
    let t = tone(k.dark);
    let item = &s.items[index];
    let mut bar = row()
        .key("item-nav")
        .w_full()
        .h(44.0)
        .px(space::XL)
        .gap(space::MD)
        .items_center();
    if !s.from_home {
        bar = bar.child(
            icon_pill(
                k,
                &crate::icons::BACK,
                "Back to list",
                "One step back (Esc)",
            )
            .key("item-back")
            .on_press(|s: &mut App, tx: &mut Tx| s.go_back(tx)),
        );
    }
    if let Some(from) = s
        .trail
        .last()
        .and_then(|key| s.index_of(key))
        .map(|i| &s.items[i])
    {
        bar = bar.child(
            icon_pill(
                k,
                &crate::icons::BACK,
                format!("Back to {}", from.id),
                format!("Back to the item you came from ({})", combo("[")),
            )
            .key("item-trail")
            .on_press(|s: &mut App| s.follow_back()),
        );
    }
    bar.child(
        words(
            format!("{} / {}", item.org, item.project),
            data_style(),
            t.second,
        )
        .truncate(),
    )
    .child(row().grow(1.0))
}

fn title_edit(s: &App, k: &Kit, wide: bool) -> El {
    let Some(draft) = &s.draft else { return col() };
    let edit = &draft.title;
    let mut large = k.clone();
    large.metrics.text_area = Some(TextAreaMetrics {
        style: if wide {
            screen_title_style()
        } else {
            screen_title_narrow_style()
        },
        padding: 0.0,
    });
    let input = TextArea::new(edit)
        .plain()
        .width(None)
        .auto_grow(1, 4)
        .label("Title")
        .placeholder("Enter a title")
        .on_edit_opt(|s: &mut App| s.draft.as_mut().map(|d| &mut d.title))
        .on_change(|s: &mut App, _| {
            if let Some(draft) = &mut s.draft
                && draft.title.text.contains('\n')
            {
                let line = draft.title.text.replace('\n', " ");
                draft.title.amend_text(line);
            }
        })
        .on_key_preview(|_: &mut App, ev, _: &mut Tx| ev.key == rune::Key::Enter && !ev.mods.cmd)
        .on_key(App::on_confirm_key)
        .build(&large)
        .key("edit-title");
    let shell = if edit.focused {
        field(k, true, input)
    } else {
        input
    };
    let mut out = col()
        .key("item-title")
        .w_full()
        .gap(space::XXS)
        .child(shell);
    if let Some(problem) = draft.problem_in(Field::Title, s.today) {
        out = out.child(words(problem, body_style(), tone(k.dark).danger));
    }
    out
}

/// The work-item route tag: Saira `#<id>` in the marker colour (amber on night, Brand Navy on
/// daylight). Pressing it copies the bare ID, as the old ID button did.
fn route_tag(s: &App, k: &Kit, index: usize, wide: bool) -> El {
    let t = tone(k.dark);
    let id = s.items[index].id;
    let style = if wide {
        pr_route_style()
    } else {
        pr_route_narrow_style()
    };
    row()
        .key("item-id")
        .h(if wide { 36.0 } else { 30.0 })
        .min_w(24.0)
        .items_center()
        .radius(2.0)
        .hover_fill(t.ink.alpha(0.06))
        .role("button")
        .label(format!("{id}, copy the ID"))
        .help("Copy the ID")
        .focusable(true)
        .on_press(|s: &mut App, tx: &mut Tx| s.copy_id(tx))
        .child(words(format!("#{id}"), style, t.marker))
}

fn heading(s: &App, k: &Kit, index: usize, wide: bool) -> El {
    let t = tone(k.dark);
    let item = &s.items[index];
    let ready = s.details.contains_key(&s.item_key(index))
        && !s.item_errors.contains_key(&s.item_key(index));
    let state = s
        .draft
        .as_ref()
        .map_or(item.state.as_str(), |d| d.state.as_str());
    let person = if item.assigned_to.is_empty() {
        "Nobody".to_owned()
    } else {
        item.assigned_to.clone()
    };
    let title = if item.title.is_empty() {
        "No title".to_owned()
    } else {
        item.title.clone()
    };
    let style = if wide {
        screen_title_style()
    } else {
        screen_title_narrow_style()
    };
    let shown = if s.can_write() && ready {
        title_edit(s, k, wide)
    } else {
        words(title, style, t.ink)
            .key("item-title")
            .role("heading")
            .wrap()
            .selectable(true)
    };
    let title_line = row()
        .w_full()
        .min_w(0.0)
        .gap(space::LG)
        .items_baseline()
        .child(route_tag(s, k, index, wide))
        .child(col().w(0.0).grow(1.0).min_w(0.0).child(shown));
    let mut line = row()
        .w_full()
        .min_w(0.0)
        .gap(space::MD)
        .items_center()
        .child(kind_chip(k, item.kind.clone()))
        .child(status(k, state))
        .child(person_avatar(s, k, &person, body_style(), t.second, 24.0))
        .child(row().grow(1.0));
    if ready && !item.changed.is_empty() {
        line = line.child(
            words(
                format!(
                    "Changed {} \u{00B7} rev {}",
                    short_time(&item.changed),
                    item.rev
                ),
                data_style(),
                t.second,
            )
            .truncate(),
        );
    }
    col()
        .key("item-heading")
        .w_full()
        .px(space::XL)
        .pt(space::XXS)
        .pb(space::LG)
        .gap(space::MD)
        .child(title_line)
        .child(line)
}

/// A section head: Saira uppercase ink with an optional mono count beside it.
fn section(k: &Kit, title: &str, count: Option<String>, key: &'static str) -> El {
    let t = tone(k.dark);
    let mut head = row()
        .w_full()
        .min_h(30.0)
        .gap(space::MD)
        .items_center()
        .child(section_title(title, t.ink));
    if let Some(count) = count {
        head = head.child(words(count, data_style(), t.second));
    }
    col().key(key).w_full().gap(space::MD).child(head)
}

/// Stacks the reading sections the way the survey sheet rules its sections. A body section
/// (description, acceptance criteria, repro) already closes on the hairline under its field or
/// prose, so it only takes the gap; a list section (comments, files, history) opens under its own
/// rule. `ruled` says whether a hairline sits above the section.
fn stacked(k: &Kit, sections: Vec<(bool, El)>) -> El {
    let mut out = col().w_full();
    for (i, (ruled, section)) in sections.into_iter().enumerate() {
        if i > 0 {
            out = if ruled {
                out.child(col().w_full().pt(space::XL).pb(space::XL).child(rule(k)))
            } else {
                out.child(col().w_full().pt(space::XL))
            };
        }
        out = out.child(section);
    }
    out
}

fn change_line(field: &str, old: &str, new: &str) -> String {
    let day = |text: &str| {
        if field.ends_with("date") {
            text.get(..10).unwrap_or(text).to_owned()
        } else {
            text.to_owned()
        }
    };
    match (old.is_empty(), new.is_empty()) {
        (true, true) => format!("{field} changed"),
        (true, false) => format!("{field}: {}", day(new)),
        (false, true) => format!("{field}: {} removed", day(old)),
        (false, false) => format!("{field}: {} \u{2192} {}", day(old), day(new)),
    }
}

fn history(s: &App, k: &Kit, entries: &[HistoryEntry]) -> El {
    let t = tone(k.dark);
    let mut out = section(k, "History", None, "item-history");
    if entries.is_empty() {
        return out.child(note(k, "No history."));
    }
    let who = body_semibold_style();
    for entry in entries {
        let changes = entry
            .changes
            .iter()
            .map(|c| words(change_line(&c.field, &c.old, &c.new), body_style(), t.ink).wrap());
        out = out.child(
            row()
                .w_full()
                .gap(space::LG)
                .pt(space::DENSE)
                .pb(space::CARD)
                .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
                .child(
                    col()
                        .w(196.0)
                        .gap(space::XS)
                        .child(person_avatar_fit(s, k, &entry.author, who, t.ink, 24.0))
                        .child(words(short_time(&entry.when), data_style(), t.second)),
                )
                .child(
                    col()
                        .w(0.0)
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(space::XS)
                        .children(changes),
                ),
        );
    }
    out
}

fn reading(s: &App, k: &Kit, index: usize, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let item = &s.items[index];
    let key = s.item_key(index);
    let detail = s.details.get(&key);
    let loading = s.item_loading.contains(&key);
    let error = s.item_errors.get(&key);
    let mut page = col().w_full();
    if detail.is_none() || (error.is_some() && s.can_write()) {
        if let Some(error) = error {
            page = page.child(
                col()
                    .key("item-error")
                    .w_full()
                    .gap(space::MD)
                    .items_start()
                    .child(
                        words(error.clone(), body_style(), t.danger)
                            .wrap()
                            .selectable(true),
                    )
                    .child(
                        pill(k, "Try again", Look::Outline)
                            .on_press(move |s: &mut App| s.load_item(index))
                            .build(k)
                            .key("item-retry"),
                    ),
            );
        }
        if loading {
            return page.child(note(k, "Reading the work item.").key("item-reading"));
        }
        if error.is_some() {
            page = page.child(note(k, "Only the list row is shown. The description, fields, comments, links and history stay hidden until the work item can be read.").key("item-error-note"));
            if !s.can_write() {
                let sections = vec![
                    (
                        false,
                        text::body(
                            s,
                            k,
                            Body::Description,
                            "description",
                            &item.description_html,
                            40,
                            layer,
                        ),
                    ),
                    (
                        false,
                        text::body(
                            s,
                            k,
                            Body::Criteria,
                            "criteria",
                            &item.acceptance_html,
                            40,
                            layer,
                        ),
                    ),
                ];
                return page
                    .child(col().w_full().pt(space::XL))
                    .child(stacked(k, sections));
            }
            return page;
        }
        if item.rev == 0 {
            return page.child(col());
        }
    }
    let mut sections = Vec::new();
    if let Some(repro) = s.draft.as_ref().and_then(|d| d.repro.as_ref()) {
        sections.push((
            false,
            text::body(s, k, Body::Repro, "repro", repro.source(), 40, layer),
        ));
    }
    sections.push((
        false,
        text::body(
            s,
            k,
            Body::Description,
            "description",
            &item.description_html,
            40,
            layer,
        ),
    ));
    sections.push((
        false,
        text::body(
            s,
            k,
            Body::Criteria,
            "criteria",
            &item.acceptance_html,
            40,
            layer,
        ),
    ));
    if let Some(detail) = detail {
        let ruled = !detail.errors.is_empty();
        for (i, error) in detail.errors.iter().enumerate() {
            sections.push((
                true,
                words(error.clone(), body_style(), t.danger)
                    .key(format!("item-part-error-{i}"))
                    .wrap(),
            ));
        }
        // Every body section closes on its own rule (the field underline or the hairline under
        // reading prose), so comments sit right under that line instead of opening a second one.
        sections.push((ruled, comments(s, k, detail, layer)));
        sections.push((true, files(s, k, index)));
        sections.push((true, history(s, k, &detail.history)));
    }
    page.child(stacked(k, sections))
}

/// A quiet text action in a row: Host Grotesk, sentence case, a soft tint on hover.
fn small(
    k: &Kit,
    name: &str,
    key: String,
    spoken: String,
    act: impl Fn(&mut App, &mut Tx) + 'static,
) -> El {
    let t = tone(k.dark);
    row()
        .key(key)
        .h(24.0)
        .px(space::SM)
        .items_center()
        .radius(2.0)
        .hover_fill(t.ink.alpha(0.06))
        .role("button")
        .label(spoken)
        .focusable(true)
        .on_press(act)
        .child(words(name.to_owned(), body_medium_style(), t.second))
}

fn comments(s: &App, k: &Kit, detail: &ItemDetail, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let form = s.selected_index().and_then(|i| s.form_of(i));
    let count = form.map_or(detail.comments.len(), |f| f.comments.len());
    let total = count;
    let mut out = section(k, "Comments", Some(count.to_string()), "item-comments");
    let blank = TextEdit::new("");
    let talk = s.talk();
    if s.can_write() {
        let edit = talk.map_or(&blank, |t| &t.text);
        let pad = text::pad(
            s,
            k,
            Pad::Comment,
            Pad::Comment.tag(),
            "New comment",
            "Write a comment. Paste a screenshot here.",
            edit,
            (2, 14),
            layer,
        );
        let add = pill(k, "Add comment", Look::Quiet)
            .disabled(!s.may_comment())
            .on_press(|s: &mut App| s.plan_comment())
            .build(k)
            .key("comment-add");
        out = out.child(pad).child(
            row()
                .w_full()
                .items_center()
                .child(row().grow(1.0))
                .child(add),
        );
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
        let mut body = col()
            .key(format!("comment-{i}"))
            .w_full()
            .pt(space::DENSE)
            .pb(space::CARD)
            .gap(space::SM);
        // The last row closes on the section hairline above the next section (or the view's end),
        // so the list and the section rule never double up.
        if !last {
            body = body.border_sides([0.0, 0.0, 1.0, 0.0], t.hairline);
        }
        body.child(head)
    };
    let Some(form) = form else {
        return out.children(detail.comments.iter().enumerate().map(|(i, c)| {
            shell(i, i + 1 == total, &c.author, &c.when, None).child(blocks(s, k, &c.body))
        }));
    };
    for (i, comment) in form.comments.iter().enumerate() {
        let open = talk
            .and_then(|t| t.edit.as_ref())
            .filter(|e| e.0 == comment.id);
        if let Some((_, _, edit)) = open {
            let pad = text::pad(
                s,
                k,
                Pad::OldComment,
                Pad::OldComment.tag(),
                "Comment",
                "",
                edit,
                (2, 14),
                layer,
            );
            let cancel = pill(k, "Cancel", Look::Quiet)
                .on_press(|s: &mut App| {
                    if let Some(talk) = s.talk_mut() {
                        talk.edit = None
                    }
                })
                .build(k)
                .key("comment-cancel");
            let blank = xtstack_core::html::is_blank(&crate::rich::export(edit));
            // A blank save is disabled and falls back to a quiet text action instead of a faded
            // filled pill; once there is text to save it is the one primary in the comment block.
            let save = if blank {
                pill(k, "Save comment", Look::Quiet)
                    .disabled(true)
                    .on_press(|s: &mut App| s.plan_edit_comment())
                    .build(k)
                    .key("comment-save")
            } else {
                pill(k, "Save comment", Look::Primary)
                    .on_press(|s: &mut App| s.plan_edit_comment())
                    .build(k)
                    .key("comment-save")
            };
            let buttons = row()
                .w_full()
                .gap(space::MD)
                .items_center()
                .children(blank.then(|| {
                    words("Write a comment before saving.", body_style(), t.second)
                        .key("comment-edit-problem")
                }))
                .child(row().grow(1.0))
                .child(cancel)
                .child(save);
            out = out.child(
                shell(i, i + 1 == total, &comment.author.name, &comment.when, None)
                    .child(pad)
                    .child(buttons),
            );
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
        out = out.child(
            shell(
                i,
                i + 1 == total,
                &comment.author.name,
                &comment.when,
                buttons,
            )
            .child(blocks(s, k, &comment.html)),
        );
    }
    out
}

fn files(s: &App, k: &Kit, index: usize) -> El {
    let t = tone(k.dark);
    let Some(form) = s.form_of(index) else {
        return col();
    };
    if form.files.is_empty() {
        let mut line = row()
            .key("item-files")
            .w_full()
            .min_h(28.0)
            .gap(space::MD)
            .flex_wrap()
            .items_center()
            .child(section_title("Files", t.ink))
            .child(words("0", data_style(), t.second))
            .child(note(k, "No files."))
            .child(row().grow(1.0));
        if s.can_write() {
            let paste = pill(k, "Paste a screenshot", Look::Quiet)
                .on_press(|s: &mut App, tx: &mut Tx| s.paste_file(tx))
                .build(k)
                .key("file-paste");
            let attach = pill(k, "Attach files", Look::Quiet)
                .on_press(|s: &mut App, tx: &mut Tx| s.choose_files(tx))
                .build(k)
                .key("file-attach");
            line = line.child(attach).child(paste);
        }
        return line.on_drop_files(|s: &mut App, paths, _| s.attach_paths(paths));
    }
    let mut out = section(k, "Files", Some(form.files.len().to_string()), "item-files");
    for (i, file) in form.files.iter().enumerate() {
        let gone = s.is_removing(&file.url);
        let (url, name, open) = (file.url.clone(), file.name.clone(), file.url.clone());
        let mut line = row()
            .w_full()
            .min_h(28.0)
            .gap(space::MD)
            .items_center()
            .child(
                col().w(0.0).grow(1.0).min_w(0.0).child(
                    words(
                        file.name.clone(),
                        body_style(),
                        if gone { t.second } else { t.ink },
                    )
                    .truncate(),
                ),
            )
            .child(words(
                if gone {
                    "Will be removed".to_owned()
                } else {
                    size_text(file.size)
                },
                data_style(),
                t.second,
            ))
            .child(small(
                k,
                "Open",
                format!("file-open-{i}"),
                format!("Open {}", file.name),
                move |s, tx| browse(s, tx, &open),
            ))
            .child(small(
                k,
                "Save",
                format!("file-save-{i}"),
                format!("Save {}", file.name),
                move |s, tx| s.save_file(&url, &name, tx),
            ));
        if s.can_write() {
            let url = file.url.clone();
            line = line.child(small(
                k,
                if gone { "Keep" } else { "Remove" },
                format!("file-remove-{i}"),
                format!("{} {}", if gone { "Keep" } else { "Remove" }, file.name),
                move |s, _| s.flip_link("AttachedFile", &url),
            ));
        }
        out = out.child(
            col()
                .key(format!("file-{i}"))
                .w_full()
                .gap(space::SM)
                .pb(space::DENSE)
                .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
                .child(line)
                .children(
                    s.picture(&file.url)
                        .map(|p| picture(p, 320.0, 200.0, &file.name)),
                ),
        );
    }
    if !s.can_write() {
        return out;
    }
    let paste = pill(k, "Paste a screenshot", Look::Quiet)
        .on_press(|s: &mut App, tx: &mut Tx| s.paste_file(tx))
        .build(k)
        .key("file-paste");
    let attach = pill(k, "Attach files", Look::Quiet)
        .on_press(|s: &mut App, tx: &mut Tx| s.choose_files(tx))
        .build(k)
        .key("file-attach");
    out.child(
        row()
            .w_full()
            .gap(space::XS)
            .items_center()
            .child(attach)
            .child(paste),
    )
    .child(note(k, "You can also drop files here."))
    .on_drop_files(|s: &mut App, paths, _| s.attach_paths(paths))
}

fn reference(k: &Kit, key: String, target: &ItemRef, relation: Option<&str>) -> El {
    let t = tone(k.dark);
    let title = if target.title.is_empty() {
        "Open to read".to_owned()
    } else {
        target.title.clone()
    };
    let kind = if target.kind.is_empty() {
        "Work item"
    } else {
        &target.kind
    };
    let about = match relation {
        Some(relation) => format!("{relation} \u{00B7} {kind} {}", target.id),
        None => format!("{kind} {}", target.id),
    };
    let mut second = row()
        .w_full()
        .gap(space::MD)
        .items_center()
        .child(words(about.clone(), body_style(), t.second))
        .child(row().grow(1.0));
    if !target.state.is_empty() {
        second = second.child(status(k, &target.state));
    }
    let wanted = target.clone();
    pressable(k, key, format!("{title} {about} {}", target.state))
        .on_press(move |s: &mut App| s.follow(&wanted))
        .child(words(title, body_style(), t.ink).wrap())
        .child(second)
}

/// A flat hairline row in the sidebar: no box, no rounded card; hover tints the row.
fn pressable(k: &Kit, key: String, name: String) -> El {
    let t = tone(k.dark);
    col()
        .key(key)
        .w_full()
        .py(space::DENSE)
        .gap(space::XS)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
        .hover_fill(t.ink.alpha(0.05))
        .role("button")
        .label(name.trim().to_owned())
        .focusable(true)
}

pub fn browse(s: &mut App, tx: &mut Tx, url: &str) {
    if s.mode == Mode::Demo {
        s.notice = Some("DEMO: this link is not in Azure DevOps, so no page opened.".into());
    } else if tx.open_url(url).is_err() {
        s.notice = Some("The browser did not open.".into());
    }
}

fn link(s: &App, k: &Kit, i: usize, org: &str, link: &ItemLink) -> El {
    let t = tone(k.dark);
    let key = format!("link-{i}");
    let two_lines = |shell: El, title: String| {
        shell
            .child(words(title, body_style(), t.ink).wrap())
            .child(words(link.relation.clone(), body_style(), t.second))
    };
    let plain = || {
        col()
            .key(key.clone())
            .w_full()
            .py(space::DENSE)
            .gap(space::XS)
            .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
    };
    match &link.target {
        LinkTarget::Item(target) => reference(k, key, target, Some(&link.relation)),
        LinkTarget::PullRequest { project, repo, id } => {
            let known = s
                .known_pr(org, *id)
                .map(|at| (s.pr_key(at), s.prs[at].title.clone()));
            let title = known.as_ref().map_or_else(
                || format!("Pull request {id}"),
                |(_, title)| format!("{id} {title}"),
            );
            let (open, url) = (
                known.map(|(key, _)| key),
                repo_url(org, project, repo, &format!("pullrequest/{id}")),
            );
            let shell = pressable(k, key, format!("{title} {}", link.relation)).on_press(
                move |s: &mut App, tx: &mut Tx| match &open {
                    Some(key) => s.open_pr_key(key),
                    None => browse(s, tx, &url),
                },
            );
            two_lines(shell, title)
        }
        LinkTarget::Commit { project, repo, sha } => {
            let title = format!("Commit {}", sha.get(..8).unwrap_or(sha));
            let url = repo_url(
                org,
                project,
                repo,
                &format!(
                    "commit/{}",
                    sha.chars()
                        .filter(char::is_ascii_hexdigit)
                        .collect::<String>()
                ),
            );
            two_lines(
                pressable(k, key, format!("{title} {}", link.relation))
                    .on_press(move |s: &mut App, tx: &mut Tx| browse(s, tx, &url)),
                title,
            )
        }
        LinkTarget::Branch(name)
        | LinkTarget::File(name)
        | LinkTarget::Address(name)
        | LinkTarget::Other(name) => plain()
            .child(
                words(name.clone(), body_style(), t.ink)
                    .wrap_anywhere()
                    .selectable(true),
            )
            .child(words(link.relation.clone(), body_style(), t.second)),
    }
}

fn removable(
    s: &App,
    k: &Kit,
    key: String,
    shown: El,
    relation: Option<&Relation>,
    name: &str,
) -> El {
    let Some(relation) = relation.filter(|_| s.can_write()) else {
        return shown;
    };
    let gone = s.is_removing(&relation.url);
    let (rel, url) = (relation.rel.clone(), relation.url.clone());
    let word = if gone { "Keep" } else { "Remove" };
    let button = small(
        k,
        word,
        format!("{key}-remove"),
        format!("{word} the link to {name}"),
        move |s, _| s.flip_link(&rel, &url),
    );
    col()
        .key(format!("{key}-line"))
        .w_full()
        .pb(space::SM)
        .child(shown)
        .child(
            row()
                .w_full()
                .items_center()
                .children(gone.then(|| words("Will be removed", body_style(), tone(k.dark).danger)))
                .child(row().grow(1.0))
                .child(button),
        )
}

fn new_links(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let mut out = col().w_full().gap(space::MD);
    let added = s
        .draft
        .iter()
        .flat_map(|d| d.links.iter())
        .filter(|l| !matches!(l, LinkEdit::Remove { .. }));
    for (i, link) in added.enumerate() {
        let (name, gone) = (link_name(link), link.clone());
        let undo = small(
            k,
            "Undo",
            format!("new-link-{i}-undo"),
            format!("Undo {name}"),
            move |s, _| {
                if let Some(draft) = &mut s.draft {
                    draft.links.retain(|l| *l != gone)
                }
            },
        );
        out = out.child(
            row()
                .key(format!("new-link-{i}"))
                .w_full()
                .gap(space::MD)
                .items_center()
                .child(dot(t.marker))
                .child(
                    col()
                        .w(0.0)
                        .grow(1.0)
                        .min_w(0.0)
                        .child(words(name, body_style(), t.ink).wrap_anywhere()),
                )
                .child(undo),
        );
    }
    let Some(linker) = &s.linker else {
        return out.child(
            row().child(
                pill(k, "Add link", Look::Quiet)
                    .on_press(|s: &mut App, tx: &mut Tx| s.start_link(ItemRel::Related, tx))
                    .build(k)
                    .key("link-add"),
            ),
        );
    };
    let options = RELS
        .iter()
        .enumerate()
        .map(|(i, r)| (rel_name(*r).to_owned(), i == linker.rel))
        .collect();
    let choose = |s: &mut App, i: usize| {
        if let Some(linker) = &mut s.linker {
            linker.rel = i;
        }
    };
    let rel = picker(
        s,
        k,
        Picker {
            key: "link-rel",
            name: "Link type",
            caption: rel_name(RELS[linker.rel]).into(),
            options,
            choose,
        },
        layer,
    );
    let input = TextInput::new(&linker.text)
        .plain()
        .width(None)
        .label("ID or address")
        .placeholder("ID, item or PR address, web address")
        .on_edit_opt(|s: &mut App| s.linker.as_mut().map(|l| &mut l.text))
        .on_key(|s: &mut App, ev, tx: &mut Tx| match ev.key {
            rune::Key::Enter if !ev.mods.cmd => {
                s.add_link();
                true
            }
            rune::Key::Escape => {
                s.linker = None;
                true
            }
            _ => s.on_confirm_key(ev, tx),
        })
        .build(k)
        .key("link-text");
    let cancel = pill(k, "Cancel", Look::Quiet)
        .on_press(|s: &mut App| s.linker = None)
        .build(k)
        .key("link-cancel");
    let add = pill(k, "Add", Look::Outline)
        .on_press(|s: &mut App| s.add_link())
        .build(k)
        .key("link-ok");
    out.child(row().w_full().child(rel))
        .child(field(k, linker.text.focused, input))
        .child(
            row()
                .w_full()
                .gap(space::MD)
                .child(row().grow(1.0))
                .child(cancel)
                .child(add),
        )
}

fn family(s: &App, k: &Kit, index: usize, layer: &mut Vec<El>) -> El {
    let out = col().w_full().gap(space::XL);
    let key = s.item_key(index);
    let Some(detail) = s.details.get(&key) else {
        return if s.item_loading.contains(&key) {
            out.child(note(k, "Reading children and links."))
        } else {
            out
        };
    };
    let left: f64 = detail
        .children
        .iter()
        .filter_map(|c| c.remaining)
        .map(|h| h.get())
        .sum();
    let mut count = detail.children.len().to_string();
    if detail.children.iter().any(|c| c.remaining.is_some()) {
        count = format!("{count} \u{00B7} {left} h remaining");
    }
    let mut children = section(k, "Children", Some(count), "item-children");
    if detail.children.is_empty() {
        children = children.child(note(k, "No children."));
    }
    for (i, target) in detail.children.iter().enumerate() {
        children = children.child(reference(k, format!("child-{i}"), target, None));
    }
    let mut links = section(
        k,
        "Links",
        Some(detail.links.len().to_string()),
        "item-links",
    );
    if detail.links.is_empty() {
        links = links.child(note(k, "No links."));
    }
    for (i, entry) in detail.links.iter().enumerate() {
        let shown = link(s, k, i, &detail.item.org, entry);
        links = links.child(removable(
            s,
            k,
            format!("link-{i}"),
            shown,
            s.relation_for(entry),
            &entry.relation,
        ));
    }
    if s.can_write() {
        links = links.child(new_links(s, k, layer));
        if s.items[index].kind != "Task" {
            let split = pill(k, "Break down", Look::Quiet)
                .help("Write several tasks for this item")
                .on_press(|s: &mut App, tx: &mut Tx| s.open_split(tx))
                .build(k)
                .key("break-down");
            let add = pill(k, "Add task", Look::Quiet)
                .on_press(|s: &mut App, tx: &mut Tx| s.add_task_here(tx))
                .build(k)
                .key("child-add");
            children = children.child(
                row()
                    .w_full()
                    .gap(space::XS)
                    .items_center()
                    .child(add)
                    .child(split),
            );
        }
    }
    out.child(children).child(rule(k)).child(links)
}

pub fn view(s: &App, k: &Kit, window: f32, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let page = col().key("item").w_full().grow(1.0).min_h(0.0);
    let Some(index) = s.selected_index() else {
        return page;
    };
    let id = s.item_key(index);
    let wide = window >= 1300.0;
    let pane = |key: String, name: &'static str| {
        col()
            .key(key)
            .h_full()
            .min_h(0.0)
            .scroll(rune::ScrollSpec {
                stick_bottom: false,
            })
            .role("region")
            .label(name)
            .px(space::XL)
            .py(space::XL)
    };
    let main = pane(
        format!("item-main-{id}"),
        "Description, comments and history",
    )
    .child(reading(s, k, index, layer));
    let ready = s.details.contains_key(&id) && !s.item_errors.contains_key(&id);
    let side = pane(
        format!("item-side-{id}"),
        "Fields, parent, children and links",
    )
    .gap(space::XL)
    .fill(t.panel)
    .child(if ready {
        col()
            .w_full()
            .gap(space::XL)
            .child(facts(s, k, index, false, layer))
            .child(rule(k))
            .child(family(s, k, index, layer))
    } else {
        col().w_full().gap(space::MD).child(
            note(
                k,
                "Fields, parent, children and links stay hidden until the work item can be read.",
            )
            .key("item-unready-side"),
        )
    });
    let foot = row()
        .key("item-foot")
        .w_full()
        .h(48.0)
        .px(space::XL)
        .gap(space::MD)
        .items_center()
        .fill(t.panel)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.hairline)
        .child(pending(s, k))
        .child(row().grow(1.0))
        .child(crate::account_button(s, k))
        .child(more_menu(s, k, false, layer))
        .child(review_button(s, k));
    let head = col()
        .key("screen-head")
        .w_full()
        .child(nav(s, k, index))
        .child(heading(s, k, index, wide));
    page.child(head)
        .child(rule(k))
        .child(panes::split(
            s,
            k,
            Pane::Side,
            window,
            window - s.rail_w(),
            main,
            side,
        ))
        .child(foot)
}
