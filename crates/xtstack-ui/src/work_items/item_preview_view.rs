use rune::{El, TextEdit, Tx, col, el, row};
use rune_kit::{Kit, Menu, MenuItem, TextArea, TextAreaMetrics, TextInput};
use xtstack_core::connectors::provider::{Provider, revision};
use xtstack_core::connectors::provider::{item_name, org_name};
use xtstack_core::model::ItemRef;

use crate::app::{App, Screen};
use crate::shell::sync_view::empty;
use crate::widgets::controls::{
    Look, boxed, chevron, copy_key, dot, field, kind_chip, note, person_avatar_fit, pill, rule, section_title, status, value, words,
};
use crate::widgets::html_blocks::Block;
use crate::widgets::theme::{corner, space, tone};
use crate::widgets::type_styles::{body_long_style, body_style, data_style, item_title_style};
use crate::widgets::{html_blocks, prose_editor};
use crate::work_items::field_picker_state::{Extra, Slot};
use crate::work_items::field_picker_view::{chooser, tags};
use crate::work_items::item_draft_state::{Body, Field};
use crate::work_items::work_filter_view::{fact_row, quiet_action};

pub fn blocks(s: &App, k: &Kit, source: &str) -> El {
    let t = tone(k.dark);
    let mut out = col().w_full().gap(space::LG);
    for block in html_blocks::blocks(source) {
        out = out.child(match block {
            Block::Heading(content) => section_title(content, t.ink).wrap().selectable(true),
            Block::Paragraph(content) => words(content, body_long_style(), t.ink).wrap().selectable(true),
            Block::Bullet(content) => row()
                .w_full()
                .gap(space::MD)
                .child(row().h(22.0).items_center().child(el().size(4.0, 4.0).radius(corner::PILL).fill(t.second)))
                .child(col().grow(1.0).min_w(0.0).child(words(content, body_long_style(), t.ink).wrap().selectable(true))),
            Block::Image(src, alt) => match s.picture(&src) {
                Some(image) => crate::widgets::controls::picture(image, 640.0, 420.0, &alt),
                None => note(k, format!("Picture{}{alt}", if alt.is_empty() { "" } else { ": " })),
            },
            Block::Row(cells) => {
                let mut line = row().w_full().border_sides([0.0, 0.0, 1.0, 0.0], t.hairline).py(space::SM).gap(space::LG);
                for cell in cells {
                    line = line.child(col().w(0.0).grow(1.0).min_w(0.0).child(words(cell, body_style(), t.ink).wrap()));
                }
                line
            }
        });
    }
    out
}

pub(crate) fn line(s: &App, k: &Kit, name: &'static str, key: &'static str, which: Field) -> El {
    let Some(draft) = &s.draft else { return col() };
    let edit = draft.field(which);
    if !s.can_write() {
        let shown = if edit.text.is_empty() { "Not set".to_owned() } else { edit.text.clone() };
        return fact_row(k, name, value(shown, body_style(), tone(k.dark).ink));
    }
    let problem = draft.problem_in(which, s.today);
    let hint = s
        .suggested_remaining()
        .filter(|_| which == Field::Remaining)
        .map_or("Not set".to_owned(), |hours| format!("{hours}: Tab uses the estimate"));
    let input = TextInput::new(edit)
        .plain()
        .width(None)
        .label(name)
        .placeholder(hint)
        .invalid(problem.is_some())
        .select_all_on_focus(which != Field::Title)
        .on_edit_opt(move |s: &mut App| s.draft.as_mut().map(|d| d.field_mut(which)))
        .on_blur(move |s: &mut App, _: &mut Tx| s.settle_field(which))
        .on_key_preview(move |s: &mut App, ev, _: &mut Tx| {
            if which == Field::Remaining && ev.key == rune::Key::Tab && !ev.mods.shift {
                s.take_estimate();
            }
            false
        })
        .on_key(App::on_confirm_key)
        .build(k)
        .key(key);
    let mut control = col().w_full().gap(space::XXS).child(field(k, edit.focused, input));
    if let Some(problem) = problem {
        control = control.child(
            col()
                .w_full()
                .px(space::MD)
                .child(words(problem, body_style(), tone(k.dark).danger).key(format!("{key}-problem")).w_full().wrap()),
        );
    }
    fact_row(k, name, control)
}

fn state_menu(s: &App, k: &Kit, index: usize, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let Some(draft) = &s.draft else { return col() };
    if !s.can_write() {
        return row().px(space::MD).child(status(k, &draft.state));
    }
    let open = s.open_menu == Some("state");
    let trigger = boxed(k, open, row())
        .key("state-menu")
        .w_full()
        .h(30.0)
        .px(space::MD)
        .gap(space::SM)
        .items_center()
        .hover_fill(t.ink.alpha(0.06))
        .role("button")
        .label(format!("State: {}", draft.state))
        .focusable(true)
        .expanded(open)
        .on_press(move |s: &mut App| {
            s.open_menu = if s.open_menu == Some("state") { None } else { Some("state") };
            s.need_item_choices(index);
        })
        .child(status(k, &draft.state))
        .child(row().grow(1.0))
        .child(chevron(t.second));
    let mut menu = Menu::new("state-choices").trigger(trigger).open(open).on_close(|s: &mut App| s.open_menu = None);
    if open {
        for name in s.next_states(index) {
            let wanted = name.clone();
            menu = menu.item(MenuItem::new(&name).key(format!("state-{name}")).checked(draft.state == name).on_select_tx(
                move |s: &mut App, _: &mut Tx| {
                    if let Some(draft) = &mut s.draft {
                        draft.state.clone_from(&wanted);
                    }
                    s.open_menu = None;
                },
            ));
        }
        if !s.knows_states(index) {
            menu = menu.item(
                MenuItem::new(if s.states_problem(index).is_some() {
                    "The states were not read. Open this menu again."
                } else {
                    "Reading the allowed states"
                })
                .key("state-wait")
                .disabled(true),
            );
        }
    }
    let menu = menu.build(k, layer);
    match s.states_problem(index) {
        Some(problem) if !s.knows_states(index) => {
            col().w_full().gap(space::XXS).child(menu).child(words(problem.clone(), body_style(), t.danger).key("states-problem").wrap())
        }
        _ => menu,
    }
}

pub fn id_button(s: &App, k: &Kit, index: usize, key: &'static str) -> El {
    let t = tone(k.dark);
    let id = s.items[index].id.to_string();
    row()
        .key(key)
        .h(24.0)
        .min_w(24.0)
        .items_center()
        .radius(corner::PILL)
        .hover_fill(t.ink.alpha(0.06))
        .role("button")
        .label(format!("{id}, copy the ID"))
        .help("Copy the ID")
        .focusable(true)
        .on_press(|s: &mut App, tx: &mut Tx| s.copy_id(tx))
        .child(words(id, data_style(), t.ink))
}

fn extra(s: &App, k: &Kit, at: usize, extra: &Extra, layer: &mut Vec<El>) -> El {
    if !s.can_write() {
        return fact_row(
            k,
            extra.name.clone(),
            value(if extra.value.is_empty() { "Not set".to_owned() } else { extra.value.clone() }, body_style(), tone(k.dark).ink),
        );
    }
    if !extra.allowed.is_empty() {
        return fact_row(k, extra.name.clone(), chooser(s, k, Slot::Extra(at), layer));
    }
    let blank = TextEdit::new(extra.value.clone());
    let edit = s.draft.as_ref().and_then(|d| d.lines.get(&extra.field)).map_or(&blank, |l| &l.edit);
    let input = TextInput::new(edit)
        .plain()
        .width(None)
        .label(extra.name.clone())
        .placeholder("Not set")
        .on_edit_opt(move |s: &mut App| s.extra_edit(at))
        .on_key(App::on_confirm_key)
        .build(k)
        .key(format!("extra-{at}"));
    fact_row(k, extra.name.clone(), col().w_full().child(field(k, edit.focused, input)))
}

fn parent_fact(s: &App, k: &Kit, index: usize, layer: &mut Vec<El>, preview: bool) -> Option<El> {
    let t = tone(k.dark);
    let key = s.item_key(index);
    let target = s.details.get(&key).and_then(|d| d.parent.clone());
    let open = |target: &ItemRef, label: String| {
        let target = target.clone();
        pill(k, "Open", Look::Quiet)
            .help(format!("Open parent {label}"))
            .on_press(move |s: &mut App, _: &mut rune::Tx| s.follow(&target))
            .build(k)
            .key("parent")
    };
    if s.can_write() {
        let mut control =
            row().w_full().gap(space::MD).items_center().child(col().w(0.0).grow(1.0).min_w(0.0).child(chooser(s, k, Slot::Parent, layer)));
        if !preview && let Some(target) = target {
            control = control.child(open(&target, format!("{} {}", item_name(&target.org, target.id), target.title)));
        }
        Some(fact_row(k, "Parent", control))
    } else {
        let label = target.as_ref().map_or_else(|| "No parent".to_owned(), |p| format!("{} {}", item_name(&p.org, p.id), p.title));
        let mut control = row().w_full().gap(space::MD).items_center().child(col().w(0.0).grow(1.0).min_w(0.0).child(value(
            label.clone(),
            body_style(),
            t.ink,
        )));
        if !preview && let Some(target) = target {
            control = control.child(open(&target, label));
        }
        Some(fact_row(k, "Parent", control))
    }
}

fn more_facts(s: &App, k: &Kit, index: usize, facts: El, layer: &mut Vec<El>, preview: bool) -> El {
    let t = tone(k.dark);
    let item = &s.items[index];
    let mut facts = facts;
    // Only Azure DevOps has areas.
    let areas = Provider::of(&item.org) == Provider::AzureDevOps;
    if s.can_write() {
        let have = s.draft.as_ref().map(|d| d.tags.clone()).unwrap_or_default();
        facts = facts.child(fact_row(k, "Priority", chooser(s, k, Slot::Priority, layer)));
        if areas {
            facts = facts.child(fact_row(k, "Area", chooser(s, k, Slot::Area, layer)));
        }
        if let Some(parent) = parent_fact(s, k, index, layer, preview) {
            facts = facts.child(parent);
        }
        facts = facts.child(fact_row(k, "Tags", tags(s, k, Slot::Tag, &have, layer)));
    } else {
        let or = |text: String| {
            if text.is_empty() { "Not set".to_owned() } else { text }
        };
        facts =
            facts.child(fact_row(k, "Priority", value(or(item.priority.map(|p| p.to_string()).unwrap_or_default()), body_style(), t.ink)));
        if areas {
            facts = facts.child(fact_row(k, "Area", value(item.area.clone(), body_style(), t.ink)));
        }
        if let Some(parent) = parent_fact(s, k, index, layer, preview) {
            facts = facts.child(parent);
        }
        facts = facts.child(fact_row(k, "Tags", value(or(item.tags.clone()), body_style(), t.ink)));
    }
    for (at, one) in s.extras(index).iter().enumerate() {
        facts = facts.child(extra(s, k, at, one, layer));
    }
    facts
}

pub fn facts(s: &App, k: &Kit, index: usize, preview: bool, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let item = &s.items[index];
    let children = s.child_count(index).map_or("Not loaded".to_owned(), |n| n.to_string());
    let person = if item.assigned_to.is_empty() { "Nobody".to_owned() } else { item.assigned_to.clone() };
    let mut facts = col().w_full();
    facts = facts.child(fact_row(k, "State", state_menu(s, k, index, layer)));
    facts = if s.can_write() {
        facts.child(fact_row(k, "Assignee", chooser(s, k, Slot::Assignee, layer))).child(fact_row(
            k,
            "Sprint",
            chooser(s, k, Slot::Sprint, layer),
        ))
    } else {
        facts
            .child(fact_row(
                k,
                "Assignee",
                row().w_full().min_w(0.0).px(space::MD).child(person_avatar_fit(s, k, &person, body_style(), t.ink, 24.0)),
            ))
            .child(fact_row(k, "Sprint", value(item.iteration.clone(), body_style(), t.ink)))
    };
    if Provider::of(&item.org).abilities().plan {
        facts = facts
            .child(line(s, k, "Remaining", "edit-remaining", Field::Remaining))
            .child(line(s, k, "Estimate", "edit-estimate", Field::Estimate))
            .child(line(s, k, "Start date", "edit-start", Field::Start))
            .child(line(s, k, "Finish date", "edit-finish", Field::Finish));
    }
    if !preview {
        return more_facts(s, k, index, facts, layer, preview);
    }
    facts.child(fact_row(k, "Children", value(children, body_style(), t.ink)))
}

pub fn pending(s: &App, k: &Kit) -> El {
    let t = tone(k.dark);
    let pending = s.pending().len();
    let problem = s.draft.as_ref().and_then(|d| d.problem(s.today));
    let state = match problem {
        _ if !s.can_write() => "This data is read-only.".to_owned(),
        Some(problem) => problem.to_owned(),
        None if pending == 0 => "No changes".to_owned(),
        None => format!("{pending} unsent {}", if pending == 1 { "change" } else { "changes" }),
    };
    words(state, body_style(), if problem.is_some() { t.danger } else { t.second }).key("pending")
}

pub fn review_button(s: &App, k: &Kit) -> El {
    review_button_named(s, k, "Review changes")
}

fn review_button_named(s: &App, k: &Kit, name: &str) -> El {
    let ready = s.can_review();
    let look = if ready { Look::Primary } else { Look::Outline };
    pill(k, name, look).disabled(!ready).on_press(|s: &mut App| s.open_review()).build(k).key("review-changes")
}

pub fn delete_button(s: &App, k: &Kit) -> El {
    pill(k, "Delete", Look::Quiet).disabled(!s.can_write()).on_press(|s: &mut App| s.open_delete()).build(k).key("delete-item")
}

pub fn more_menu(s: &App, k: &Kit, _with_open: bool, layer: &mut Vec<El>) -> El {
    let open = s.open_menu == Some("more-actions");
    let trigger = pill(k, "More", Look::Quiet)
        .help("More actions")
        .on_press(|s: &mut App| s.open_menu = if s.open_menu == Some("more-actions") { None } else { Some("more-actions") })
        .build(k)
        .key("more-actions")
        .expanded(open);
    let menu = Menu::new("more-menu").trigger(trigger).open(open).keybind_shortcuts(true).on_close(|s: &mut App| s.open_menu = None);
    menu.item(MenuItem::new("Copy link").key("copy-link").shortcut(copy_key()).on_select_tx(|s: &mut App, tx: &mut Tx| {
        s.open_menu = None;
        s.copy_link(tx);
    }))
    .item(MenuItem::new("Delete").key("delete-item").danger(true).aria_disabled(!s.can_write() || s.current_item_unready()).on_select_tx(
        |s: &mut App, _: &mut Tx| {
            s.open_menu = None;
            if !s.current_item_unready() {
                s.open_delete();
            }
        },
    ))
    .build(k, layer)
}

/// The preview's title: one field, editable in place like the Item screen. The title is
/// never repeated as a separate fact row.
fn title_field(s: &App, k: &Kit, index: usize) -> El {
    let t = tone(k.dark);
    let item = &s.items[index];
    let shown = |content: String| words(content, item_title_style(), t.ink).key("detail-title").role("heading").wrap().selectable(true);
    let Some(draft) = &s.draft else {
        return shown(item.title.clone());
    };
    if !s.can_write() {
        return shown(item.title.clone());
    }
    let edit = &draft.title;
    let mut large = k.clone();
    large.metrics.text_area = Some(TextAreaMetrics { style: item_title_style(), padding: 0.0 });
    let input = TextArea::new(edit)
        .plain()
        .width(None)
        .auto_grow(1, 3)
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
    let shell = if edit.focused { field(k, true, input) } else { input };
    let mut out = col().key("detail-title").w_full().gap(space::XXS).child(shell);
    if let Some(problem) = draft.problem_in(Field::Title, s.today) {
        out = out.child(words(problem, body_style(), t.danger).key("edit-title-problem"));
    }
    out
}

pub fn detail(s: &App, k: &Kit, width: f32, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let pane = col().key("detail").h_full().fill(t.panel);
    let Some(index) = s.selected_index() else {
        return pane.child(empty(k, "No item selected", "Select a row to read it. Press Enter to open it."));
    };
    let item = &s.items[index];
    let open = quiet_action(k, "Open")
        .help("Open on its own screen (Enter)")
        .on_press(|s: &mut App, tx: &mut Tx| {
            if let Some(index) = s.selected_index() {
                s.open_item(index);
                s.focus_screen(tx);
            }
        })
        .key("open-item");
    // Quiet mono metadata row: org at the left when there is room, then the item's own
    // identity and status, ending with the way out to its own screen.
    let head = row()
        .key("detail-head")
        .w_full()
        .min_w(0.0)
        .gap(space::SM)
        .items_center()
        .children(
            (width >= 400.0).then(|| words(org_name(&item.org).to_owned(), data_style(), t.second).w(0.0).grow(1.0).min_w(0.0).truncate()),
        )
        .children((width < 400.0).then(|| row().grow(1.0)))
        .child(id_button(s, k, index, "detail-id"))
        .children((width >= 340.0).then(|| kind_chip(k, item.kind.clone())))
        .child(status(k, s.shown_state(index)))
        .children(revision(&item.org, item.rev).filter(|_| width >= 360.0).map(|rev| words(format!("rev {rev}"), data_style(), t.second)))
        .child(open);
    let mut body = col()
        .key(format!("detail-body-{}", s.item_key(index)))
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(rune::ScrollSpec { stick_bottom: false })
        .role("region")
        .label("Work item detail")
        .px(space::XL)
        .py(space::LG)
        .gap(space::XL)
        .child(head)
        .child(title_field(s, k, index))
        .children((s.home == Screen::Sprint && item.kind != "Task").then(|| {
            row().w_full().child(
                pill(k, "Add task", Look::Quiet)
                    .help("Add a task to this story (A)")
                    .on_press(|s: &mut App, tx: &mut Tx| s.start_new_item(tx))
                    .build(k)
                    .key("add-task"),
            )
        }))
        .child(facts(s, k, index, true, layer))
        .child(rule(k))
        .child(prose_editor::body(s, k, Body::Description, "description", &item.description_html, 12, layer));
    if Provider::of(&item.org) == Provider::AzureDevOps {
        body = body.child(rule(k)).child(prose_editor::body(s, k, Body::Criteria, "criteria", &item.acceptance_html, 12, layer));
    }
    let note = s.is_outside().then(|| {
        row().key("not-in-filter").gap(space::SM).items_center().child(dot(t.marker)).child(words(
            "Not in this filter",
            body_style(),
            t.ink,
        ))
    });
    // The footer only speaks when it has something to say: a read-only data set, a field
    // problem, or unsent changes. A clean editable item keeps just the action bar.
    let show_pending = !s.can_write() || s.draft.as_ref().and_then(|d| d.problem(s.today)).is_some() || !s.pending().is_empty();
    let review = if width < 310.0 { review_button_named(s, k, "Review") } else { review_button(s, k) };
    let actions = row().w_full().gap(space::SM).items_center().child(row().grow(1.0));
    let actions = if width >= 360.0 { actions.child(delete_button(s, k)) } else { actions.child(more_menu(s, k, true, layer)) };
    let actions = actions.child(review);
    let foot = col()
        .w_full()
        .px(space::XL)
        .py(space::LG)
        .gap(space::MD)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.hairline)
        .children(note)
        .children(show_pending.then(|| pending(s, k)))
        .child(actions);
    pane.child(body).child(foot)
}
