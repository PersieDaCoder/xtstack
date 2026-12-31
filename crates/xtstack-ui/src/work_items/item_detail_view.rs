use rune::{El, Tx, col, row};
use rune_kit::{Kit, TextArea, TextAreaMetrics};
use xtstack_core::connectors::provider::{Provider, revision};
use xtstack_core::connectors::provider::{item_name, place_name};

use crate::app::{App, short_time};
use crate::shell::split_panes_state::Pane;
use crate::widgets::controls::{
    Look, callout, combo, field, icon_pill, kind_chip, note, person_avatar, pill, rule, section_title, status, words,
};
use crate::widgets::theme::{Role, corner, space, tone};
use crate::widgets::type_styles::{
    body_style, data_style, pr_route_narrow_style, pr_route_style, screen_title_narrow_style, screen_title_style,
};
use crate::widgets::{prose_editor, split_panes};
use crate::work_items::item_comments_view::{comments, history};
use crate::work_items::item_draft_state::{Body, Field};
use crate::work_items::item_links_view::{family, files};
use crate::work_items::item_preview_view::{facts, more_menu, pending, review_button};

fn nav(s: &App, k: &Kit, index: usize) -> El {
    let t = tone(k.dark);
    let item = &s.items[index];
    let mut bar = row().key("item-nav").w_full().h(44.0).px(space::XL).gap(space::MD).items_center();
    if !s.from_home {
        bar = bar.child(
            icon_pill(k, &crate::widgets::icons::BACK, "Back to list", "One step back (Esc)")
                .key("item-back")
                .on_press(|s: &mut App, tx: &mut Tx| s.go_back(tx)),
        );
    }
    if let Some(from) = s.trail.last().and_then(|key| s.index_of(key)).map(|i| &s.items[i]) {
        bar = bar.child(
            icon_pill(
                k,
                &crate::widgets::icons::BACK,
                format!("Back to {}", item_name(&from.org, from.id)),
                format!("Back to the item you came from ({})", combo("[")),
            )
            .key("item-trail")
            .on_press(|s: &mut App| s.follow_back()),
        );
    }
    bar.child(words(place_name(&item.org, &item.project), data_style(), t.second).truncate()).child(row().grow(1.0))
}

fn title_edit(s: &App, k: &Kit, wide: bool) -> El {
    let Some(draft) = &s.draft else { return col() };
    let edit = &draft.title;
    let mut large = k.clone();
    large.metrics.text_area =
        Some(TextAreaMetrics { style: if wide { screen_title_style() } else { screen_title_narrow_style() }, padding: 0.0 });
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
    let shell = if edit.focused { field(k, true, input) } else { input };
    let mut out = col().key("item-title").w_full().gap(space::XXS).child(shell);
    if let Some(problem) = draft.problem_in(Field::Title, s.today) {
        out = out.child(words(problem, body_style(), tone(k.dark).danger));
    }
    out
}

/// The work-item route tag: `#<id>` in the marker colour (light blue on dark, blue on
/// daylight). Pressing it copies the bare ID, as the old ID button did.
fn route_tag(s: &App, k: &Kit, index: usize, wide: bool) -> El {
    let t = tone(k.dark);
    let item = &s.items[index];
    let id = item_name(&item.org, item.id);
    let shown = if Provider::of(&item.org) == Provider::Jira { id.clone() } else { format!("#{id}") };
    let style = if wide { pr_route_style() } else { pr_route_narrow_style() };
    row()
        .key("item-id")
        .h(if wide { 36.0 } else { 30.0 })
        .min_w(24.0)
        .items_center()
        .radius(corner::CHIP)
        .hover_fill(t.ink.alpha(0.06))
        .role("button")
        .label(format!("{id}, copy the ID"))
        .help("Copy the ID")
        .focusable(true)
        .on_press(|s: &mut App, tx: &mut Tx| s.copy_id(tx))
        .child(words(shown, style, t.marker))
}

fn heading(s: &App, k: &Kit, index: usize, wide: bool) -> El {
    let t = tone(k.dark);
    let item = &s.items[index];
    let ready = s.details.contains_key(&s.item_key(index)) && !s.item_errors.contains_key(&s.item_key(index));
    let state = s.draft.as_ref().map_or(item.state.as_str(), |d| d.state.as_str());
    let person = if item.assigned_to.is_empty() { "Nobody".to_owned() } else { item.assigned_to.clone() };
    let title = if item.title.is_empty() { "No title".to_owned() } else { item.title.clone() };
    let style = if wide { screen_title_style() } else { screen_title_narrow_style() };
    let shown = if s.can_write() && ready {
        title_edit(s, k, wide)
    } else {
        words(title, style, t.ink).key("item-title").role("heading").wrap().selectable(true)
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
        let rev = revision(&item.org, item.rev).map(|rev| format!(" \u{00B7} rev {rev}")).unwrap_or_default();
        line = line.child(words(format!("Changed {}{rev}", short_time(&item.changed)), data_style(), t.second).truncate());
    }
    col().key("item-heading").w_full().px(space::XL).pt(space::XXS).pb(space::LG).gap(space::MD).child(title_line).child(line)
}

/// A section head with an optional mono count beside it.
pub(crate) fn section(k: &Kit, title: &str, count: Option<String>, key: &'static str) -> El {
    let t = tone(k.dark);
    let mut head = row().w_full().min_h(30.0).gap(space::MD).items_center().child(section_title(title, t.ink));
    if let Some(count) = count {
        head = head.child(words(count, data_style(), t.second));
    }
    col().key(key).w_full().gap(space::MD).child(head)
}

/// Stacks the reading sections. A body section (description, acceptance criteria, repro) closes
/// on its own field box or hairline, so it only takes the gap. A list section (comments, files,
/// history) opens under a rule when `ruled` is set.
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
                callout(k, Role::Red)
                    .key("item-error")
                    .gap(space::MD)
                    .items_start()
                    .child(words(error.clone(), body_style(), t.danger).wrap().selectable(true))
                    .child(pill(k, "Try again", Look::Outline).on_press(move |s: &mut App| s.load_item(index)).build(k).key("item-retry")),
            );
        }
        if loading {
            return page.child(note(k, "Reading the work item.").key("item-reading"));
        }
        if error.is_some() {
            page = page.child(note(k, "Only the list row is shown. The description, fields, comments, links and history stay hidden until the work item can be read.").key("item-error-note"));
            if !s.can_write() {
                let sections = vec![
                    (false, prose_editor::body(s, k, Body::Description, "description", &item.description_html, 40, layer)),
                    (false, prose_editor::body(s, k, Body::Criteria, "criteria", &item.acceptance_html, 40, layer)),
                ];
                return page.child(col().w_full().pt(space::XL)).child(stacked(k, sections));
            }
            return page;
        }
        if item.rev == 0 {
            return page.child(col());
        }
    }
    let mut sections = Vec::new();
    // The other services have one text for each item: the description.
    let azure = Provider::of(&item.org) == Provider::AzureDevOps;
    if let Some(repro) = s.draft.as_ref().and_then(|d| d.repro.as_ref()).filter(|_| azure) {
        sections.push((false, prose_editor::body(s, k, Body::Repro, "repro", repro.source(), 40, layer)));
    }
    sections.push((false, prose_editor::body(s, k, Body::Description, "description", &item.description_html, 40, layer)));
    if azure {
        sections.push((false, prose_editor::body(s, k, Body::Criteria, "criteria", &item.acceptance_html, 40, layer)));
    }
    if let Some(detail) = detail {
        let ruled = !detail.errors.is_empty();
        for (i, error) in detail.errors.iter().enumerate() {
            sections.push((true, words(error.clone(), body_style(), t.danger).key(format!("item-part-error-{i}")).wrap()));
        }
        // Every body section closes on its own edge (the field box or the hairline under reading
        // prose), so comments sit right under it instead of opening a second line.
        sections.push((ruled, comments(s, k, detail, layer)));
        sections.push((true, files(s, k, index)));
        sections.push((true, history(s, k, &detail.history)));
    }
    page.child(stacked(k, sections))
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
            .scroll(rune::ScrollSpec { stick_bottom: false })
            .role("region")
            .label(name)
            .px(space::XL)
            .py(space::XL)
    };
    let main = pane(format!("item-main-{id}"), "Description, comments and history").child(reading(s, k, index, layer));
    let ready = s.details.contains_key(&id) && !s.item_errors.contains_key(&id);
    let side = pane(format!("item-side-{id}"), "Fields, parent, children and links").gap(space::XL).fill(t.panel).child(if ready {
        col().w_full().gap(space::XL).child(facts(s, k, index, false, layer)).child(rule(k)).child(family(s, k, index, layer))
    } else {
        col()
            .w_full()
            .gap(space::MD)
            .child(note(k, "Fields, parent, children and links stay hidden until the work item can be read.").key("item-unready-side"))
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
        .child(crate::shell::account_button_view::account_button(s, k))
        .child(more_menu(s, k, false, layer))
        .child(pill(k, "Start task", Look::Outline).on_press(|s: &mut App| s.start_task_here()).build(k).key("task-open"))
        .child(review_button(s, k));
    let head = col().key("screen-head").w_full().child(nav(s, k, index)).child(heading(s, k, index, wide));
    page.child(head).child(rule(k)).child(split_panes::split(s, k, Pane::Side, window, window - s.rail_w(window), main, side)).child(foot)
}
