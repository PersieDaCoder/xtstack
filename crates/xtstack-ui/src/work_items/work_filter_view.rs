use std::collections::{BTreeSet, HashMap};

use rune::{El, TextEdit, Tx, col, icon, row};
use xtstack_core::connectors::provider::org_name;
use xtstack_kit::base::{Combobox, ComboboxOption, Kit, Menu, MenuItem};
use xtstack_kit::form_controls::text_input;

use crate::app::App;
use crate::work_items::work_list_state::{Facet, SEARCH_KEY};
use xtstack_kit::controls::{Look, avatar_fallback, avatar_image, callout, chevron, field, hint_for, pill, words};
use xtstack_kit::form_controls::menu_trigger;
use xtstack_kit::icons;
use xtstack_kit::theme::{Role, corner, space, tone};
use xtstack_kit::type_styles::{body_medium_style, body_style};

fn shown(facet: Facet, value: &str) -> &str {
    if facet == Facet::Org { org_name(value) } else { value }
}

fn facet_caption(s: &App, facet: Facet) -> String {
    match s.filters.get(&facet) {
        Some(want) if want.len() == 1 => {
            format!("{}: {}", facet.label(), want.first().map(|value| shown(facet, value)).unwrap_or_default())
        }
        Some(want) => format!("{}: {}", facet.label(), want.len()),
        None => facet.label().to_owned(),
    }
}

fn facet_menu(s: &App, facet: Facet, trigger: El, open: bool) -> Menu {
    let current = s.filters.get(&facet);
    let mut menu = Menu::new(format!("{}-menu", facet.key())).trigger(trigger).open(open).on_close(|s: &mut App| s.open_menu = None);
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
                MenuItem::new(shown(facet, &value))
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
    let trigger = menu_trigger(k, facet.key(), format!("Filter by {caption}"), open)
        .w(width)
        .on_press(move |s: &mut App| s.open_menu = if s.open_menu == Some(facet.key()) { None } else { Some(facet.key()) })
        .child(words(caption, body_style(), if on { t.ink } else { t.second }).w(0.0).grow(1.0).min_w(0.0).truncate())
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
    text_input(edit, name, hint)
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
    row().h(30.0).w(width).items_center().child(col().w(0.0).grow(1.0).min_w(0.0).child(field(k, edit.focused, input)))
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
    let options: Vec<ComboboxOption> = s.choices(Facet::Tag).into_iter().map(|tag| ComboboxOption::new(tag.clone(), tag)).collect();
    let trigger = menu_trigger(k, "task-tag", format!("Filter by {caption}"), open)
        .w(176.0)
        .child(words(caption, body_style(), if chosen.is_empty() { t.second } else { t.ink }).w(0.0).grow(1.0).min_w(0.0).truncate())
        .child(chevron(if open { t.ink } else { t.second }));
    Combobox::new("task-tag", state, &options, |s: &mut App| &mut s.work_filter.tag_pick)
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
            if detail.is_empty() { option } else { option.detail(detail) }
        })
        .collect();
    let trigger = menu_trigger(k, "task-assignee", format!("Filter by {caption}"), open)
        .w(184.0)
        .child(
            words(caption.clone(), body_style(), if chosen.is_empty() { t.second } else { t.ink }).w(0.0).grow(1.0).min_w(0.0).truncate(),
        )
        .child(chevron(if open { t.ink } else { t.second }));
    let avatars: HashMap<String, rune::Image> = s.pictures();
    let kc = k.clone();
    let combo = Combobox::new("task-assignee", state, &options, |s: &mut App| &mut s.work_filter.assignee_pick)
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
            Some(if let Some(image) = avatars.get(&key) { avatar_image(image, 18.0) } else { avatar_fallback(&kc, label, 18.0) })
        });
    combo.build(k, layer)
}

pub(crate) fn active_filter_count(s: &App) -> usize {
    s.filters.values().map(BTreeSet::len).sum::<usize>() + usize::from(s.missing_plan) + usize::from(s.work_filter.active.is_some())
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
        .child(panel_input(k, "Title", "task-title", "Title contains", &s.work_filter.text, |s| Some(&mut s.work_filter.text), 176.0))
        .child(panel_menu(s, k, Facet::Account, 146.0, layer));
    if s.project.is_none() {
        fields = fields.child(panel_menu(s, k, Facet::Org, 146.0, layer));
    }
    let mut panel = col().key("filter-panel").w_full().px(space::XL).py(space::DENSE).gap(space::MD).fill(t.panel).child(fields);
    if s.work_filter.running {
        panel = panel.child(words(format!("Searching items in {}.", s.service()), body_style(), t.second).key("task-filter-running"));
    }
    if let Some(error) = &s.work_filter.error {
        panel = panel.child(callout(k, Role::Red).child(words(error.clone(), body_style(), t.danger).key("task-filter-error").wrap()));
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
    let apply = if s.work_filter.running { pill(k, "Apply", Look::Outline).disabled(true) } else { pill(k, "Apply", Look::Primary) };
    let apply = apply.on_press(|s: &mut App| s.apply_work_filter()).build(k).key("task-filter-apply");
    panel.child(
        row()
            .w_full()
            .gap(space::MD)
            .items_center()
            .child(words(hint, body_style(), t.second).w(0.0).grow(1.0).min_w(0.0).truncate())
            .child(clear)
            .child(apply),
    )
}

pub(crate) fn filters(s: &App, k: &Kit, width: f32, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let count = active_filter_count(s);
    let open = s.work_filter.open;
    let clear_w = if s.is_filtered() { 70.0 } else { 0.0 };
    let search_w = (width - 32.0 - 116.0 - clear_w - 24.0).clamp(110.0, 360.0);
    let placeholder = hint_for(search_w, &["Title, person, ID or work item URL", "Title, person, ID or URL", "Title, ID or URL", "Search"]);
    let input = text_input(&s.search, "Search work items", placeholder)
        .on_edit(|s: &mut App| &mut s.search)
        .on_change(|s: &mut App, _| s.refilter())
        .on_key_preview(|s: &mut App, ev, tx| s.search_key(ev, tx))
        .build(k)
        .key(SEARCH_KEY);
    let search = field(k, s.search.focused, input).w(search_w).clip_x();
    let mut trailing = row().gap(space::MD).items_center();
    if s.is_filtered() {
        trailing = trailing.child(pill(k, "Clear", Look::Quiet).on_press(|s: &mut App| s.clear_filters()).build(k).key("clear-filters"));
    }
    let caption = if count == 0 { "Filter".to_owned() } else { format!("Filter {count}") };
    let label = if count == 0 { "Filter work items".to_owned() } else { format!("Filter work items, {count} active") };
    let button = row()
        .key("task-filter")
        .h(28.0)
        .px(space::DENSE)
        .gap(space::SM)
        .items_center()
        .radius(corner::PILL)
        .hover_fill(t.ink.alpha(0.06))
        .role("button")
        .label(label)
        .help("Filter work items")
        .focusable(true)
        .focus_ring(2.0, 1.0, t.marker)
        .expanded(open)
        .on_press(|s: &mut App| s.toggle_work_filter())
        .child(icon(&icons::FILTER, 14.0).color(if count > 0 || open { t.ink } else { t.second }))
        .child(words(caption, body_medium_style(), if count > 0 || open { t.ink } else { t.second }));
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
pub(crate) fn picker_press(s: &mut App, _button: rune::PointerButton, p: rune::PointerEvent, tx: &mut Tx) {
    if !s.work_filter.assignee_pick.is_open() && !s.work_filter.tag_pick.is_open() {
        return;
    }
    tx.elements_at::<App>(p.window_x, p.window_y, |s, stack, tx| {
        let has_key = |key: &str| stack.iter().any(|picked| picked.key() == Some(key));
        let in_picker = |key: &str| {
            stack.iter().any(|picked| {
                picked.key() == Some(key)
                    || picked.path().split('/').any(|seg| seg == key || seg == format!("{key}-trigger") || seg == format!("{key}-content"))
            })
        };
        let on_trigger =
            |key: &str| has_key(key) || stack.iter().any(|picked| picked.path().split('/').any(|seg| seg == format!("{key}-trigger")));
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
            let cleared = xtstack_kit::base::toggle_combobox(&mut s.work_filter.tag_pick, None, "task-tag", tx);
            if cleared {
                s.work_filter.tag_pick.search_mut().text.clear();
            }
        } else if on_trigger("task-assignee") {
            let cleared = xtstack_kit::base::toggle_combobox(&mut s.work_filter.assignee_pick, None, "task-assignee", tx);
            if cleared {
                s.work_filter_people_changed("");
            }
        }
    });
}
