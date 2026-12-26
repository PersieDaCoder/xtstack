use rune::{Color, El, TextEdit, TextHighlight, Tx, col, el, row};
use rune_kit::{Dialog, Kit, Menu, MenuItem, TextInput};

use crate::app::{ALL_PROJECTS, App, Body, Change, DELETE_KEY, Extra, FACETS, Facet, Field, Pane, RAIL_W, SEARCH_KEY, Screen, Slot, is_long};
use crate::changes::{self, Line};
use crate::choose::{chooser, tags};
use crate::grid::{self, Col, fit};
use crate::html::{self, Block};
use crate::panes;
use crate::parts::{Look, chevron, chip, copy_key, dot, fact, field, label, never_enter, note, pill, rule, send_key, status, value, words};
use crate::send::{mark, snag, who};
use crate::text;
use crate::theme::{BODY, BODY_LONG, DATA, ITEM_TITLE, diff_grounds, tone};

fn chip_width(caption: &str, chevron: bool) -> f32 {
    rune::text::measure(caption, &[], BODY, None).0.ceil() + if chevron { 36.0 } else { 18.0 }
}

fn chip_shell(k: &Kit, key: &'static str, caption: String, on: bool, open: bool) -> El {
    let t = tone(k.dark);
    row()
        .key(key)
        .h(28.0)
        .px(8.0)
        .gap(6.0)
        .items_center()
        .radius(2.0)
        .border(1.0, if on { t.ink } else { t.outline })
        .hover_fill(t.ink.alpha(0.06))
        .role("button")
        .focusable(true)
        .expanded(open)
        .on_press(move |s: &mut App| s.open_menu = if s.open_menu == Some(key) { None } else { Some(key) })
        .child(words(caption, BODY, if on { t.ink } else { t.second }))
        .child(chevron(t.second))
}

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

fn filter_chip(s: &App, k: &Kit, facet: Facet, layer: &mut Vec<El>) -> El {
    let caption = facet_caption(s, facet);
    let open = s.open_menu == Some(facet.key());
    let trigger = chip_shell(k, facet.key(), caption.clone(), s.filters.contains_key(&facet), open).label(format!("Filter by {caption}"));
    facet_menu(s, facet, trigger, open).build(k, layer)
}

fn more_chip(s: &App, k: &Kit, hidden: &[Facet], layer: &mut Vec<El>) -> El {
    let set = hidden.iter().filter(|f| s.filters.contains_key(f)).count();
    let caption = if set == 0 { "More".to_owned() } else { format!("More: {set}") };
    let inside = hidden.iter().copied().find(|f| s.open_menu == Some(f.key()));
    let open = inside.is_some() || s.open_menu == Some("filter-more");
    let trigger = chip_shell(k, "filter-more", caption, set > 0, open).label("More filters");
    if let Some(facet) = inside {
        return facet_menu(s, facet, trigger, true).build(k, layer);
    }
    let mut menu = Menu::new("filter-more-menu").trigger(trigger).open(open).on_close(|s: &mut App| {
        if s.open_menu == Some("filter-more") {
            s.open_menu = None;
        }
    });
    for &facet in hidden {
        menu = menu.item(MenuItem::new(facet_caption(s, facet)).key(format!("more-{}", facet.label().to_lowercase())).on_select_tx(move |s: &mut App, _: &mut Tx| s.open_menu = Some(facet.key())));
    }
    menu.build(k, layer)
}

fn plan_caption(s: &App) -> String {
    if s.in_plan_gap == 0 { "Missing plan".into() } else { format!("Missing plan {}", s.in_plan_gap) }
}

const SEARCH_W: f32 = 250.0;
const SEARCH_MIN: f32 = 130.0;

fn filters(s: &App, k: &Kit, width: f32, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let input = TextInput::new(&s.search)
        .plain()
        .width(None)
        .placeholder("Title, person, ID or work item URL")
        .label("Search work items")
        .on_edit(|s: &mut App| &mut s.search)
        .on_change(|s: &mut App, _| s.refilter())
        .on_key_preview(|s: &mut App, ev, tx| s.search_key(ev, tx))
        .build(k)
        .key(SEARCH_KEY);
    let mut shown: Vec<Facet> = FACETS.into_iter().filter(|f| *f != Facet::Org || s.project.is_none()).collect();
    let clear = if s.is_filtered() { 78.0 } else { 0.0 };
    let need = |shown: &[Facet], hidden: usize| {
        let chips: f32 = shown.iter().map(|f| chip_width(&facet_caption(s, *f), true) + 8.0).sum();
        let more = if hidden > 0 { chip_width("More: 2", true) + 8.0 } else { 0.0 };
        chips + more + chip_width(&plan_caption(s), false) + 8.0 + clear
    };
    let room = width - 32.0;
    let mut hidden = Vec::new();
    for facet in [Facet::Person, Facet::Tag, Facet::Account, Facet::Org, Facet::Kind, Facet::State] {
        if room - need(&shown, hidden.len()) >= SEARCH_MIN {
            break;
        }
        if let Some(at) = shown.iter().position(|f| *f == facet) {
            hidden.push(shown.remove(at));
        }
    }
    let search_w = (room - need(&shown, hidden.len())).clamp(80.0, SEARCH_W);
    let search = field(k, s.search.focused, input).w(search_w).clip_x();
    let mut bar = row().key("filters").w_full().h(44.0).px(16.0).gap(8.0).items_center().clip_x().child(search);
    for facet in shown {
        bar = bar.child(filter_chip(s, k, facet, layer));
    }
    let on = s.missing_plan;
    bar = bar.child(
        row()
            .key("filter-missing")
            .h(28.0)
            .px(8.0)
            .items_center()
            .radius(2.0)
            .border(1.0, if on { t.ink } else { t.outline })
            .hover_fill(t.ink.alpha(0.06))
            .role("checkbox")
            .checked(on)
            .label(plan_caption(s))
            .help("No remaining work, estimate, start date or finish date")
            .focusable(true)
            .on_press(|s: &mut App| {
                s.missing_plan = !s.missing_plan;
                s.refilter();
            })
            .child(words(plan_caption(s), BODY, if on { t.ink } else { t.second })),
    );
    if !hidden.is_empty() {
        bar = bar.child(more_chip(s, k, &hidden, layer));
    }
    if s.is_filtered() {
        bar = bar.child(pill(k, "Clear", Look::Outline).on_press(|s: &mut App| s.clear_filters()).build(k).key("clear-filters"));
    }
    bar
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
    let mut cols = vec![
        Col::new("id", "ID", 64.0, 0),
        Col::new("type", "TYPE", 92.0, 4),
        Col::new("title", "TITLE", 0.0, 0),
        Col::new("state", "STATE", 104.0, 2),
        if s.missing_plan { Col::new("missing", "MISSING", 236.0, 1) } else { Col::new("changed", "CHANGED", 112.0, 1) },
    ];
    if s.project.is_none() {
        cols.insert(0, Col::new("org", "ORG", 112.0, 3));
    }
    grid::table(s, k, Screen::Work, fit(cols, width - 16.0).0)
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

pub fn open_in_ado(k: &Kit, key: &'static str) -> El {
    pill(k, "Open in ADO", Look::Outline)
        .on_press(|s: &mut App, tx: &mut Tx| {
            s.browse_item(tx);
        })
        .build(k)
        .key(key)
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
    let shown = |name: String, body: El| row().w_full().min_h(28.0).gap(12.0).items_center().child(col().w(96.0).child(label(name, t.second).wrap())).child(col().w(0.0).grow(1.0).min_w(0.0).child(body));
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

fn more_facts(s: &App, k: &Kit, index: usize, facts: El, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let item = &s.items[index];
    let mut facts = facts;
    if s.can_write() {
        let have = s.draft.as_ref().map(|d| d.tags.clone()).unwrap_or_default();
        facts = facts
            .child(fact(k, "Priority", chooser(s, k, Slot::Priority, layer)))
            .child(fact(k, "Area", chooser(s, k, Slot::Area, layer)))
            .child(fact(k, "Parent", chooser(s, k, Slot::Parent, layer)))
            .child(fact(k, "Tags", tags(s, k, Slot::Tag, &have, layer)));
    } else {
        let or = |text: String| if text.is_empty() { "Not set".to_owned() } else { text };
        facts = facts
            .child(fact(k, "Priority", value(or(item.priority.map(|p| p.to_string()).unwrap_or_default()), BODY, t.ink)))
            .child(fact(k, "Area", value(item.area.clone(), BODY, t.ink)))
            .child(fact(k, "Tags", value(or(item.tags.clone()), BODY, t.ink)));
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
        facts.child(fact(k, "Assignee", value(person, BODY, t.ink))).child(fact(k, "Sprint", value(item.iteration.clone(), BODY, t.ink)))
    };
    facts = facts
        .child(line(s, k, "Remaining", "edit-remaining", Field::Remaining))
        .child(line(s, k, "Estimate", "edit-estimate", Field::Estimate))
        .child(line(s, k, "Start date", "edit-start", Field::Start))
        .child(line(s, k, "Finish date", "edit-finish", Field::Finish));
    if !preview {
        return more_facts(s, k, index, facts, layer);
    }
    facts.child(fact(k, "Children", value(children, BODY, t.ink))).child(fact(k, "Read as", value(item.account.clone(), BODY, t.ink)))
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
    pill(k, "Review changes", Look::Primary).disabled(!s.can_review()).on_press(|s: &mut App| s.open_review()).build(k).key("review-changes")
}

pub fn delete_button(s: &App, k: &Kit) -> El {
    pill(k, "Delete", Look::Danger).disabled(!s.can_write()).on_press(|s: &mut App| s.open_delete()).build(k).key("delete-item")
}

pub fn more_menu(s: &App, k: &Kit, with_open: bool, layer: &mut Vec<El>) -> El {
    let open = s.open_menu == Some("more-actions");
    let trigger = pill(k, "More", Look::Outline)
        .help("More actions")
        .on_press(|s: &mut App| s.open_menu = if s.open_menu == Some("more-actions") { None } else { Some("more-actions") })
        .build(k)
        .key("more-actions")
        .expanded(open);
    let mut menu = Menu::new("more-menu").trigger(trigger).open(open).on_close(|s: &mut App| s.open_menu = None);
    if with_open {
        menu = menu.item(MenuItem::new("Open in ADO").key("ado-item").on_select_tx(|s: &mut App, tx: &mut Tx| {
            s.open_menu = None;
            s.browse_item(tx);
        }));
    }
    menu.item(MenuItem::new("Copy link").key("copy-link").shortcut(copy_key()).on_select_tx(|s: &mut App, tx: &mut Tx| {
        s.open_menu = None;
        s.copy_link(tx);
    }))
    .item(MenuItem::new("Delete").key("delete-item").danger(true).aria_disabled(!s.can_write()).on_select_tx(|s: &mut App, _: &mut Tx| {
        s.open_menu = None;
        s.open_delete();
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
        .child(chip(k, item.kind.clone()))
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
    let actions = row().w_full().gap(8.0).child(row().grow(1.0)).child(review_button(s, k));
    let actions = if width >= 400.0 { actions.child(open_in_ado(k, "ado-item")).child(delete_button(s, k)) } else { actions.child(more_menu(s, k, true, layer)) };
    pane.child(body).child(foot.child(actions))
}

pub fn view(s: &App, k: &Kit, window: f32, layer: &mut Vec<El>) -> El {
    let span = window - RAIL_W;
    let width = span - 1.0 - panes::shown(s, Pane::Preview, window, span);
    let left = col().key("work-list").h_full().child(filters(s, k, width, layer)).child(rule(k)).child(list(s, k, width)).child(sync(s, k, width));
    let pane = panes::shown(s, Pane::Preview, window, span);
    let body = panes::split(s, k, Pane::Preview, window, span, left, detail(s, k, pane, layer));
    col().key("work").w_full().grow(1.0).min_h(0.0).child(body)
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
        head = head.child(pill(k, if s.refreshing { "Reading" } else { "Retry" }, Look::Outline).disabled(s.refreshing).on_press(|s: &mut App| s.refresh()).build(k).key(format!("error-retry-{i}")));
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
                .child(fact(k, "Type", value(item.kind.clone(), BODY, t.ink)))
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
