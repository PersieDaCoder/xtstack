use std::collections::{BTreeSet, HashMap};

use rune::{Color, El, IntoTextStr, TextEdit, TextHighlight, Tx, col, el, icon, row};
use rune_kit::{
    Combobox, ComboboxOption, Dialog, Kit, Menu, MenuItem, TextArea, TextAreaMetrics, TextInput,
};
use xtstack_core::model::ItemRef;

use crate::app::{
    ALL_PROJECTS, App, Body, Change, DELETE_KEY, Extra, Facet, Field, Pane, SEARCH_KEY, Screen,
    Slot, is_long,
};
use crate::changes::{self, Line};
use crate::choose::{chooser, tags};
use crate::grid::{self, Col};
use crate::html::{self, Block};
use crate::icons;
use crate::panes;
use crate::parts::{
    Look, avatar_fallback, chevron, copy_key, dot, fact, field, hint_for, kind_chip, label,
    never_enter, note, person_avatar_fit, pill, rule, screen_title, section_title, send_key,
    status, value, words,
};
use crate::send::{mark, snag, who};
use crate::text;
use crate::theme::{
    FACT_GAP, FACT_LABEL_W, FACT_ROW_H, body_long_style, body_medium_style, body_style, data_style,
    diff_grounds, item_title_style, space, tone,
};

fn facet_caption(s: &App, facet: Facet) -> String {
    match s.filters.get(&facet) {
        Some(want) if want.len() == 1 => format!(
            "{}: {}",
            facet.label(),
            want.first().map(String::as_str).unwrap_or_default()
        ),
        Some(want) => format!("{}: {}", facet.label(), want.len()),
        None => facet.label().to_owned(),
    }
}

/// A compact quiet text action for tight rows (the preview head and the sync strip). Host
/// Grotesk sentence case, no outline, a soft cell tint on hover: the quiet look without the
/// pill's wide side padding.
fn quiet_action(k: &Kit, name: impl Into<String>) -> El {
    let t = tone(k.dark);
    let name = name.into();
    let spoken = name.clone();
    row()
        .h(24.0)
        .px(space::SM)
        .gap(space::XS)
        .items_center()
        .radius(999.0)
        .hover_fill(t.ink.alpha(0.06))
        .role("button")
        .label(spoken)
        .focusable(true)
        .child(words(name, body_medium_style(), t.second))
}

/// An underline-only trigger for the filter panel: one hairline under the field (ink when a
/// value is chosen, 2px marker while its menu is open), no box around it.
fn flat_trigger(
    k: &Kit,
    key: &'static str,
    width: f32,
    a11y: String,
    active: bool,
    open: bool,
) -> El {
    let t = tone(k.dark);
    row()
        .key(key)
        .h(30.0)
        .w(width)
        .px(space::MD)
        .gap(space::SM)
        .items_center()
        .radius(2.0)
        .border_sides(
            [0.0, 0.0, if open { 2.0 } else { 1.0 }, 0.0],
            if open {
                t.marker
            } else if active {
                t.ink
            } else {
                t.outline
            },
        )
        .hover_fill(t.ink.alpha(0.04))
        .role("button")
        .label(a11y)
        .focusable(true)
        .expanded(open)
}

/// A calm field row in the preview and the item sidebar: mono label, Host prose value, one
/// hairline under the row. The row's rule becomes the 2px marker while its control has focus.
fn fact_row(k: &Kit, name: impl IntoTextStr, value: El, active: bool) -> El {
    let t = tone(k.dark);
    row()
        .w_full()
        .min_h(FACT_ROW_H)
        .gap(FACT_GAP)
        .items_center()
        .border_sides(
            [0.0, 0.0, if active { 2.0 } else { 1.0 }, 0.0],
            if active { t.marker } else { t.hairline },
        )
        .child(col().w(FACT_LABEL_W).child(label(name, t.second).wrap()))
        .child(col().w(0.0).grow(1.0).min_w(0.0).child(value))
}

fn facet_menu(s: &App, facet: Facet, trigger: El, open: bool) -> Menu {
    let current = s.filters.get(&facet);
    let mut menu = Menu::new(format!("{}-menu", facet.key()))
        .trigger(trigger)
        .open(open)
        .on_close(|s: &mut App| s.open_menu = None);
    if open {
        menu = menu.item(
            MenuItem::new("All")
                .key("all")
                .checked(current.is_none())
                .on_select_tx(move |s: &mut App, _: &mut Tx| s.set_filter(facet, None)),
        );
        for (i, value) in s.choices(facet).into_iter().enumerate() {
            let checked = current.is_some_and(|want| want.contains(&value));
            menu = menu.item(
                MenuItem::new(&value)
                    .key(format!("choice{i}"))
                    .checked(checked)
                    .close_on_select(false)
                    .on_select_tx(move |s: &mut App, _: &mut Tx| s.toggle_filter(facet, &value)),
            );
        }
    }
    menu
}

fn panel_menu(s: &App, k: &Kit, facet: Facet, width: f32, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let on = s.filters.contains_key(&facet);
    let open = s.open_menu == Some(facet.key());
    let caption = facet_caption(s, facet);
    let trigger = flat_trigger(
        k,
        facet.key(),
        width,
        format!("Filter by {caption}"),
        on,
        open,
    )
    .on_press(move |s: &mut App| {
        s.open_menu = if s.open_menu == Some(facet.key()) {
            None
        } else {
            Some(facet.key())
        }
    })
    .child(
        words(caption, body_style(), if on { t.ink } else { t.second })
            .w(0.0)
            .grow(1.0)
            .min_w(0.0)
            .truncate(),
    )
    .child(chevron(if open { t.ink } else { t.second }));
    facet_menu(s, facet, trigger, open).build(k, layer)
}

fn panel_text_input(
    k: &Kit,
    name: &'static str,
    key: &'static str,
    hint: &'static str,
    edit: &TextEdit,
    get: fn(&mut App) -> Option<&mut TextEdit>,
) -> El {
    TextInput::new(edit)
        .plain()
        .width(None)
        .label(name)
        .placeholder(hint)
        .on_edit_opt(get)
        .on_submit(|s: &mut App, _: &mut Tx| s.apply_work_filter())
        .on_key(App::on_confirm_key)
        .build(k)
        .key(key)
}

fn panel_input(
    k: &Kit,
    name: &'static str,
    key: &'static str,
    hint: &'static str,
    edit: &TextEdit,
    get: fn(&mut App) -> Option<&mut TextEdit>,
    width: f32,
) -> El {
    let input = panel_text_input(k, name, key, hint, edit, get);
    row().h(30.0).w(width).px(space::MD).items_center().child(
        col()
            .w(0.0)
            .grow(1.0)
            .min_w(0.0)
            .child(field(k, edit.focused, input)),
    )
}

fn panel_tags(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let state = &s.work_filter.tag_pick;
    let open = state.is_open();
    let chosen = &s.work_filter.tags;
    let caption = match chosen.as_slice() {
        [] => "Tags".to_owned(),
        [one] => format!("Tags: {one}"),
        many => format!("Tags: {}", many.len()),
    };
    let options: Vec<ComboboxOption> = s
        .choices(Facet::Tag)
        .into_iter()
        .map(|tag| ComboboxOption::new(tag.clone(), tag))
        .collect();
    let trigger = flat_trigger(
        k,
        "task-tag",
        176.0,
        format!("Filter by {caption}"),
        !chosen.is_empty(),
        open,
    )
    .child(
        words(
            caption,
            body_style(),
            if chosen.is_empty() { t.second } else { t.ink },
        )
        .w(0.0)
        .grow(1.0)
        .min_w(0.0)
        .truncate(),
    )
    .child(chevron(if open { t.ink } else { t.second }));
    Combobox::new("task-tag", state, &options, |s: &mut App| {
        &mut s.work_filter.tag_pick
    })
    .label("Tags")
    .multiple(true)
    .selected(&s.work_filter.tags)
    .search_placeholder("Search tags")
    .search_label("Search tags")
    .empty_message("No tag matches")
    .trigger(trigger)
    .menu_width(260.0)
    .max_height(280.0)
    .on_choose(|s: &mut App, id: &str, _: &mut Tx| s.toggle_work_tag(id))
    .on_remove(|s: &mut App, id: &str, _: &mut Tx| s.toggle_work_tag(id))
    .build(k, layer)
}

fn panel_people(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let state = &s.work_filter.assignee_pick;
    let open = state.is_open();
    let query = state.search().text.trim().to_owned();
    let chosen = &s.work_filter.assignees;
    let caption = match chosen.as_slice() {
        [] => "Assigned to".to_owned(),
        [one] => format!("Assigned to: {one}"),
        many => format!("Assigned to: {}", many.len()),
    };
    let options: Vec<ComboboxOption> = s
        .work_filter_people(&query)
        .into_iter()
        .map(|(name, detail)| {
            let option = ComboboxOption::new(name.clone(), name);
            if detail.is_empty() {
                option
            } else {
                option.detail(detail)
            }
        })
        .collect();
    let trigger = flat_trigger(
        k,
        "task-assignee",
        184.0,
        format!("Filter by {caption}"),
        !chosen.is_empty(),
        open,
    )
    .child(
        words(
            caption.clone(),
            body_style(),
            if chosen.is_empty() { t.second } else { t.ink },
        )
        .w(0.0)
        .grow(1.0)
        .min_w(0.0)
        .truncate(),
    )
    .child(chevron(if open { t.ink } else { t.second }));
    let avatars: HashMap<String, rune::Image> = s.pictures();
    let kc = k.clone();
    let combo = Combobox::new("task-assignee", state, &options, |s: &mut App| {
        &mut s.work_filter.assignee_pick
    })
    .label("Assigned to")
    .multiple(true)
    .selected(&s.work_filter.assignees)
    .external_filter(true)
    .search_placeholder("Search people in this project")
    .search_label("Search people")
    .empty_message(s.work_filter_people_note(&query))
    .trigger(trigger)
    .menu_width(380.0)
    .max_height(280.0)
    .on_search_change(|s: &mut App, query: &str, _: &mut Tx| s.work_filter_people_changed(query))
    .on_choose(|s: &mut App, id: &str, _: &mut Tx| s.toggle_work_assignee(id))
    .on_remove(|s: &mut App, id: &str, _: &mut Tx| s.toggle_work_assignee(id))
    .option_leading(move |option| {
        let label = option.label.as_str();
        if label.is_empty() {
            return None;
        }
        let key = format!("avatar:{}", label.trim().to_lowercase());
        Some(if let Some(image) = avatars.get(&key) {
            el().size(18.0, 18.0)
                .radius(0.0)
                .clip_rounded(0.0)
                .a11y_hidden()
                .pixels_fit(image.pixels(), rune::SurfaceFit::Fill)
        } else {
            avatar_fallback(&kc, label, 18.0)
        })
    });
    combo.build(k, layer)
}

fn active_filter_count(s: &App) -> usize {
    s.filters.values().map(BTreeSet::len).sum::<usize>()
        + usize::from(s.missing_plan)
        + usize::from(s.work_filter.active.is_some())
}

fn filter_panel(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let mut fields = row()
        .w_full()
        .gap(space::MD)
        .items_center()
        .flex_wrap()
        .child(panel_people(s, k, layer))
        .child(panel_menu(s, k, Facet::Kind, 164.0, layer))
        .child(panel_menu(s, k, Facet::State, 146.0, layer))
        .child(panel_menu(s, k, Facet::Sprint, 184.0, layer))
        .child(panel_tags(s, k, layer))
        .child(panel_input(
            k,
            "Title",
            "task-title",
            "Title contains",
            &s.work_filter.text,
            |s| Some(&mut s.work_filter.text),
            176.0,
        ))
        .child(panel_menu(s, k, Facet::Account, 146.0, layer));
    if s.project.is_none() {
        fields = fields.child(panel_menu(s, k, Facet::Org, 146.0, layer));
    }
    let mut panel = col()
        .key("filter-panel")
        .w_full()
        .px(space::XL)
        .py(space::DENSE)
        .gap(space::MD)
        .fill(t.panel)
        .child(fields);
    if s.work_filter.running {
        panel = panel.child(
            words("Searching tasks in Azure DevOps.", body_style(), t.second)
                .key("task-filter-running"),
        );
    }
    if let Some(error) = &s.work_filter.error {
        panel = panel.child(
            words(error.clone(), body_style(), t.danger)
                .key("task-filter-error")
                .wrap(),
        );
    }
    let hint = if s.work_filter.running {
        "Searching configured projects.".to_owned()
    } else {
        "Assigned to, Tags and Title search every configured project.".to_owned()
    };
    let pending = !s.work_filter.assignees.is_empty()
        || !s.work_filter.tags.is_empty()
        || !s.work_filter.states.is_empty()
        || !s.work_filter.kinds.is_empty()
        || !s.work_filter.text.text.trim().is_empty();
    let clear = pill(k, "Clear all", Look::Quiet)
        .disabled(!s.is_filtered() && !pending)
        .on_press(|s: &mut App| s.clear_filters())
        .build(k)
        .key("filter-clear");
    let apply = if s.work_filter.running {
        pill(k, "Apply", Look::Outline).disabled(true)
    } else {
        pill(k, "Apply", Look::Primary)
    };
    let apply = apply
        .on_press(|s: &mut App| s.apply_work_filter())
        .build(k)
        .key("task-filter-apply");
    panel.child(
        row()
            .w_full()
            .gap(space::MD)
            .items_center()
            .child(
                words(hint, body_style(), t.second)
                    .w(0.0)
                    .grow(1.0)
                    .min_w(0.0)
                    .truncate(),
            )
            .child(clear)
            .child(apply),
    )
}

fn filters(s: &App, k: &Kit, width: f32, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let count = active_filter_count(s);
    let open = s.work_filter.open;
    let clear_w = if s.is_filtered() { 70.0 } else { 0.0 };
    let search_w = (width - 32.0 - 116.0 - clear_w - 24.0).clamp(110.0, 360.0);
    let placeholder = hint_for(
        search_w,
        &[
            "Title, person, ID or work item URL",
            "Title, person, ID or URL",
            "Title, ID or URL",
            "Search",
        ],
    );
    let input = TextInput::new(&s.search)
        .plain()
        .width(None)
        .placeholder(placeholder)
        .label("Search work items")
        .on_edit(|s: &mut App| &mut s.search)
        .on_change(|s: &mut App, _| s.refilter())
        .on_key_preview(|s: &mut App, ev, tx| s.search_key(ev, tx))
        .build(k)
        .key(SEARCH_KEY);
    let search = field(k, s.search.focused, input).w(search_w).clip_x();
    let mut trailing = row().gap(space::MD).items_center();
    if s.is_filtered() {
        trailing = trailing.child(
            pill(k, "Clear", Look::Quiet)
                .on_press(|s: &mut App| s.clear_filters())
                .build(k)
                .key("clear-filters"),
        );
    }
    let caption = if count == 0 {
        "Filter".to_owned()
    } else {
        format!("Filter {count}")
    };
    let label = if count == 0 {
        "Filter work items".to_owned()
    } else {
        format!("Filter work items, {count} active")
    };
    let button = row()
        .key("task-filter")
        .h(28.0)
        .px(space::DENSE)
        .gap(space::SM)
        .items_center()
        .radius(999.0)
        .hover_fill(t.ink.alpha(0.06))
        .role("button")
        .label(label)
        .help("Filter work items")
        .focusable(true)
        .focus_ring(2.0, 1.0, t.marker)
        .expanded(open)
        .on_press(|s: &mut App| s.toggle_work_filter())
        .child(icon(&icons::FILTER, 14.0).color(if count > 0 || open { t.ink } else { t.second }))
        .child(words(
            caption,
            body_medium_style(),
            if count > 0 || open { t.ink } else { t.second },
        ));
    trailing = trailing.child(button);
    let bar = row()
        .key("filter-bar")
        .w_full()
        .h(44.0)
        .px(space::XL)
        .gap(space::MD)
        .items_center()
        .clip_x()
        .child(search)
        .child(row().w(0.0).grow(1.0).min_w(0.0))
        .child(trailing);
    let mut out = col().key("filters").w_full().child(bar);
    if open {
        out = out.child(filter_panel(s, k, layer));
    }
    out
}

/// The multi-select comboboxes keep their popover open while people toggle options. Their
/// blocking outside-press scrim would otherwise swallow the first click on Apply, Clear all, or
/// the other picker's trigger. Observe the press first so those controls act in one click.
fn picker_press(s: &mut App, _button: rune::PointerButton, p: rune::PointerEvent, tx: &mut Tx) {
    if !s.work_filter.assignee_pick.is_open() && !s.work_filter.tag_pick.is_open() {
        return;
    }
    tx.elements_at::<App>(p.window_x, p.window_y, |s, stack, tx| {
        let has_key = |key: &str| stack.iter().any(|picked| picked.key() == Some(key));
        let in_picker = |key: &str| {
            stack.iter().any(|picked| {
                picked.key() == Some(key)
                    || picked.path().split('/').any(|seg| {
                        seg == key
                            || seg == format!("{key}-trigger")
                            || seg == format!("{key}-content")
                    })
            })
        };
        let on_trigger = |key: &str| {
            has_key(key)
                || stack.iter().any(|picked| {
                    picked
                        .path()
                        .split('/')
                        .any(|seg| seg == format!("{key}-trigger"))
                })
        };
        let people_open = s.work_filter.assignee_pick.is_open();
        let tags_open = s.work_filter.tag_pick.is_open();
        let in_people = in_picker("task-assignee");
        let in_tags = in_picker("task-tag");
        if (people_open && in_people) || (tags_open && in_tags) {
            return;
        }
        if people_open {
            s.work_filter.assignee_pick.close();
            s.work_filter.people_open = false;
            s.work_filter.people_query.clear();
        }
        if tags_open {
            s.work_filter.tag_pick.close();
        }
        if has_key("task-filter-apply") {
            s.apply_work_filter();
        } else if has_key("filter-clear") || has_key("clear-filters") {
            s.clear_filters();
        } else if has_key("task-filter") {
            s.toggle_work_filter();
        } else if on_trigger("task-tag") {
            let cleared = rune_kit::headless::toggle_combobox(
                &mut s.work_filter.tag_pick,
                None,
                "task-tag",
                tx,
            );
            if cleared {
                s.work_filter.tag_pick.search_mut().text.clear();
            }
        } else if on_trigger("task-assignee") {
            let cleared = rune_kit::headless::toggle_combobox(
                &mut s.work_filter.assignee_pick,
                None,
                "task-assignee",
                tx,
            );
            if cleared {
                s.work_filter_people_changed("");
            }
        }
    });
}

pub fn no_account(k: &Kit) -> El {
    empty(
        k,
        "No account is on",
        "Add an Azure DevOps account, or enable a saved one.",
    )
    .child(
        pill(k, "Open accounts", Look::Quiet)
            .on_press(|s: &mut App, tx: &mut Tx| s.open_accounts(tx))
            .build(k)
            .key("open-accounts"),
    )
}

fn list(s: &App, k: &Kit, width: f32) -> El {
    if s.needs_account() {
        return no_account(k);
    }
    if s.loading {
        return empty(
            k,
            "Reading work items",
            "The list shows when Azure DevOps answers.",
        );
    }
    if s.visible.is_empty() {
        let hint = match (s.is_filtered(), s.project) {
            _ if s.is_lookup() => {
                "This ID is not in your open items. The filters are already ignored."
            }
            (true, Some(_)) => "Clear a filter, or look in all projects.",
            (true, None) => "Clear a filter or search for another word.",
            (false, Some(_)) => "No open work item in this project is assigned to your accounts.",
            (false, None) => "No account returned a work item.",
        };
        let page = empty(k, "No work items", hint);
        if s.project.is_none() || s.is_lookup() {
            return page;
        }
        return page.child(
            pill(k, "Search all projects", Look::Quiet)
                .on_press(|s: &mut App| s.choose_project(ALL_PROJECTS))
                .build(k)
                .key("all-projects"),
        );
    }
    let room = width - 16.0;
    let tight = room < 460.0;
    let (org_w, id_w, type_w, title_min, assignee_w, state_w) = if tight {
        (84.0, 44.0, 110.0, 120.0, 150.0, 72.0)
    } else {
        (104.0, 56.0, 124.0, 140.0, 172.0, 88.0)
    };
    let hidden = &s.dash.settings.tables.work.hidden;
    let mut cols = Vec::new();
    if s.project.is_none() && !hidden.contains("org") {
        cols.insert(0, Col::new("org", "ORG", org_w, 1));
    }
    cols.push(Col::new("id", "ID", id_w, 0));
    if !hidden.contains("type") {
        cols.push(Col::new("type", "TYPE", type_w, 4));
    }
    cols.push(Col::new("title", "TITLE", 0.0, 0));
    if !hidden.contains("assignee") {
        cols.push(Col::new("assignee", "ASSIGNEE", assignee_w, 3));
    }
    if !hidden.contains("state") {
        cols.push(Col::new("state", "STATE", state_w, 2));
    }
    let mut wide_missing = false;
    if s.missing_plan {
        if !hidden.contains("missing") {
            // Match the established Work layout rule: the wide Missing plan column shares the
            // row with Org, ID, Type, Title and Assignee; State and narrow optional columns can
            // shrink out first. This preserves the design's 1100 px / 125% contract.
            let mut core = id_w + title_min;
            if s.project.is_none() && !hidden.contains("org") {
                core += org_w;
            }
            if !hidden.contains("type") {
                core += type_w;
            }
            if !hidden.contains("assignee") {
                core += assignee_w;
            }
            wide_missing = core + 236.0 <= room;
            cols.push(Col::new(
                "missing",
                "MISSING",
                if wide_missing {
                    236.0
                } else if tight {
                    68.0
                } else {
                    84.0
                },
                0,
            ));
        }
    } else if !hidden.contains("changed") {
        cols.push(Col::new(
            "changed",
            "CHANGED",
            if tight { 96.0 } else { 112.0 },
            if tight { 3 } else { 1 },
        ));
    }
    grid::table(
        s,
        k,
        Screen::Work,
        grid::fit_with(cols, room, title_min).0,
        wide_missing,
    )
}

pub fn empty(k: &Kit, title: &'static str, hint: &'static str) -> El {
    let t = tone(k.dark);
    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .items_center()
        .justify_center()
        .gap(space::MD)
        .child(words(title, item_title_style(), t.ink))
        .child(note(k, hint))
}

pub fn trouble_line(s: &App, k: &Kit) -> Option<El> {
    let t = tone(k.dark);
    let troubles = s.troubles();
    let first = troubles.iter().find(|t| t.red).or(troubles.first())?;
    let line = if troubles.len() == 1 {
        first.line.clone()
    } else {
        format!("{} errors. {}", troubles.len(), first.line)
    };
    let ink = if first.red { t.danger } else { t.second };
    Some(
        row()
            .key("sync-errors")
            .w(0.0)
            .grow(1.0)
            .min_w(0.0)
            .h_full()
            .gap(space::SM)
            .items_center()
            .role("button")
            .label(line.clone())
            .help("Show the errors")
            .focusable(true)
            .hover_fill(t.ink.alpha(0.06))
            .on_press(|s: &mut App| s.show_errors = true)
            .child(dot(ink))
            .child(
                words(line, body_style(), ink)
                    .w(0.0)
                    .grow(1.0)
                    .min_w(0.0)
                    .truncate(),
            ),
    )
}

fn sync(s: &App, k: &Kit, width: f32) -> El {
    let t = tone(k.dark);
    let mut bar = row()
        .key("sync")
        .w_full()
        .h(32.0)
        .px(space::XL)
        .gap(space::LG)
        .items_center()
        .fill(t.panel)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.hairline);
    let mut orgs = s.choices(Facet::Org);
    if width < 760.0 && orgs.len() > 1 {
        bar = bar.child(
            row()
                .gap(space::SM)
                .items_center()
                .child(dot(t.active_dot))
                .child(words(
                    format!("{} orgs loaded", orgs.len()),
                    data_style(),
                    t.second,
                )),
        );
        orgs.clear();
    }
    for org in orgs {
        bar = bar.child(
            row()
                .gap(space::SM)
                .items_center()
                .child(dot(t.active_dot))
                .child(words(s.loaded_line(&org), data_style(), t.second)),
        );
    }
    bar = bar.child(trouble_line(s, k).unwrap_or_else(|| row().grow(1.0)));
    if !s.troubles().is_empty() {
        let retry = quiet_action(k, if s.refreshing { "Reading" } else { "Retry" })
            .help("Read the work items again")
            .key("sync-retry");
        let retry = if s.refreshing {
            retry
        } else {
            retry.on_press(|s: &mut App| s.sync_now())
        };
        bar = bar.child(retry);
    }
    if let Some(active) = &s.work_filter.active {
        bar = bar.child(
            words(format!("Filter: {active}"), data_style(), t.ink)
                .key("task-filter-summary")
                .truncate(),
        );
    }
    if s.ignores_filters() {
        bar = bar.child(
            words("Filters ignored for this ID", data_style(), t.ink).key("filters-ignored"),
        );
    }
    let edited = s.edited_keys().len();
    if edited > 0 {
        let caption = if edited == 1 {
            "1 item with unsent changes".to_owned()
        } else {
            format!("{edited} items with unsent changes")
        };
        bar = bar.child(
            row()
                .key("show-unsent")
                .h(24.0)
                .px(space::SM)
                .gap(space::SM)
                .items_center()
                .radius(2.0)
                .border_sides(
                    [0.0, 0.0, 1.0, 0.0],
                    if s.only_edited {
                        t.marker
                    } else {
                        Color::TRANSPARENT
                    },
                )
                .hover_fill(t.ink.alpha(0.06))
                .role("checkbox")
                .checked(s.only_edited)
                .label(caption.clone())
                .help("Show only the items with unsent changes")
                .focusable(true)
                .on_press(|s: &mut App| s.show_edited())
                .child(dot(t.marker))
                .child(words(caption, body_style(), t.ink)),
        );
    }
    if s.synced.is_some() {
        let line = match (&s.stale_at, s.refreshing) {
            (Some(saved), true) => Some(format!("Saved list from {saved}. Reading")),
            (Some(saved), false) => Some(format!("Saved list from {saved}")),
            (None, true) => Some("Reading".to_owned()),
            (None, false) => None,
        };
        if let Some(line) = line {
            bar = bar.child(
                words(
                    line,
                    data_style(),
                    if s.stale_at.is_some() {
                        t.ink
                    } else {
                        t.second
                    },
                )
                .key("synced"),
            );
        }
    }
    bar.child(words(
        format!("{} of {}", s.visible.len(), s.in_scope),
        data_style(),
        t.second,
    ))
}

pub fn blocks(s: &App, k: &Kit, source: &str) -> El {
    let t = tone(k.dark);
    let mut out = col().w_full().gap(space::LG);
    for block in html::blocks(source) {
        out = out.child(match block {
            Block::Heading(content) => section_title(content, t.ink).wrap().selectable(true),
            Block::Paragraph(content) => words(content, body_long_style(), t.ink)
                .wrap()
                .selectable(true),
            Block::Bullet(content) => row()
                .w_full()
                .gap(space::MD)
                .child(
                    row()
                        .h(22.0)
                        .items_center()
                        .child(el().size(4.0, 4.0).radius(2.0).fill(t.second)),
                )
                .child(
                    col().grow(1.0).min_w(0.0).child(
                        words(content, body_long_style(), t.ink)
                            .wrap()
                            .selectable(true),
                    ),
                ),
            Block::Image(src, alt) => match s.picture(&src) {
                Some(image) => crate::parts::picture(image, 640.0, 420.0, &alt),
                None => note(
                    k,
                    format!("Picture{}{alt}", if alt.is_empty() { "" } else { ": " }),
                ),
            },
            Block::Row(cells) => {
                let mut line = row()
                    .w_full()
                    .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
                    .py(space::SM)
                    .gap(space::LG);
                for cell in cells {
                    line = line.child(
                        col()
                            .w(0.0)
                            .grow(1.0)
                            .min_w(0.0)
                            .child(words(cell, body_style(), t.ink).wrap()),
                    );
                }
                line
            }
        });
    }
    out
}

fn line(s: &App, k: &Kit, name: &'static str, key: &'static str, which: Field) -> El {
    let Some(draft) = &s.draft else { return col() };
    let edit = draft.field(which);
    if !s.can_write() {
        let shown = if edit.text.is_empty() {
            "Not set".to_owned()
        } else {
            edit.text.clone()
        };
        return fact_row(k, name, value(shown, body_style(), tone(k.dark).ink), false);
    }
    let problem = draft.problem_in(which, s.today);
    let hint = s
        .suggested_remaining()
        .filter(|_| which == Field::Remaining)
        .map_or("Not set".to_owned(), |hours| {
            format!("{hours}: Tab uses the estimate")
        });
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
    let mut control = col().w_full().gap(space::XXS).child(input);
    if let Some(problem) = problem {
        control = control.child(
            col().w_full().px(space::SM).child(
                words(problem, body_style(), tone(k.dark).danger)
                    .key(format!("{key}-problem"))
                    .w_full()
                    .wrap(),
            ),
        );
    }
    fact_row(k, name, control, edit.focused)
}

fn state_menu(s: &App, k: &Kit, index: usize, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let Some(draft) = &s.draft else { return col() };
    if !s.can_write() {
        return row().px(space::SM).child(status(k, &draft.state));
    }
    let open = s.open_menu == Some("state");
    let trigger = row()
        .key("state-menu")
        .w_full()
        .h(28.0)
        .px(space::SM)
        .gap(space::SM)
        .items_center()
        .hover_fill(t.ink.alpha(0.06))
        .role("button")
        .label(format!("State: {}", draft.state))
        .focusable(true)
        .expanded(open)
        .on_press(move |s: &mut App| {
            s.open_menu = if s.open_menu == Some("state") {
                None
            } else {
                Some("state")
            };
            s.need_item_choices(index);
        })
        .child(status(k, &draft.state))
        .child(row().grow(1.0))
        .child(chevron(t.second));
    let mut menu = Menu::new("state-choices")
        .trigger(trigger)
        .open(open)
        .on_close(|s: &mut App| s.open_menu = None);
    if open {
        for name in s.next_states(index) {
            let wanted = name.clone();
            menu = menu.item(
                MenuItem::new(&name)
                    .key(format!("state-{name}"))
                    .checked(draft.state == name)
                    .on_select_tx(move |s: &mut App, _: &mut Tx| {
                        if let Some(draft) = &mut s.draft {
                            draft.state.clone_from(&wanted);
                        }
                        s.open_menu = None;
                    }),
            );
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
            col().w_full().gap(space::XXS).child(menu).child(
                words(problem.clone(), body_style(), t.danger)
                    .key("states-problem")
                    .wrap(),
            )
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
        .radius(2.0)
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
            value(
                if extra.value.is_empty() {
                    "Not set".to_owned()
                } else {
                    extra.value.clone()
                },
                body_style(),
                tone(k.dark).ink,
            ),
            false,
        );
    }
    if !extra.allowed.is_empty() {
        let open = s
            .choosers
            .get(&Slot::Extra(at))
            .is_some_and(|c| c.is_open());
        return fact_row(
            k,
            extra.name.clone(),
            chooser(s, k, Slot::Extra(at), layer),
            open,
        );
    }
    let blank = TextEdit::new(extra.value.clone());
    let edit = s
        .draft
        .as_ref()
        .and_then(|d| d.lines.get(&extra.field))
        .map_or(&blank, |l| &l.edit);
    let input = TextInput::new(edit)
        .plain()
        .width(None)
        .label(extra.name.clone())
        .placeholder("Not set")
        .on_edit_opt(move |s: &mut App| s.extra_edit(at))
        .on_key(App::on_confirm_key)
        .build(k)
        .key(format!("extra-{at}"));
    fact_row(
        k,
        extra.name.clone(),
        col().w_full().child(input),
        edit.focused,
    )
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
    let active = s.choosers.get(&Slot::Parent).is_some_and(|c| c.is_open());
    if s.can_write() {
        let mut control = row().w_full().gap(space::MD).items_center().child(
            col()
                .w(0.0)
                .grow(1.0)
                .min_w(0.0)
                .child(chooser(s, k, Slot::Parent, layer)),
        );
        if !preview && let Some(target) = target {
            control = control.child(open(&target, format!("{} {}", target.id, target.title)));
        }
        Some(fact_row(k, "Parent", control, active))
    } else {
        let label = target.as_ref().map_or_else(
            || "No parent".to_owned(),
            |p| format!("{} {}", p.id, p.title),
        );
        let mut control = row().w_full().gap(space::MD).items_center().child(
            col()
                .w(0.0)
                .grow(1.0)
                .min_w(0.0)
                .child(value(label.clone(), body_style(), t.ink)),
        );
        if !preview && let Some(target) = target {
            control = control.child(open(&target, label));
        }
        Some(fact_row(k, "Parent", control, false))
    }
}

fn more_facts(s: &App, k: &Kit, index: usize, facts: El, layer: &mut Vec<El>, preview: bool) -> El {
    let t = tone(k.dark);
    let item = &s.items[index];
    let mut facts = facts;
    let open = |slot: Slot| s.choosers.get(&slot).is_some_and(|c| c.is_open());
    if s.can_write() {
        let have = s.draft.as_ref().map(|d| d.tags.clone()).unwrap_or_default();
        facts = facts
            .child(fact_row(
                k,
                "Priority",
                chooser(s, k, Slot::Priority, layer),
                open(Slot::Priority),
            ))
            .child(fact_row(
                k,
                "Area",
                chooser(s, k, Slot::Area, layer),
                open(Slot::Area),
            ));
        if let Some(parent) = parent_fact(s, k, index, layer, preview) {
            facts = facts.child(parent);
        }
        facts = facts.child(fact_row(
            k,
            "Tags",
            tags(s, k, Slot::Tag, &have, layer),
            open(Slot::Tag),
        ));
    } else {
        let or = |text: String| {
            if text.is_empty() {
                "Not set".to_owned()
            } else {
                text
            }
        };
        facts = facts
            .child(fact_row(
                k,
                "Priority",
                value(
                    or(item.priority.map(|p| p.to_string()).unwrap_or_default()),
                    body_style(),
                    t.ink,
                ),
                false,
            ))
            .child(fact_row(
                k,
                "Area",
                value(item.area.clone(), body_style(), t.ink),
                false,
            ));
        if let Some(parent) = parent_fact(s, k, index, layer, preview) {
            facts = facts.child(parent);
        }
        facts = facts.child(fact_row(
            k,
            "Tags",
            value(or(item.tags.clone()), body_style(), t.ink),
            false,
        ));
    }
    for (at, one) in s.extras(index).iter().enumerate() {
        facts = facts.child(extra(s, k, at, one, layer));
    }
    facts
}

pub fn facts(s: &App, k: &Kit, index: usize, preview: bool, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let item = &s.items[index];
    let children = s
        .child_count(index)
        .map_or("Not loaded".to_owned(), |n| n.to_string());
    let person = if item.assigned_to.is_empty() {
        "Nobody".to_owned()
    } else {
        item.assigned_to.clone()
    };
    let open = |slot: Slot| s.choosers.get(&slot).is_some_and(|c| c.is_open());
    let mut facts = col().w_full();
    facts = facts.child(fact_row(
        k,
        "State",
        state_menu(s, k, index, layer),
        s.open_menu == Some("state"),
    ));
    facts = if s.can_write() {
        facts
            .child(fact_row(
                k,
                "Assignee",
                chooser(s, k, Slot::Assignee, layer),
                open(Slot::Assignee),
            ))
            .child(fact_row(
                k,
                "Sprint",
                chooser(s, k, Slot::Sprint, layer),
                open(Slot::Sprint),
            ))
    } else {
        facts
            .child(fact_row(
                k,
                "Assignee",
                row()
                    .w_full()
                    .min_w(0.0)
                    .px(space::SM)
                    .child(person_avatar_fit(s, k, &person, body_style(), t.ink, 24.0)),
                false,
            ))
            .child(fact_row(
                k,
                "Sprint",
                value(item.iteration.clone(), body_style(), t.ink),
                false,
            ))
    };
    facts = facts
        .child(line(s, k, "Remaining", "edit-remaining", Field::Remaining))
        .child(line(s, k, "Estimate", "edit-estimate", Field::Estimate))
        .child(line(s, k, "Start date", "edit-start", Field::Start))
        .child(line(s, k, "Finish date", "edit-finish", Field::Finish));
    if !preview {
        return more_facts(s, k, index, facts, layer, preview);
    }
    facts.child(fact_row(
        k,
        "Children",
        value(children, body_style(), t.ink),
        false,
    ))
}

pub fn pending(s: &App, k: &Kit) -> El {
    let t = tone(k.dark);
    let pending = s.pending().len();
    let problem = s.draft.as_ref().and_then(|d| d.problem(s.today));
    let state = match problem {
        _ if !s.can_write() => "This data is read-only.".to_owned(),
        Some(problem) => problem.to_owned(),
        None if pending == 0 => "No changes".to_owned(),
        None => format!(
            "{pending} unsent {}",
            if pending == 1 { "change" } else { "changes" }
        ),
    };
    words(
        state,
        body_style(),
        if problem.is_some() {
            t.danger
        } else {
            t.second
        },
    )
    .key("pending")
}

pub fn review_button(s: &App, k: &Kit) -> El {
    review_button_named(s, k, "Review changes")
}

fn review_button_named(s: &App, k: &Kit, name: &str) -> El {
    let ready = s.can_review();
    let look = if ready { Look::Primary } else { Look::Outline };
    pill(k, name, look)
        .disabled(!ready)
        .on_press(|s: &mut App| s.open_review())
        .build(k)
        .key("review-changes")
}

pub fn delete_button(s: &App, k: &Kit) -> El {
    pill(k, "Delete", Look::Quiet)
        .disabled(!s.can_write())
        .on_press(|s: &mut App| s.open_delete())
        .build(k)
        .key("delete-item")
}

pub fn more_menu(s: &App, k: &Kit, _with_open: bool, layer: &mut Vec<El>) -> El {
    let open = s.open_menu == Some("more-actions");
    let trigger = pill(k, "More", Look::Quiet)
        .help("More actions")
        .on_press(|s: &mut App| {
            s.open_menu = if s.open_menu == Some("more-actions") {
                None
            } else {
                Some("more-actions")
            }
        })
        .build(k)
        .key("more-actions")
        .expanded(open);
    let menu = Menu::new("more-menu")
        .trigger(trigger)
        .open(open)
        .keybind_shortcuts(true)
        .on_close(|s: &mut App| s.open_menu = None);
    menu.item(
        MenuItem::new("Copy link")
            .key("copy-link")
            .shortcut(copy_key())
            .on_select_tx(|s: &mut App, tx: &mut Tx| {
                s.open_menu = None;
                s.copy_link(tx);
            }),
    )
    .item(
        MenuItem::new("Delete")
            .key("delete-item")
            .danger(true)
            .aria_disabled(!s.can_write() || s.current_item_unready())
            .on_select_tx(|s: &mut App, _: &mut Tx| {
                s.open_menu = None;
                if !s.current_item_unready() {
                    s.open_delete();
                }
            }),
    )
    .build(k, layer)
}

/// The preview's title: one Saira field, editable in place like the Item screen. The title is
/// never repeated as a separate fact row.
fn title_field(s: &App, k: &Kit, index: usize) -> El {
    let t = tone(k.dark);
    let item = &s.items[index];
    let shown = |content: String| {
        words(content, item_title_style(), t.ink)
            .key("detail-title")
            .role("heading")
            .wrap()
            .selectable(true)
    };
    let Some(draft) = &s.draft else {
        return shown(item.title.clone());
    };
    if !s.can_write() {
        return shown(item.title.clone());
    }
    let edit = &draft.title;
    let mut large = k.clone();
    large.metrics.text_area = Some(TextAreaMetrics {
        style: item_title_style(),
        padding: 0.0,
    });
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
    let shell = if edit.focused {
        field(k, true, input)
    } else {
        input
    };
    let mut out = col()
        .key("detail-title")
        .w_full()
        .gap(space::XXS)
        .child(shell);
    if let Some(problem) = draft.problem_in(Field::Title, s.today) {
        out = out.child(words(problem, body_style(), t.danger).key("edit-title-problem"));
    }
    out
}

pub fn detail(s: &App, k: &Kit, width: f32, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let pane = col().key("detail").h_full().fill(t.panel);
    let Some(index) = s.selected_index() else {
        return pane.child(empty(
            k,
            "No item selected",
            "Select a row to read it. Press Enter to open it.",
        ));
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
        .children((width >= 400.0).then(|| {
            words(item.org.clone(), data_style(), t.second)
                .w(0.0)
                .grow(1.0)
                .min_w(0.0)
                .truncate()
        }))
        .children((width < 400.0).then(|| row().grow(1.0)))
        .child(id_button(s, k, index, "detail-id"))
        .children((width >= 340.0).then(|| kind_chip(k, item.kind.clone())))
        .child(status(k, s.shown_state(index)))
        .children(
            (width >= 360.0).then(|| words(format!("rev {}", item.rev), data_style(), t.second)),
        )
        .child(open);
    let body = col()
        .key(format!("detail-body-{}", s.item_key(index)))
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        })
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
        .child(text::body(
            s,
            k,
            Body::Description,
            "description",
            &item.description_html,
            12,
            layer,
        ))
        .child(rule(k))
        .child(text::body(
            s,
            k,
            Body::Criteria,
            "criteria",
            &item.acceptance_html,
            12,
            layer,
        ));
    let note = s.is_outside().then(|| {
        row()
            .key("not-in-filter")
            .gap(space::SM)
            .items_center()
            .child(dot(t.marker))
            .child(words("Not in this filter", body_style(), t.ink))
    });
    // The footer only speaks when it has something to say: a read-only data set, a field
    // problem, or unsent changes. A clean editable item keeps just the action bar.
    let show_pending = !s.can_write()
        || s.draft.as_ref().and_then(|d| d.problem(s.today)).is_some()
        || !s.pending().is_empty();
    let review = if width < 310.0 {
        review_button_named(s, k, "Review")
    } else {
        review_button(s, k)
    };
    let actions = row()
        .w_full()
        .gap(space::SM)
        .items_center()
        .child(row().grow(1.0));
    let actions = if width >= 400.0 {
        actions.child(delete_button(s, k))
    } else {
        actions.child(more_menu(s, k, true, layer))
    };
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

/// The page's own title row: Saira "My work" with a mono count/scope line. It spans the list
/// and the preview so the screen reads as one bench. (Syncing stays on the top bar's one icon.)
fn page_head(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let scope = s.current_project().map_or_else(
        || "All projects".to_owned(),
        |p| format!("{} / {}", p.org, p.project),
    );
    let count = format!("{} of {} items", s.visible.len(), s.in_scope);
    let filters = active_filter_count(s);
    let mut meta = format!("{count}  \u{00B7}  {scope}");
    if filters > 0 {
        meta.push_str(&format!(
            "  \u{00B7}  {filters} {}",
            if filters == 1 { "filter" } else { "filters" }
        ));
    }
    row()
        .key("screen-head")
        .w_full()
        .h(56.0)
        .px(space::XL)
        .gap(space::LG)
        .items_center()
        .clip_x()
        .child(
            screen_title("My work", t.ink)
                .key("screen-title")
                .role("heading"),
        )
        .child(
            words(meta, data_style(), t.second)
                .key("work-meta")
                .w(0.0)
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        )
        .child(grid::columns_control(s, k, Screen::Work, layer))
}

pub fn view(s: &App, k: &Kit, window: f32, layer: &mut Vec<El>) -> El {
    let span = window - s.rail_w();
    let width = span - 1.0 - panes::shown(s, Pane::Preview, window, span);
    let left = col()
        .key("work-list")
        .h_full()
        .child(filters(s, k, width, layer))
        .child(rule(k))
        .child(list(s, k, width))
        .child(sync(s, k, width));
    let pane = panes::shown(s, Pane::Preview, window, span);
    let body = panes::split(
        s,
        k,
        Pane::Preview,
        window,
        span,
        left,
        detail(s, k, pane, layer),
    );
    let head = page_head(s, k, layer);
    let t = tone(k.dark);
    let foot = row()
        .key("work-foot")
        .w_full()
        .h(32.0)
        .px(space::XL)
        .items_center()
        .fill(t.panel)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.hairline)
        .child(row().grow(1.0))
        .child(crate::account_button(s, k));
    col()
        .key("work")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(head)
        .child(rule(k))
        .child(body)
        .child(foot)
        .on_any_press(picker_press)
}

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
        .text_highlights(
            ranges
                .iter()
                .map(|r| TextHighlight::new(r.clone(), shade).radius(2.0)),
        );
    if mark == Mark::Removed {
        line.strikes(ranges.iter().map(|r| (r.start, r.end, Some(t.danger))))
    } else {
        line
    }
}

fn text_changes(k: &Kit, old: &str, new: &str) -> El {
    let t = tone(k.dark);
    let mut out = col().w_full();
    for line in changes::lines(old, new) {
        let base = row()
            .w_full()
            .items_stretch()
            .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline);
        let sign = |mark: &'static str, ink| {
            row()
                .w(24.0)
                .px(space::MD)
                .py(space::XS)
                .border_sides([0.0, 1.0, 0.0, 0.0], t.hairline)
                .child(words(mark, data_style(), ink))
        };
        let content = |body: El| {
            col()
                .w(0.0)
                .grow(1.0)
                .min_w(0.0)
                .px(space::MD)
                .py(space::XS)
                .child(body)
        };
        out = out.child(match line {
            Line::Folded(count) => {
                base.fill(t.lift)
                    .child(sign(" ", t.second))
                    .child(content(words(
                        format!("{count} lines without a change"),
                        body_style(),
                        t.second,
                    )))
            }
            Line::Same(text) => base
                .child(sign(" ", t.second))
                .child(content(words(text, body_style(), t.second).wrap())),
            Line::Removed(text, ranges) => base
                .fill(ground(k, Mark::Removed, false))
                .child(sign("\u{2212}", t.ink))
                .child(content(marked(k, &text, Mark::Removed, &ranges))),
            Line::Added(text, ranges) => base
                .fill(ground(k, Mark::Added, false))
                .child(sign("+", t.ink))
                .child(content(marked(k, &text, Mark::Added, &ranges))),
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
    let name =
        col()
            .gap(space::XS)
            .items_start()
            .child(words(change.field.clone(), body_style(), t.ink));
    if change.server.is_some() && change.mine {
        name.child(words("Both changed", body_style(), t.danger).key("both"))
    } else {
        name
    }
}

fn field_cell(k: &Kit, change: &Change) -> El {
    let t = tone(k.dark);
    col()
        .w(FIELD_W)
        .px(space::MD)
        .py(space::MD)
        .border_sides([0.0, 1.0, 0.0, 0.0], t.hairline)
        .child(field_name(k, change))
}

fn value_cell(k: &Kit, content: El, tint: Option<Color>, rule: bool) -> El {
    let t = tone(k.dark);
    let mut c = col()
        .w(0.0)
        .grow(1.0)
        .min_w(0.0)
        .px(space::MD)
        .py(space::MD)
        .child(content);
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
    let (gone, added) = changes::words(&change.old, &change.new);
    let empty = |ink| col().w_full().child(words("Empty", body_style(), ink));
    let no_change = || {
        col()
            .w_full()
            .child(words("\u{2013}", body_style(), t.second).label("No change"))
    };
    let before = if change.old.is_empty() {
        value_cell(k, empty(t.second), None, true)
    } else if conflict {
        value_cell(
            k,
            words(change.old.clone(), body_style(), t.second).wrap(),
            Some(ground(k, Mark::Removed, false)),
            true,
        )
    } else {
        value_cell(
            k,
            marked(k, &change.old, Mark::Removed, &gone),
            Some(ground(k, Mark::Removed, false)),
            true,
        )
    };
    let mut line = row()
        .key(change_key(change))
        .w_full()
        .items_start()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
        .child(field_cell(k, change))
        .child(before);
    if conflict {
        line = line.child(match &change.server {
            Some(server) if !server.is_empty() => value_cell(
                k,
                marked(
                    k,
                    server,
                    Mark::Added,
                    &changes::words(&change.old, server).1,
                ),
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
        value_cell(
            k,
            marked(k, &change.new, Mark::Added, &added),
            Some(ground(k, Mark::Added, false)),
            !conflict,
        )
    };
    let line = line.child(after);
    if conflict {
        line
    } else {
        line.child(
            col()
                .w(28.0)
                .py(space::MD)
                .items_center()
                .child(drop_button(k, change)),
        )
    }
}

fn drop_button(k: &Kit, change: &Change) -> El {
    let t = tone(k.dark);
    let field = change.field.clone();
    row()
        .key(format!("drop-{}", change_key(change)))
        .size(24.0, 24.0)
        .items_center()
        .justify_center()
        .radius(2.0)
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
    let mut head = row().w_full().items_start().gap(space::MD).child(
        col()
            .w(0.0)
            .grow(1.0)
            .min_w(0.0)
            .items_start()
            .child(field_name(k, change)),
    );
    if change.server.is_none() {
        head = head.child(drop_button(k, change));
    }
    let mut out = col()
        .key(change_key(change))
        .w_full()
        .py(space::MD)
        .gap(space::SM)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
        .child(head);
    if let Some(server) = &change.server {
        out = out
            .child(
                row()
                    .w_full()
                    .pl(space::MD)
                    .child(label("On server", t.second)),
            )
            .child(text_changes(k, &change.old, server));
        if change.mine {
            out = out.child(
                row()
                    .w_full()
                    .pl(space::MD)
                    .child(label("Your draft", t.ink)),
            );
        }
    }
    if change.mine && change.old == change.new {
        return out.child(note(
            k,
            "Only the formatting changes. The words stay the same.",
        ));
    }
    if change.mine {
        out.child(text_changes(k, &change.old, &change.new))
    } else {
        out
    }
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
        let h = row()
            .w(0.0)
            .grow(1.0)
            .min_w(0.0)
            .h(28.0)
            .px(space::MD)
            .items_center();
        let h = if rule {
            h.border_sides([0.0, 1.0, 0.0, 0.0], t.hairline)
        } else {
            h
        };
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
    let head = head
        .child(heading(
            if conflict { "Your draft" } else { "New" },
            !conflict,
        ))
        .children((!conflict).then(|| row().w(28.0)));
    let (long, short): (Vec<&Change>, Vec<&Change>) =
        review.changes.iter().partition(|c| is_long(&c.field));
    let mut body = col()
        .key("review-body")
        .w_full()
        .px(space::XXL)
        .pb(space::XXL)
        .gap(space::LG)
        .child(who(
            s,
            k,
            &[(item.org.clone(), item.project.clone())],
            false,
        ))
        .child(
            words(
                format!(
                    "{} {} · {} · rev {}",
                    item.org, item.id, item.title, item.rev
                ),
                body_style(),
                t.second,
            )
            .wrap(),
        )
        .children(snag(s, k));
    if let Some(rev) = review.conflict {
        let by = review.by.clone().unwrap_or("Someone".into());
        body = body.child(
            words(
                format!(
                    "Nothing was sent. {by} saved rev {rev} while you edited. Your draft is safe."
                ),
                body_style(),
                t.danger,
            )
            .key("conflict")
            .wrap(),
        );
    } else if expired {
        body = body.child(
            words(
                "This review is older than 15 minutes. Build it again before you send it.",
                body_style(),
                t.danger,
            )
            .key("expired")
            .wrap(),
        );
    }
    let mut table = col().w_full();
    if !short.is_empty() {
        table = table
            .child(head)
            .children(short.into_iter().map(|c| short_change(k, c, conflict)));
    }
    let body = body.child(table.children(long.into_iter().map(|c| long_change(k, c))));
    let cancel = pill(k, "Cancel", Look::Outline)
        .disabled(s.is_sending())
        .on_press(|s: &mut App| s.close_review())
        .build(k)
        .key("review-cancel")
        .autofocus();
    let send = if conflict {
        pill(k, "Review on new revision", Look::Primary)
            .on_press(|s: &mut App| s.rebase_review())
            .build(k)
            .key("review-rebase")
    } else if expired {
        pill(k, "Build review again", Look::Primary)
            .on_press(|s: &mut App| s.open_review())
            .build(k)
            .key("review-rebuild")
    } else {
        let name = if s.out.unsure.is_some() {
            "Check and send"
        } else {
            "Update"
        };
        let ready = s.may_send(&item.org, &item.project, false);
        let look = if ready { Look::Primary } else { Look::Outline };
        never_enter(
            pill(k, &format!("{name} {}  {}", item.id, send_key()), look)
                .disabled(!ready)
                .on_press(|s: &mut App, tx: &mut Tx| s.send_review(tx))
                .build(k)
                .key("review-confirm"),
        )
    };
    let foot = row()
        .w_full()
        .gap(space::MD)
        .items_center()
        .child(mark(s, k))
        .child(row().grow(1.0))
        .child(cancel)
        .child(send);
    Dialog::new("review", "REVIEW CHANGES")
        .open(true)
        .width(if conflict { 880.0 } else { 720.0 })
        .fit()
        .body_scrollable(true)
        .child(body)
        .footer(foot)
        .on_close(|s: &mut App| s.close_review())
        .build(k, layer);
}

pub fn errors_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    if !s.show_errors {
        return;
    }
    let t = tone(k.dark);
    let mut body = col()
        .key("errors-body")
        .w_full()
        .px(space::XXL)
        .pb(space::XXL);
    for (i, trouble) in s.troubles().into_iter().enumerate() {
        let ink = if trouble.red { t.danger } else { t.ink };
        let mut head = row()
            .w_full()
            .gap(space::MD)
            .items_center()
            .child(dot(if trouble.red { t.danger } else { t.second }))
            .child(
                words(trouble.line, body_style(), ink)
                    .w(0.0)
                    .grow(1.0)
                    .min_w(0.0)
                    .wrap()
                    .selectable(true),
            );
        if !trouble.org.is_empty() {
            let org = trouble.org.clone();
            head = head.child(
                pill(k, "Open token page", Look::Quiet)
                    .on_press(move |s: &mut App, tx: &mut Tx| s.browse_tokens(&org, tx))
                    .build(k)
                    .key(format!("error-token-{i}")),
            );
        }
        head = head.child(
            pill(
                k,
                if s.refreshing { "Reading" } else { "Retry" },
                Look::Quiet,
            )
            .disabled(s.refreshing)
            .on_press(|s: &mut App| s.sync_now())
            .build(k)
            .key(format!("error-retry-{i}")),
        );
        let mut entry = col()
            .key(format!("error-{i}"))
            .w_full()
            .py(space::MD)
            .gap(space::XS)
            .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
            .child(head);
        if !trouble.org.is_empty() {
            let last = s
                .last_read(&trouble.org)
                .map_or("No complete read yet.".to_owned(), |at| {
                    format!("Last complete read: {at}.")
                });
            entry = entry.child(words(last, body_style(), t.second).key(format!("error-last-{i}")));
        }
        for detail in trouble.details {
            entry = entry.child(
                words(detail, body_style(), t.second)
                    .wrap()
                    .selectable(true),
            );
        }
        body = body.child(entry);
    }
    let foot = row().w_full().child(row().grow(1.0)).child(
        pill(k, "Close", Look::Outline)
            .on_press(|s: &mut App| s.show_errors = false)
            .build(k)
            .key("errors-close"),
    );
    Dialog::new("errors", "CONNECTION ERRORS")
        .open(true)
        .width(640.0)
        .fit()
        .body_scrollable(true)
        .child(body)
        .footer(foot)
        .on_close(|s: &mut App| s.show_errors = false)
        .build(k, layer);
}

pub fn delete_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let t = tone(k.dark);
    let Some(dialog) = &s.delete else { return };
    let Some(index) = s.index_of(&dialog.item) else {
        return;
    };
    let item = &s.items[index];
    let children = s
        .child_count(index)
        .map_or("Not loaded".to_owned(), |n| n.to_string());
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
                .child(fact(k, "Type", row().w_full().min_w(0.0).px(space::SM).child(kind_chip(k, item.kind.clone()))))
                .child(fact(k, "Title", value(item.title.clone(), body_style(), t.ink)))
                .child(fact(k, "Children", value(children, body_style(), t.ink))),
        )
        .child(note(k, "The item goes to the Azure DevOps Recycle Bin. You can restore it. This app never deletes for good."))
        .child(col().w_full().gap(space::XS).child(words(format!("Type {id} to confirm"), body_style(), t.ink)).child(field(k, dialog.typed.focused, input)));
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
    Dialog::new("delete", "DELETE WORK ITEM")
        .open(true)
        .width(520.0)
        .fit()
        .body_scrollable(true)
        .child(body)
        .footer(foot)
        .on_close(|s: &mut App| s.close_delete())
        .build(k, layer);
}
