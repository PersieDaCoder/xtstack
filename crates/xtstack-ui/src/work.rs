use std::collections::{BTreeSet, HashMap};

use rune::{Color, El, TextEdit, TextHighlight, Tx, col, el, icon, row};
use rune_kit::{Combobox, ComboboxOption, Dialog, Kit, Menu, MenuItem, TextInput};
use xtstack_core::model::ItemRef;

use crate::app::{ALL_PROJECTS, App, Body, Change, DELETE_KEY, Extra, Facet, Field, Pane, SEARCH_KEY, Screen, Slot, is_long};
use crate::icons;
use crate::changes::{self, Line};
use crate::choose::{chooser, tags};
use crate::grid::{self, Col};
use crate::html::{self, Block};
use crate::panes;
use crate::parts::{Look, avatar_fallback, chevron, copy_key, dot, fact, field, hint_for, kind_chip, label, never_enter, note, person_avatar_fit, pill, rule, send_key, status, value, words};
use crate::send::{mark, snag, who};
use crate::text;
use crate::theme::{BODY, BODY_LONG, DATA, ITEM_TITLE, diff_grounds, tone};

fn facet_caption(s: &App, facet: Facet) -> String {
    match s.filters.get(&facet) {
        Some(want) if want.len() == 1 => format!("{}: {}", facet.label(), want.first().map(String::as_str).unwrap_or_default()),
        Some(want) => format!("{}: {}", facet.label(), want.len()),
        None => facet.label().to_owned(),
    }
}

fn facet_menu(s: &App, facet: Facet, trigger: El, open: bool) -> Menu {
    let current = s.filters.get(&facet);
    let mut menu = Menu::new(format!("{}-menu", facet.key())).trigger(trigger).open(open).on_close(|s: &mut App| s.open_menu = None);
    if open {
        menu = menu.item(MenuItem::new("All").key("all").checked(current.is_none()).on_select_tx(move |s: &mut App, _: &mut Tx| s.set_filter(facet, None)));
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
    let trigger = row()
        .key(facet.key())
        .h(30.0)
        .w(width)
        .px(8.0)
        .gap(6.0)
        .items_center()
        .radius(2.0)
        .border(1.0, if on || open { t.ink } else { t.outline })
        .hover_fill(t.ink.alpha(0.06))
        .role("button")
        .label(format!("Filter by {caption}"))
        .focusable(true)
        .expanded(open)
        .on_press(move |s: &mut App| s.open_menu = if s.open_menu == Some(facet.key()) { None } else { Some(facet.key()) })
        .child(words(caption, BODY, if on { t.ink } else { t.second }).w(0.0).grow(1.0).min_w(0.0).truncate())
        .child(chevron(t.second));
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
    let t = tone(k.dark);
    let input = panel_text_input(k, name, key, hint, edit, get);
    row()
        .h(30.0)
        .w(width)
        .px(8.0)
        .items_center()
        .radius(2.0)
        .border(1.0, if edit.focused { t.marker } else { t.outline })
        .child(col().w(0.0).grow(1.0).min_w(0.0).child(input))
}

fn panel_combo(
    s: &App,
    k: &Kit,
    name: &'static str,
    key: &'static str,
    hint: &'static str,
    edit: &TextEdit,
    get: fn(&mut App) -> Option<&mut TextEdit>,
    width: f32,
    menu_key: &'static str,
    options: Vec<String>,
    assignee: bool,
    layer: &mut Vec<El>,
) -> El {
    let t = tone(k.dark);
    let open = s.open_menu == Some(menu_key);
    let input = panel_text_input(k, name, key, hint, edit, get);
    let arrow = row()
        .key(format!("{key}-options"))
        .size(22.0, 26.0)
        .center()
        .radius(2.0)
        .hover_fill(t.ink.alpha(0.08))
        .role("button")
        .label(format!("Choose {name}"))
        .expanded(open)
        .focusable(true)
        .on_press(move |s: &mut App| s.open_menu = if s.open_menu == Some(menu_key) { None } else { Some(menu_key) })
        .child(chevron(t.second));
    let mut menu = Menu::new(format!("{menu_key}-menu")).trigger(arrow).open(open).on_close(|s: &mut App| s.open_menu = None);
    if open {
        if options.is_empty() {
            menu = menu.item(MenuItem::new("No loaded choices; type a value").key(format!("{menu_key}-none")).disabled(true));
        }
        for (i, value) in options.into_iter().enumerate() {
            let pick = value.clone();
            menu = menu.item(MenuItem::new(value).key(format!("{menu_key}-choice-{i}")).on_select_tx(move |s: &mut App, _: &mut Tx| {
                if assignee {
                    s.work_filter.assignee = TextEdit::new(pick.clone());
                } else {
                    s.work_filter.tag = TextEdit::new(pick.clone());
                }
                s.open_menu = None;
                s.apply_work_filter();
            }));
        }
    }
    let arrow = menu.build(k, layer);
    row()
        .h(30.0)
        .w(width)
        .pl(8.0)
        .pr(3.0)
        .gap(4.0)
        .items_center()
        .radius(2.0)
        .border(1.0, if edit.focused || open { t.marker } else { t.outline })
        .child(col().w(0.0).grow(1.0).min_w(0.0).child(input))
        .child(arrow)
}

fn panel_people(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let state = &s.work_filter.assignee_pick;
    let open = state.is_open();
    let query = state.search().text.trim().to_owned();
    let chosen = s.work_filter.assignee.text.trim().to_owned();
    let caption = if chosen.is_empty() { "Assigned to".to_owned() } else { chosen.clone() };
    let options: Vec<ComboboxOption> = s
        .work_filter_people(&query)
        .into_iter()
        .map(|(name, detail)| {
            let option = ComboboxOption::new(name.clone(), name);
            if detail.is_empty() { option } else { option.detail(detail) }
        })
        .collect();
    let trigger = row()
        .key("task-assignee")
        .h(30.0)
        .w(184.0)
        .px(8.0)
        .gap(6.0)
        .items_center()
        .radius(2.0)
        .border(1.0, if open { t.marker } else if !chosen.is_empty() { t.ink } else { t.outline })
        .hover_fill(t.ink.alpha(0.06))
        .role("button")
        .focusable(true)
        .label(format!("Filter by Assigned to: {caption}"))
        .child(words(caption, BODY, if chosen.is_empty() { t.second } else { t.ink }).w(0.0).grow(1.0).min_w(0.0).truncate())
        .child(chevron(t.second));
    let avatars: HashMap<String, rune::Image> = s.pictures();
    let kc = k.clone();
    let combo = Combobox::new("task-assignee", state, &options, |s: &mut App| &mut s.work_filter.assignee_pick)
        .label("Assigned to")
        .external_filter(true)
        .search_placeholder("Search people in this project")
        .search_label("Search people")
        .empty_message(s.work_filter_people_note(&query))
        .current((!chosen.is_empty()).then_some(chosen.as_str()))
        .trigger(trigger)
        .menu_width(380.0)
        .max_height(280.0)
        .on_search_change(|s: &mut App, query: &str, _: &mut Tx| s.work_filter_people_changed(query))
        .on_choose(|s: &mut App, id: &str, _: &mut Tx| {
            s.work_filter.assignee = TextEdit::new(id.to_owned());
            s.work_filter.assignee_pick.close();
            s.apply_work_filter();
        })
        .option_leading(move |option| {
            let label = option.label.as_str();
            if label.is_empty() {
                return None;
            }
            let key = format!("avatar:{}", label.trim().to_lowercase());
            Some(if let Some(image) = avatars.get(&key) {
                el().size(20.0, 20.0).radius(10.0).clip_rounded(10.0).a11y_hidden().pixels_fit(image.pixels(), rune::SurfaceFit::Fill)
            } else {
                avatar_fallback(&kc, label, 20.0)
            })
        });
    combo.build(k, layer)
}

fn active_filter_count(s: &App) -> usize {
    s.filters.values().map(BTreeSet::len).sum::<usize>() + usize::from(s.missing_plan) + usize::from(s.work_filter.active.is_some())
}

fn filter_panel(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let tags = s.choices(Facet::Tag);
    let mut fields = row()
        .w_full()
        .gap(8.0)
        .items_center()
        .flex_wrap()
        .child(panel_people(s, k, layer))
        .child(panel_menu(s, k, Facet::Kind, 164.0, layer))
        .child(panel_menu(s, k, Facet::State, 146.0, layer))
        .child(panel_menu(s, k, Facet::Sprint, 184.0, layer))
        .child(panel_combo(s, k, "Tags", "task-tag", "Tags", &s.work_filter.tag, |s| Some(&mut s.work_filter.tag), 176.0, "task-tag", tags, false, layer))
        .child(panel_input(k, "Title", "task-title", "Title contains", &s.work_filter.text, |s| Some(&mut s.work_filter.text), 176.0))
        .child(panel_menu(s, k, Facet::Account, 146.0, layer));
    if s.project.is_none() {
        fields = fields.child(panel_menu(s, k, Facet::Org, 146.0, layer));
    }
    let mut panel = col()
        .key("filter-panel")
        .w_full()
        .px(16.0)
        .py(10.0)
        .gap(8.0)
        .fill(t.panel)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
        .child(fields);
    if s.work_filter.running {
        panel = panel.child(words("Searching tasks in Azure DevOps.", BODY, t.second).key("task-filter-running"));
    }
    if let Some(error) = &s.work_filter.error {
        panel = panel.child(words(error.clone(), BODY, t.danger).key("task-filter-error").wrap());
    }
    let hint = if s.work_filter.running {
        "Searching configured projects.".to_owned()
    } else {
        "Assigned to, Tags and Title search every configured project.".to_owned()
    };
    let clear = pill(k, "Clear all", Look::Outline).disabled(!s.is_filtered()).on_press(|s: &mut App| s.clear_filters()).build(k).key("filter-clear");
    let apply = pill(k, "Apply", Look::Primary).disabled(s.work_filter.running).on_press(|s: &mut App| s.apply_work_filter()).build(k).key("task-filter-apply");
    panel.child(
        row()
            .w_full()
            .gap(8.0)
            .items_center()
            .child(words(hint, BODY, t.second).w(0.0).grow(1.0).min_w(0.0).truncate())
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
    let placeholder = hint_for(search_w, &["Title, person, ID or work item URL", "Title, person, ID or URL", "Title, ID or URL", "Search"]);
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
    let mut trailing = row().gap(8.0).items_center();
    if s.is_filtered() {
        trailing = trailing.child(pill(k, "Clear", Look::Outline).on_press(|s: &mut App| s.clear_filters()).build(k).key("clear-filters"));
    }
    let label = if count == 0 { "Filter work items".to_owned() } else { format!("Filter work items, {count} active") };
    let button = row()
        .key("task-filter")
        .h(28.0)
        .px(10.0)
        .gap(6.0)
        .items_center()
        .radius(2.0)
        .border(1.0, if count > 0 || open { t.ink } else { t.outline })
        .hover_fill(t.ink.alpha(0.06))
        .role("button")
        .label(label)
        .help("Filter work items")
        .focusable(true)
        .expanded(open)
        .on_press(|s: &mut App| s.toggle_work_filter())
        .child(icon(&icons::FILTER, 14.0).color(if count > 0 || open { t.ink } else { t.second }))
        .child(words(if count == 0 { "Filter".to_owned() } else { format!("Filter {count}") }, BODY, if count > 0 || open { t.ink } else { t.ink }));
    trailing = trailing.child(button);
    let bar = row()
        .key("filter-bar")
        .w_full()
        .h(44.0)
        .px(16.0)
        .gap(8.0)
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

pub fn no_account(k: &Kit) -> El {
    empty(k, "No account is on", "Add an Azure DevOps account, or enable a saved one.")
        .child(pill(k, "Open accounts", Look::Outline).on_press(|s: &mut App, tx: &mut Tx| s.open_accounts(tx)).build(k).key("open-accounts"))
}

fn list(s: &App, k: &Kit, width: f32) -> El {
    if s.needs_account() {
        return no_account(k);
    }
    if s.loading {
        return empty(k, "Reading work items", "The list shows when Azure DevOps answers.");
    }
    if s.visible.is_empty() {
        let hint = match (s.is_filtered(), s.project) {
            _ if s.is_lookup() => "This ID is not in your open items. The filters are already ignored.",
            (true, Some(_)) => "Clear a filter, or look in all projects.",
            (true, None) => "Clear a filter or search for another word.",
            (false, Some(_)) => "No open work item in this project is assigned to your accounts.",
            (false, None) => "No account returned a work item.",
        };
        let page = empty(k, "No work items", hint);
        if s.project.is_none() || s.is_lookup() {
            return page;
        }
        return page.child(pill(k, "Search all projects", Look::Outline).on_press(|s: &mut App| s.choose_project(ALL_PROJECTS)).build(k).key("all-projects"));
    }
    let room = width - 16.0;
    let tight = room < 460.0;
    let (org_w, id_w, type_w, title_min, assignee_w, state_w) = if tight { (84.0, 44.0, 110.0, 120.0, 150.0, 72.0) } else { (104.0, 56.0, 124.0, 140.0, 172.0, 88.0) };
    let core = id_w + type_w + assignee_w + title_min + if s.project.is_none() { org_w } else { 0.0 };
    let wide_missing = s.missing_plan && core + 236.0 <= room;
    let mut cols = vec![
        Col::new("id", "ID", id_w, 0),
        Col::new("type", "TYPE", type_w, 4),
        Col::new("title", "TITLE", 0.0, 0),
        Col::new("assignee", "ASSIGNEE", assignee_w, 3),
        Col::new("state", "STATE", state_w, 2),
        if s.missing_plan {
            Col::new("missing", "MISSING", if wide_missing { 236.0 } else if tight { 68.0 } else { 84.0 }, 0)
        } else {
            Col::new("changed", "CHANGED", if tight { 96.0 } else { 112.0 }, if tight { 3 } else { 1 })
        },
    ];
    if s.project.is_none() {
        cols.insert(0, Col::new("org", "ORG", org_w, 1));
    }
    grid::table(s, k, Screen::Work, grid::fit_with(cols, room, title_min).0, wide_missing)
}

pub fn empty(k: &Kit, title: &'static str, hint: &'static str) -> El {
    let t = tone(k.dark);
    col().w_full().grow(1.0).min_h(0.0).items_center().justify_center().gap(8.0).child(words(title, ITEM_TITLE, t.ink)).child(note(k, hint))
}

pub fn trouble_line(s: &App, k: &Kit) -> Option<El> {
    let t = tone(k.dark);
    let troubles = s.troubles();
    let first = troubles.iter().find(|t| t.red).or(troubles.first())?;
    let line = if troubles.len() == 1 { first.line.clone() } else { format!("{} errors. {}", troubles.len(), first.line) };
    let ink = if first.red { t.danger } else { t.second };
    Some(
        row()
            .key("sync-errors")
            .w(0.0)
            .grow(1.0)
            .min_w(0.0)
            .h_full()
            .gap(6.0)
            .items_center()
            .role("button")
            .label(line.clone())
            .help("Show the errors")
            .focusable(true)
            .hover_fill(t.ink.alpha(0.06))
            .on_press(|s: &mut App| s.show_errors = true)
            .child(dot(ink))
            .child(words(line, BODY, ink).w(0.0).grow(1.0).min_w(0.0).truncate()),
    )
}

fn sync(s: &App, k: &Kit, width: f32) -> El {
    let t = tone(k.dark);
    let mut bar = row().key("sync").w_full().h(28.0).px(16.0).gap(16.0).items_center().fill(t.panel).border_sides([1.0, 0.0, 0.0, 0.0], t.hairline);
    let mut orgs = s.choices(Facet::Org);
    if width < 760.0 && orgs.len() > 1 {
        bar = bar.child(row().gap(6.0).items_center().child(dot(t.active_dot)).child(words(format!("{} orgs loaded", orgs.len()), BODY, t.second)));
        orgs.clear();
    }
    for org in orgs {
        bar = bar.child(row().gap(6.0).items_center().child(dot(t.active_dot)).child(words(s.loaded_line(&org), BODY, t.second)));
    }
    bar = bar.child(trouble_line(s, k).unwrap_or_else(|| row().grow(1.0)));
    if let Some(active) = &s.work_filter.active {
        bar = bar.child(words(format!("Filter: {active}"), BODY, t.ink).key("task-filter-summary").truncate());
    }
    if s.ignores_filters() {
        bar = bar.child(words("Filters ignored for this ID", BODY, t.ink).key("filters-ignored"));
    }
    let edited = s.edited_keys().len();
    if edited > 0 {
        let caption = if edited == 1 { "1 item with unsent changes".to_owned() } else { format!("{edited} items with unsent changes") };
        bar = bar.child(
            row()
                .key("show-unsent")
                .h(24.0)
                .px(6.0)
                .gap(6.0)
                .items_center()
                .radius(2.0)
                .border(1.0, if s.only_edited { t.ink } else { Color::TRANSPARENT })
                .hover_fill(t.ink.alpha(0.06))
                .role("checkbox")
                .checked(s.only_edited)
                .label(caption.clone())
                .help("Show only the items with unsent changes")
                .focusable(true)
                .on_press(|s: &mut App| s.show_edited())
                .child(dot(t.marker))
                .child(words(caption, BODY, t.ink)),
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
            bar = bar.child(words(line, BODY, if s.stale_at.is_some() { t.ink } else { t.second }).key("synced"));
        }
    }
    bar.child(words(format!("{} of {}", s.visible.len(), s.in_scope), DATA, t.second))
}

pub fn blocks(s: &App, k: &Kit, source: &str) -> El {
    let t = tone(k.dark);
    let mut out = col().w_full().gap(6.0);
    for block in html::blocks(source) {
        out = out.child(match block {
            Block::Heading(content) => words(content, rune::TextStyle { weight: 600.0, ..BODY_LONG }, t.ink).wrap().selectable(true),
            Block::Paragraph(content) => words(content, BODY_LONG, t.ink).wrap().selectable(true),
            Block::Bullet(content) => row()
                .w_full()
                .gap(8.0)
                .child(row().h(20.0).items_center().child(el().size(4.0, 4.0).radius(2.0).fill(t.second)))
                .child(col().grow(1.0).min_w(0.0).child(words(content, BODY_LONG, t.ink).wrap().selectable(true))),
            Block::Image(src, alt) => match s.picture(&src) {
                Some(image) => crate::parts::picture(image, 640.0, 420.0, &alt),
                None => note(k, format!("Picture{}{alt}", if alt.is_empty() { "" } else { ": " })),
            },
            Block::Row(cells) => {
                let mut line = row().w_full().border_sides([0.0, 0.0, 1.0, 0.0], t.hairline).py(4.0).gap(8.0);
                for cell in cells {
                    line = line.child(col().w(0.0).grow(1.0).min_w(0.0).child(words(cell, BODY, t.ink).wrap()));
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
        let shown = if edit.text.is_empty() { "Not set".to_owned() } else { edit.text.clone() };
        return fact(k, name, value(shown, BODY, tone(k.dark).ink));
    }
    let problem = draft.problem_in(which, s.today);
    let hint = s.suggested_remaining().filter(|_| which == Field::Remaining).map_or("Not set".to_owned(), |hours| format!("{hours}: Tab uses the estimate"));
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
    let mut control = col().w_full().gap(2.0).child(field(k, edit.focused, input));
    if let Some(problem) = problem {
        control = control.child(col().w_full().px(6.0).child(words(problem, BODY, tone(k.dark).danger).key(format!("{key}-problem")).w_full().wrap()));
    }
    fact(k, name, control)
}

fn state_menu(s: &App, k: &Kit, index: usize, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let Some(draft) = &s.draft else { return col() };
    if !s.can_write() {
        return row().px(6.0).child(status(k, &draft.state));
    }
    let open = s.open_menu == Some("state");
    let trigger = row()
        .key("state-menu")
        .w_full()
        .h(28.0)
        .px(6.0)
        .gap(6.0)
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.outline)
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
            menu = menu.item(MenuItem::new(&name).key(format!("state-{name}")).checked(draft.state == name).on_select_tx(move |s: &mut App, _: &mut Tx| {
                if let Some(draft) = &mut s.draft {
                    draft.state.clone_from(&wanted);
                }
                s.open_menu = None;
            }));
        }
        if !s.knows_states(index) {
            menu = menu.item(MenuItem::new(if s.states_problem(index).is_some() { "The states were not read. Open this menu again." } else { "Reading the allowed states" }).key("state-wait").disabled(true));
        }
    }
    let menu = menu.build(k, layer);
    match s.states_problem(index) {
        Some(problem) if !s.knows_states(index) => col().w_full().gap(2.0).child(menu).child(words(problem.clone(), BODY, t.danger).key("states-problem").wrap()),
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
        .child(words(id, DATA, t.ink))
}

fn extra(s: &App, k: &Kit, at: usize, extra: &Extra, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let shown = |name: String, body: El| row().w_full().min_h(28.0).gap(12.0).items_center().child(col().w(128.0).child(label(name, t.second).wrap())).child(col().w(0.0).grow(1.0).min_w(0.0).child(body));
    if !s.can_write() {
        return shown(extra.name.clone(), value(if extra.value.is_empty() { "Not set".to_owned() } else { extra.value.clone() }, BODY, t.ink));
    }
    if !extra.allowed.is_empty() {
        return shown(extra.name.clone(), chooser(s, k, Slot::Extra(at), layer));
    }
    let blank = TextEdit::new(extra.value.clone());
    let edit = s.draft.as_ref().and_then(|d| d.lines.get(&extra.field)).map_or(&blank, |l| &l.edit);
    let input = TextInput::new(edit).plain().width(None).label(extra.name.clone()).placeholder("Not set").on_edit_opt(move |s: &mut App| s.extra_edit(at)).on_key(App::on_confirm_key).build(k).key(format!("extra-{at}"));
    shown(extra.name.clone(), field(k, edit.focused, input))
}

fn parent_fact(s: &App, k: &Kit, index: usize, layer: &mut Vec<El>, preview: bool) -> Option<El> {
    let t = tone(k.dark);
    let key = s.item_key(index);
    let target = s.details.get(&key).and_then(|d| d.parent.clone());
    let open = |target: &ItemRef, label: String| {
        let target = target.clone();
        pill(k, "Open", Look::Outline)
            .help(format!("Open parent {label}"))
            .on_press(move |s: &mut App, _: &mut rune::Tx| s.follow(&target))
            .build(k)
            .key("parent")
    };
    if s.can_write() {
        let mut control = row().w_full().gap(8.0).items_center().child(col().w(0.0).grow(1.0).min_w(0.0).child(chooser(s, k, Slot::Parent, layer)));
        if !preview && let Some(target) = target {
            control = control.child(open(&target, format!("{} {}", target.id, target.title)));
        }
        Some(fact(k, "Parent", control))
    } else {
        let label = target.as_ref().map_or_else(|| "No parent".to_owned(), |p| format!("{} {}", p.id, p.title));
        let mut control = row().w_full().gap(8.0).items_center().child(col().w(0.0).grow(1.0).min_w(0.0).child(value(label.clone(), BODY, t.ink)));
        if !preview && let Some(target) = target {
            control = control.child(open(&target, label));
        }
        Some(fact(k, "Parent", control))
    }
}

fn more_facts(s: &App, k: &Kit, index: usize, facts: El, layer: &mut Vec<El>, preview: bool) -> El {
    let t = tone(k.dark);
    let item = &s.items[index];
    let mut facts = facts;
    if s.can_write() {
        let have = s.draft.as_ref().map(|d| d.tags.clone()).unwrap_or_default();
        facts = facts
            .child(fact(k, "Priority", chooser(s, k, Slot::Priority, layer)))
            .child(fact(k, "Area", chooser(s, k, Slot::Area, layer)));
        if let Some(parent) = parent_fact(s, k, index, layer, preview) {
            facts = facts.child(parent);
        }
        facts = facts.child(fact(k, "Tags", tags(s, k, Slot::Tag, &have, layer)));
    } else {
        let or = |text: String| if text.is_empty() { "Not set".to_owned() } else { text };
        facts = facts
            .child(fact(k, "Priority", value(or(item.priority.map(|p| p.to_string()).unwrap_or_default()), BODY, t.ink)))
            .child(fact(k, "Area", value(item.area.clone(), BODY, t.ink)));
        if let Some(parent) = parent_fact(s, k, index, layer, preview) {
            facts = facts.child(parent);
        }
        facts = facts.child(fact(k, "Tags", value(or(item.tags.clone()), BODY, t.ink)));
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
    if preview && s.can_write() {
        facts = facts.child(line(s, k, "Title", "edit-title", Field::Title));
    }
    facts = facts.child(fact(k, "State", state_menu(s, k, index, layer)));
    facts = if s.can_write() {
        facts.child(fact(k, "Assignee", chooser(s, k, Slot::Assignee, layer))).child(fact(k, "Sprint", chooser(s, k, Slot::Sprint, layer)))
    } else {
        facts.child(fact(k, "Assignee", row().w_full().min_w(0.0).px(6.0).child(person_avatar_fit(s, k, &person, BODY, t.ink, 24.0)))).child(fact(k, "Sprint", value(item.iteration.clone(), BODY, t.ink)))
    };
    facts = facts
        .child(line(s, k, "Remaining", "edit-remaining", Field::Remaining))
        .child(line(s, k, "Estimate", "edit-estimate", Field::Estimate))
        .child(line(s, k, "Start date", "edit-start", Field::Start))
        .child(line(s, k, "Finish date", "edit-finish", Field::Finish));
    if !preview {
        return more_facts(s, k, index, facts, layer, preview);
    }
    facts.child(fact(k, "Children", value(children, BODY, t.ink)))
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
    words(state, BODY, if problem.is_some() { t.danger } else { t.second }).key("pending")
}

pub fn review_button(s: &App, k: &Kit) -> El {
    review_button_named(s, k, "Review changes")
}

fn review_button_named(s: &App, k: &Kit, name: &str) -> El {
    pill(k, name, Look::Primary).disabled(!s.can_review()).on_press(|s: &mut App| s.open_review()).build(k).key("review-changes")
}

pub fn delete_button(s: &App, k: &Kit) -> El {
    pill(k, "Delete", Look::Danger).disabled(!s.can_write()).on_press(|s: &mut App| s.open_delete()).build(k).key("delete-item")
}

pub fn more_menu(s: &App, k: &Kit, _with_open: bool, layer: &mut Vec<El>) -> El {
    let open = s.open_menu == Some("more-actions");
    let trigger = pill(k, "More", Look::Outline)
        .help("More actions")
        .on_press(|s: &mut App| s.open_menu = if s.open_menu == Some("more-actions") { None } else { Some("more-actions") })
        .build(k)
        .key("more-actions")
        .expanded(open);
    let menu = Menu::new("more-menu").trigger(trigger).open(open).on_close(|s: &mut App| s.open_menu = None);
    menu.item(MenuItem::new("Copy link").key("copy-link").shortcut(copy_key()).on_select_tx(|s: &mut App, tx: &mut Tx| {
        s.open_menu = None;
        s.copy_link(tx);
    }))
    .item(MenuItem::new("Delete").key("delete-item").danger(true).aria_disabled(!s.can_write() || s.current_item_unready()).on_select_tx(|s: &mut App, _: &mut Tx| {
        s.open_menu = None;
        if !s.current_item_unready() {
            s.open_delete();
        }
    }))
    .build(k, layer)
}

pub fn detail(s: &App, k: &Kit, width: f32, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let pane = col().key("detail").h_full().fill(t.panel);
    let Some(index) = s.selected_index() else {
        return pane.child(empty(k, "No item selected", "Select a row to read it. Press Enter to open it."));
    };
    let item = &s.items[index];
    let open = pill(k, "Open", Look::Outline)
        .help("Open on its own screen (Enter)")
        .on_press(|s: &mut App, tx: &mut Tx| {
            if let Some(index) = s.selected_index() {
                s.open_item(index);
                s.focus_screen(tx);
            }
        })
        .build(k)
        .key("open-item");
    let head = row()
        .w_full()
        .gap(8.0)
        .items_center()
        .child(words(item.org.clone(), DATA, t.second).truncate())
        .child(id_button(s, k, index, "detail-id"))
        .child(kind_chip(k, item.kind.clone()))
        .child(row().grow(1.0))
        .children((width >= 400.0).then(|| words(format!("rev {}", item.rev), DATA, t.second)))
        .child(open);
    let body = col()
        .key(format!("detail-body-{}", s.item_key(index)))
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(rune::ScrollSpec { stick_bottom: false })
        .role("region")
        .label("Work item detail")
        .px(16.0)
        .py(12.0)
        .gap(12.0)
        .child(head)
        .child(words(item.title.clone(), ITEM_TITLE, t.ink).key("detail-title").wrap().selectable(true))
        .children((s.home == Screen::Sprint && item.kind != "Task").then(|| {
            row().w_full().child(
                pill(k, "Add task", Look::Outline)
                    .help("Add a task to this story (A)")
                    .on_press(|s: &mut App, tx: &mut Tx| s.start_new_item(tx))
                    .build(k)
                    .key("add-task"),
            )
        }))
        .child(facts(s, k, index, true, layer))
        .child(rule(k))
        .child(text::body(s, k, Body::Description, "description", &item.description_html, 12, layer))
        .child(rule(k))
        .child(text::body(s, k, Body::Criteria, "criteria", &item.acceptance_html, 12, layer));
    let note = s.is_outside().then(|| row().key("not-in-filter").gap(6.0).items_center().child(dot(t.marker)).child(words("Not in this filter", BODY, t.ink)));
    let foot = col()
        .w_full()
        .px(16.0)
        .py(10.0)
        .gap(8.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.hairline)
        .children(note)
        .child(pending(s, k));
    let review = if width < 310.0 { review_button_named(s, k, "Review") } else { review_button(s, k) };
    let actions = row().w_full().gap(8.0).child(row().grow(1.0)).child(review);
    let actions = if width >= 400.0 { actions.child(delete_button(s, k)) } else { actions.child(more_menu(s, k, true, layer)) };
    pane.child(body).child(foot.child(actions))
}

pub fn view(s: &App, k: &Kit, window: f32, layer: &mut Vec<El>) -> El {
    let span = window - s.rail_w();
    let width = span - 1.0 - panes::shown(s, Pane::Preview, window, span);
    let left = col().key("work-list").h_full().child(filters(s, k, width, layer)).child(rule(k)).child(list(s, k, width)).child(sync(s, k, width));
    let pane = panes::shown(s, Pane::Preview, window, span);
    let body = panes::split(s, k, Pane::Preview, window, span, left, detail(s, k, pane, layer));
    let t = tone(k.dark);
    let foot = row()
        .key("work-foot")
        .w_full()
        .h(28.0)
        .px(16.0)
        .items_center()
        .fill(t.panel)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.hairline)
        .child(row().grow(1.0))
        .child(crate::account_button(s, k));
    col().key("work").w_full().grow(1.0).min_h(0.0).child(body).child(foot)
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
    let line = words(content.to_owned(), BODY, t.ink).wrap().text_highlights(ranges.iter().map(|r| TextHighlight::new(r.clone(), shade).radius(2.0)));
    if mark == Mark::Removed { line.strikes(ranges.iter().map(|r| (r.start, r.end, Some(t.danger)))) } else { line }
}

fn cell(content: El) -> El {
    col().w(0.0).grow(1.0).min_w(0.0).child(content)
}

fn text_changes(k: &Kit, old: &str, new: &str) -> El {
    let t = tone(k.dark);
    let mut out = col().w_full();
    for line in changes::lines(old, new) {
        let base = row().w_full().px(8.0).py(3.0).gap(8.0);
        let sign = |mark: &'static str, ink| row().w(10.0).child(words(mark, DATA, ink));
        out = out.child(match line {
            Line::Folded(count) => base.fill(t.panel).child(sign(" ", t.second)).child(words(format!("{count} lines without a change"), BODY, t.second)),
            Line::Same(text) => base.child(sign(" ", t.second)).child(cell(words(text, BODY, t.second).wrap())),
            Line::Removed(text, ranges) => base.fill(ground(k, Mark::Removed, false)).child(sign("\u{2212}", t.ink)).child(cell(marked(k, &text, Mark::Removed, &ranges))),
            Line::Added(text, ranges) => base.fill(ground(k, Mark::Added, false)).child(sign("+", t.ink)).child(cell(marked(k, &text, Mark::Added, &ranges))),
        });
    }
    out
}

const FIELD_W: f32 = 112.0;

fn change_key(change: &Change) -> String {
    format!("change-{}", change.field.to_lowercase().replace(' ', "-"))
}

fn name_cell(k: &Kit, change: &Change) -> El {
    let t = tone(k.dark);
    let name = col().w(FIELD_W).gap(4.0).items_start().child(words(change.field.clone(), BODY, t.ink));
    if change.server.is_some() && change.mine { name.child(words("Both changed", BODY, t.danger).key("both")) } else { name }
}

fn short_change(k: &Kit, change: &Change, conflict: bool) -> El {
    let t = tone(k.dark);
    let (gone, added) = changes::words(&change.old, &change.new);
    let after = |new: &str, ranges: &[std::ops::Range<usize>]| {
        if new.is_empty() { cell(words("Empty", BODY, t.ink)) } else { cell(marked(k, new, Mark::Added, ranges)) }
    };
    let quiet = || cell(words("\u{2013}", BODY, t.second).label("No change"));
    let before = if change.old.is_empty() {
        cell(words("Empty", BODY, t.second))
    } else if conflict {
        cell(words(change.old.clone(), BODY, t.second).wrap())
    } else {
        cell(marked(k, &change.old, Mark::Removed, &gone))
    };
    let mut line = row().key(change_key(change)).w_full().py(8.0).gap(12.0).border_sides([0.0, 0.0, 1.0, 0.0], t.hairline).child(name_cell(k, change)).child(before);
    if conflict {
        line = line.child(match &change.server {
            Some(server) => after(server, &changes::words(&change.old, server).1),
            None => quiet(),
        });
    }
    let line = line.child(if change.mine { after(&change.new, &added) } else { quiet() });
    if conflict { line } else { line.child(drop_button(k, change)) }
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
        .child(words("\u{00D7}", BODY_LONG, t.second))
}

fn long_change(k: &Kit, change: &Change) -> El {
    let t = tone(k.dark);
    let mut out = col().key(change_key(change)).w_full().py(8.0).gap(6.0).border_sides([0.0, 0.0, 1.0, 0.0], t.hairline).child(if change.server.is_none() { row().w_full().child(name_cell(k, change).grow(1.0)).child(drop_button(k, change)) } else { name_cell(k, change).w_full() });
    if let Some(server) = &change.server {
        out = out.child(words("On server", BODY, t.second)).child(text_changes(k, &change.old, server));
        if change.mine {
            out = out.child(words("Your draft", BODY, t.second));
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
    let Some(item) = s.index_of(&review.item).map(|i| &s.items[i]) else { return };
    let expired = s.review_expired();
    let conflict = review.conflict.is_some();
    let heading = |content: &'static str| col().w(0.0).grow(1.0).child(label(content, t.second));
    let mut head = row().w_full().gap(12.0).h(24.0).items_center().border_sides([0.0, 0.0, 1.0, 0.0], t.outline).child(row().w(FIELD_W).child(label("Field", t.second))).child(heading("Old"));
    if conflict {
        head = head.child(heading("On server"));
    }
    let head = head.child(heading(if conflict { "Your draft" } else { "New" })).children((!conflict).then(|| row().w(24.0)));
    let (long, short): (Vec<&Change>, Vec<&Change>) = review.changes.iter().partition(|c| is_long(&c.field));
    let mut body = col()
        .key("review-body")
        .w_full()
        .px(20.0)
        .pb(20.0)
        .gap(12.0)
        .child(who(s, k, &[(item.org.clone(), item.project.clone())], false))
        .child(words(format!("{} {} · {} · rev {}", item.org, item.id, item.title, item.rev), BODY, t.second).wrap())
        .children(snag(s, k));
    if let Some(rev) = review.conflict {
        let by = review.by.clone().unwrap_or("Someone".into());
        body = body.child(words(format!("Nothing was sent. {by} saved rev {rev} while you edited. Your draft is safe."), BODY, t.danger).key("conflict").wrap());
    } else if expired {
        body = body.child(words("This review is older than 15 minutes. Build it again before you send it.", BODY, t.danger).key("expired").wrap());
    }
    let mut table = col().w_full();
    if !short.is_empty() {
        table = table.child(head).children(short.into_iter().map(|c| short_change(k, c, conflict)));
    }
    let body = body.child(table.children(long.into_iter().map(|c| long_change(k, c))));
    let cancel = pill(k, "Cancel", Look::Outline).disabled(s.is_sending()).on_press(|s: &mut App| s.close_review()).build(k).key("review-cancel").autofocus();
    let send = if conflict {
        pill(k, "Review on new revision", Look::Primary).on_press(|s: &mut App| s.rebase_review()).build(k).key("review-rebase")
    } else if expired {
        pill(k, "Build review again", Look::Primary).on_press(|s: &mut App| s.open_review()).build(k).key("review-rebuild")
    } else {
        let name = if s.out.unsure.is_some() { "Check and send" } else { "Update" };
        never_enter(pill(k, &format!("{name} {}  {}", item.id, send_key()), Look::Primary).disabled(!s.may_send(&item.org, &item.project, false)).on_press(|s: &mut App, tx: &mut Tx| s.send_review(tx)).build(k).key("review-confirm"))
    };
    let foot = row().w_full().gap(8.0).items_center().child(mark(s, k)).child(row().grow(1.0)).child(cancel).child(send);
    Dialog::new("review", "REVIEW CHANGES").open(true).width(if conflict { 880.0 } else { 720.0 }).fit().body_scrollable(true).child(body).footer(foot).on_close(|s: &mut App| s.close_review()).build(k, layer);
}

pub fn errors_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    if !s.show_errors {
        return;
    }
    let t = tone(k.dark);
    let mut body = col().key("errors-body").w_full().px(20.0).pb(20.0);
    for (i, trouble) in s.troubles().into_iter().enumerate() {
        let ink = if trouble.red { t.danger } else { t.ink };
        let mut head = row().w_full().gap(8.0).items_center().child(dot(if trouble.red { t.danger } else { t.second })).child(words(trouble.line, BODY, ink).w(0.0).grow(1.0).min_w(0.0).wrap().selectable(true));
        if !trouble.org.is_empty() {
            let org = trouble.org.clone();
            head = head.child(pill(k, "Open token page", Look::Outline).on_press(move |s: &mut App, tx: &mut Tx| s.browse_tokens(&org, tx)).build(k).key(format!("error-token-{i}")));
        }
        head = head.child(pill(k, if s.refreshing { "Reading" } else { "Retry" }, Look::Outline).disabled(s.refreshing).on_press(|s: &mut App| s.sync_now()).build(k).key(format!("error-retry-{i}")));
        let mut entry = col().key(format!("error-{i}")).w_full().py(8.0).gap(4.0).border_sides([0.0, 0.0, 1.0, 0.0], t.hairline).child(head);
        if !trouble.org.is_empty() {
            let last = s.last_read(&trouble.org).map_or("No complete read yet.".to_owned(), |at| format!("Last complete read: {at}."));
            entry = entry.child(words(last, BODY, t.second).key(format!("error-last-{i}")));
        }
        for detail in trouble.details {
            entry = entry.child(words(detail, BODY, t.second).wrap().selectable(true));
        }
        body = body.child(entry);
    }
    let foot = row().w_full().child(row().grow(1.0)).child(pill(k, "Close", Look::Outline).on_press(|s: &mut App| s.show_errors = false).build(k).key("errors-close"));
    Dialog::new("errors", "CONNECTION ERRORS").open(true).width(640.0).fit().body_scrollable(true).child(body).footer(foot).on_close(|s: &mut App| s.show_errors = false).build(k, layer);
}

pub fn delete_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let t = tone(k.dark);
    let Some(dialog) = &s.delete else { return };
    let Some(index) = s.index_of(&dialog.item) else { return };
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
        .px(20.0)
        .pb(20.0)
        .gap(12.0)
        .child(who(s, k, &[(item.org.clone(), item.project.clone())], false))
        .children(snag(s, k))
        .child(
            col()
                .w_full()
                .child(fact(k, "ID", value(id.clone(), DATA, t.ink)))
                .child(fact(k, "Type", row().w_full().min_w(0.0).px(6.0).child(kind_chip(k, item.kind.clone()))))
                .child(fact(k, "Title", value(item.title.clone(), BODY, t.ink)))
                .child(fact(k, "Children", value(children, BODY, t.ink))),
        )
        .child(note(k, "The item goes to the Azure DevOps Recycle Bin. You can restore it. This app never deletes for good."))
        .child(col().w_full().gap(4.0).child(words(format!("Type {id} to confirm"), BODY, t.ink)).child(field(k, dialog.typed.focused, input)));
    let foot = row()
        .w_full()
        .gap(8.0)
        .items_center()
        .child(mark(s, k))
        .child(row().grow(1.0))
        .child(pill(k, "Cancel", Look::Outline).disabled(s.is_sending()).on_press(|s: &mut App| s.close_delete()).build(k).key("delete-cancel"))
        .child(never_enter(pill(k, &format!("Delete {id}"), Look::Danger).disabled(!s.can_delete() || !s.may_send(&item.org, &item.project, false)).on_press(|s: &mut App| s.confirm_delete()).build(k).key("delete-confirm")));
    Dialog::new("delete", "DELETE WORK ITEM").open(true).width(520.0).fit().body_scrollable(true).child(body).footer(foot).on_close(|s: &mut App| s.close_delete()).build(k, layer);
}
