//! The tabs of the top band: All projects, one tab for each open project, and the button that opens one more.

use rune::{El, Key, KeyEvent, Tx, col, icon, row};
use rune_kit::headless::tab_strip::shrink_tab_width;
use rune_kit::headless::{TabActivation, TabDragPhase, TabStrip, TabStripItem, TabStripItemState};
use rune_kit::{Combobox, ComboboxOption, Kit};
use xtstack_core::connectors::provider::{Provider, place_name};

use crate::accounts::accounts_state::ADD_PLACE;
use crate::app::{App, Screen};
use crate::shell::project_scope_state::{ALL_PROJECTS, PROJECT_KEY, split_id};
use crate::shell::project_tabs_state::{TABS_KEY, TABS_SCROLL, tab_names};
use crate::widgets::controls::{Look, combo, pill, words};
use crate::widgets::icons;
use crate::widgets::theme::{corner, space, tone};
use crate::widgets::type_styles::{body_medium_style, body_small_style, body_style, item_title_style};

const ADD_LABEL: &str = "Add account or project";
const TAB_H: f32 = 32.0;
const MIN_W: f32 = 116.0;
const MAX_W: f32 = 236.0;
/// From this width on, a tab shows the organization too.
const FULL_W: f32 = 190.0;
const ALL_W: f32 = 156.0;
const ALL_TIGHT_W: f32 = 36.0;
const GAP: f32 = space::XS;
const CLOSE_W: f32 = 24.0;
const CLOSE_IN: f32 = (TAB_H - CLOSE_W) / 2.0;

/// What a tab draws. The strip calls the drawing later, so this holds its own copy.
struct Face {
    id: String,
    mark: &'static rune::Icon,
    name: String,
    full: String,
    label: String,
    reviews: usize,
    width: f32,
    /// How far a drag moves this tab from its place.
    shift: f32,
    held: bool,
    icon_only: bool,
}

fn service_of(id: &str) -> Option<Provider> {
    split_id(id).map(|(org, _)| Provider::of(org))
}

fn faces(s: &App, room: f32) -> Vec<Face> {
    let counts = s.project_counts();
    let strip = s.tabs.strip();
    let each = |all: f32| shrink_tab_width(room, strip.len() - 1, 1, all, MIN_W, MAX_W, GAP);
    let icon_only = strip.len() > 1 && each(ALL_W) < FULL_W;
    let all_w = if icon_only { ALL_TIGHT_W } else { ALL_W };
    let width = each(all_w);
    let shift = |at: usize| match *s.tabs.drag.phase() {
        TabDragPhase::Dragging { from, delta, .. } if at == from => delta,
        TabDragPhase::Dragging { from, to, .. } if from < at && at <= to => -(width + GAP),
        TabDragPhase::Dragging { from, to, .. } if to <= at && at < from => width + GAP,
        _ => 0.0,
    };
    strip
        .iter()
        .enumerate()
        .map(|(at, id)| {
            let service = service_of(id);
            let reviews = match service {
                Some(_) => s.project_at(id).map_or(0, |i| counts[i].1),
                None => counts.iter().map(|c| c.1).sum(),
            };
            let (full, short) = tab_names(id);
            let mut label = service.map_or_else(|| full.clone(), |service| format!("{full}, {}", service.name()));
            if reviews > 0 {
                label.push_str(&format!(", {reviews} to review"));
            }
            Face {
                id: (*id).to_owned(),
                mark: service.map_or(&icons::GRID, icons::service_mark),
                name: if width >= FULL_W { full.clone() } else { short },
                full,
                label,
                reviews,
                width: if service.is_some() { width } else { all_w },
                shift: shift(at),
                held: s.tabs.drag.is_dragging() && s.tabs.drag.dragged_index() == Some(at),
                icon_only: icon_only && service.is_none(),
            }
        })
        .collect()
}

fn tab(face: &Face, st: TabStripItemState<'_>, dark: bool) -> El {
    let t = tone(dark);
    let ink = if st.selected { t.ink } else { t.second };
    let id = face.id.clone();
    let help = match st.closable {
        true => format!("{} ({} closes it)", face.full, combo("W")),
        false => format!("{} ({})", face.full, combo("0")),
    };
    let mut out = row()
        .w(face.width)
        .h(TAB_H)
        .items_center()
        .radius(corner::ROW)
        .hover_fill(t.ink.alpha(0.04))
        .focus_ring(2.0, -2.0, t.marker)
        .label(face.label.clone())
        .help(help)
        .on_key(move |s: &mut App, ev: &KeyEvent, tx: &mut Tx| {
            let closes = matches!(ev.key, Key::Delete | Key::Backspace) && id != ALL_PROJECTS;
            if closes {
                close(s, &id, tx);
            }
            closes
        });
    if st.selected {
        out = out.fill(t.ink.alpha(if dark { 0.10 } else { 0.06 }));
    }
    let mark = icon(face.mark, 14.0).color(ink);
    if face.icon_only {
        return out.justify_center().child(mark);
    }
    let font = if st.selected { body_medium_style() } else { body_style() };
    out = out
        .pl(space::DENSE)
        .pr(if st.closable && st.selected { CLOSE_W + 2.0 * CLOSE_IN } else { space::DENSE })
        .gap(space::SM)
        .child(mark)
        .child(words(face.name.clone(), font, ink).w(0.0).grow(1.0).min_w(0.0).truncate());
    if face.reviews > 0 {
        let count = row()
            .h(18.0)
            .min_w(18.0)
            .px(space::XS)
            .center()
            .radius(corner::PILL)
            .fill(t.ink.alpha(if dark { 0.12 } else { 0.07 }))
            .child(words(face.reviews.to_string(), body_small_style(), t.ink));
        // The close button takes the place of the count while the pointer is on the tab.
        out = out.child(if st.closable && !st.selected { count.group_opacity(1.0, 0.0) } else { count });
    }
    out
}

fn close_button(face: &Face, st: TabStripItemState<'_>, dark: bool) -> El {
    let t = tone(dark);
    let out = row()
        .size(CLOSE_W, CLOSE_W)
        .center()
        .radius(corner::CHIP)
        .hover_fill(t.ink.alpha(0.10))
        .label(format!("Close {}", face.full))
        .help(format!("Close {}", face.full))
        .child(icon(&icons::CLOSE, 11.0).color(t.second));
    if st.selected { out } else { out.group_opacity(0.0, 1.0) }
}

fn go(s: &mut App, id: &str, tx: &mut Tx) {
    s.choose_project(id);
    s.focus_screen(tx);
}

fn close(s: &mut App, id: &str, tx: &mut Tx) {
    let front = s.tabs.active() == id;
    s.close_tab(id);
    if front {
        s.focus_screen(tx);
    }
}

/// The strip and its "+" button in `room` points.
pub fn strip(s: &App, k: &Kit, room: f32, layer: &mut Vec<El>) -> El {
    let (t, dark) = (tone(k.dark), k.dark);
    let faces = std::rc::Rc::new(faces(s, room - TAB_H - GAP));
    let tabs = faces.iter().map(|face| {
        TabStripItem::new(face.id.clone(), face.label.clone())
            .pinned(face.id == ALL_PROJECTS)
            .closable(face.id != ALL_PROJECTS)
            .pitch(face.width + GAP)
    });
    let (drawn, shut, around) = (faces.clone(), faces.clone(), faces.clone());
    let list = TabStrip::new(TABS_KEY)
        .label("Projects")
        .activation(TabActivation::Manual)
        .selected(s.tabs.active_at())
        .tabs(tabs)
        .render_tab(move |st| tab(&drawn[st.index], st, dark))
        .render_close(move |st| close_button(&shut[st.index], st, dark))
        .render_tab_wrapper(move |st, tab, close| {
            let face = &around[st.index];
            let mut out = row()
                .hover_group()
                .hover_group_focus()
                .child(tab)
                .children(close.map(|close| close.pin(None, Some(CLOSE_IN), Some(CLOSE_IN), None)));
            if st.pinned {
                // All projects stays at the left edge. The tabs that scroll go behind it.
                return out.sticky_left(0.0).fill(t.canvas);
            }
            if face.shift != 0.0 {
                out = out.offset(face.shift, 0.0);
            }
            if face.held {
                out = out.offset_motion(rune::Anim::INSTANT).fill(t.canvas).radius(corner::ROW);
            }
            out
        })
        .drag_state(&s.tabs.drag, |s: &mut App| &mut s.tabs.drag)
        .on_select_tx(|s: &mut App, _, id, tx| go(s, id, tx))
        .on_close_tx(|s: &mut App, _, id, tx| close(s, id, tx))
        .on_middle_press_tx(|s: &mut App, _, id, tx| close(s, id, tx))
        .on_reorder(|s: &mut App, from, to| s.move_tab(from, to))
        .tablist(row().key(TABS_KEY).h(TAB_H).gap(GAP).items_center())
        .build();
    row()
        .key("project-strip")
        .shrink()
        .min_w(0.0)
        .gap(GAP)
        .items_center()
        // With the margin, a tab that comes into view stops beside All projects and not behind it.
        .child(
            row()
                .key(TABS_SCROLL)
                .h(TAB_H)
                .shrink()
                .min_w(0.0)
                .scroll_x()
                .scroll_margin(ALL_TIGHT_W + GAP)
                .scroll_x_wheel(true)
                .scroll_edge_fade(16.0)
                .child(list),
        )
        .child(picker(s, k, layer))
}

/// The "+" button and the list of all projects that it opens.
fn picker(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let mut options = vec![ComboboxOption::new(ALL_PROJECTS, "All projects").detail(format!("{} projects", s.projects.len()))];
    let counts = s.project_counts();
    let mut order: Vec<usize> = (0..s.projects.len()).collect();
    order.sort_by_key(|&i| s.recent.iter().position(|r| *r == s.projects[i].id()).unwrap_or(usize::MAX));
    options.extend(order.into_iter().map(|i| {
        let (p, (items, reviews)) = (&s.projects[i], counts[i]);
        let open = if s.tabs.open().iter().any(|id| id.eq_ignore_ascii_case(&p.id())) { " \u{00B7} open" } else { "" };
        let able = Provider::of(&p.org).abilities();
        let reviews = if able.code { format!(" \u{00B7} {reviews} to review") } else { String::new() };
        let service = Provider::of(&p.org).name();
        ComboboxOption::new(p.id(), place_name(&p.org, &p.project))
            .detail(format!("{} \u{00B7} {service} \u{00B7} {items} items{reviews}{open}", p.accounts.join(", ")))
    }));
    options.push(ComboboxOption::new(ADD_PLACE, ADD_LABEL).detail("A new account, organization or project"));
    let trigger = row()
        .key(PROJECT_KEY)
        .size(TAB_H, TAB_H)
        .center()
        .radius(corner::ROW)
        .hover_fill(t.ink.alpha(0.06))
        .role("button")
        .label("Open a project in a tab")
        .help(format!("Open a project in a tab ({} or {})", combo("T"), combo("P")))
        .focusable(true)
        .focus_ring(2.0, -2.0, t.marker)
        .child(icon(&icons::PLUS, 14.0).color(t.second));
    Combobox::new(PROJECT_KEY, &s.switcher, &options, |s: &mut App| &mut s.switcher)
        .label("Project")
        .filter(|option, query| {
            if option.label == ADD_LABEL {
                return true;
            }
            let about: Vec<&str> = option.detail.split(" \u{00B7} ").take(2).collect();
            let line = format!("{} {}", option.label, about.join(" ")).to_lowercase();
            query.to_lowercase().split_whitespace().all(|word| line.contains(word))
        })
        .search_placeholder("Type a project, organization, account or service")
        .empty_message("No project matches")
        .current(Some(s.tabs.active()))
        .trigger(trigger)
        .menu_width(760.0)
        .max_height(336.0)
        .on_choose(|s: &mut App, id, tx| if id == ADD_PLACE { s.add_account(tx) } else { s.choose_project(id) })
        .build(k, layer)
}

/// The page that takes the place of a screen that this tab cannot show.
pub fn instead(s: &App, k: &Kit) -> Option<El> {
    if matches!(s.screen, Screen::Accounts | Screen::Runs) || s.needs_account() {
        return None;
    }
    let (org, project) = s.scope()?;
    let (name, service) = (place_name(org, project), Provider::of(org).name());
    let page = |key: &'static str, title: String, hint: String| {
        let t = tone(k.dark);
        col()
            .key(key)
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .items_center()
            .justify_center()
            .gap(space::MD)
            .child(words(title, item_title_style(), t.ink))
            .child(words(hint, body_style(), t.second))
    };
    if s.waits_for_project() {
        if s.loading || s.refreshing {
            return Some(page("tab-waits", format!("Reading {name}"), format!("The tab opens when {service} answers.")));
        }
        let id = s.tabs.active().to_owned();
        return Some(
            page("tab-waits", format!("{name} is not in your projects"), format!("No account that is on gives this {service} project."))
                .child(
                    row()
                        .gap(space::MD)
                        .child(
                            pill(k, "Open accounts", Look::Outline)
                                .on_press(|s: &mut App, tx: &mut Tx| s.open_accounts(tx))
                                .build(k)
                                .key("tab-accounts"),
                        )
                        .child(
                            pill(k, "Close tab", Look::Quiet)
                                .on_press(move |s: &mut App, tx: &mut Tx| close(s, &id, tx))
                                .build(k)
                                .key("tab-close"),
                        ),
                ),
        );
    }
    let lacks = s.gap_on(s.screen)?;
    Some(
        page("tab-gap", format!("{service} has no {lacks}"), format!("This screen shows nothing for {name}.")).child(
            pill(k, "Show the work items", Look::Outline)
                .on_press(|s: &mut App, tx: &mut Tx| s.show(Screen::Work, tx))
                .build(k)
                .key("tab-gap-work"),
        ),
    )
}
