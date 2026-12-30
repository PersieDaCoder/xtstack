use rune::{El, PayloadHoverPhase, ScrollSpec, Tx, col, el, icon, row};
use rune_kit::{Kit, Menu, MenuItem, glyphs};

use crate::app::{App, Pane, Screen, is_done, missing_plan};
use crate::grid::{self, Col, fit};
use crate::panes;
use crate::parts::{
    self, Look, chevron, dot, label, note, person_avatar_fit, pill, rule, screen_title,
    section_title, status_mark, words,
};
use crate::theme::{
    PAGE_TAB_GAP, body_medium_style, body_small_style, body_style, data_style, figure_small_style,
    space, tone,
};
use crate::work::{self, empty, pending, review_button};

#[derive(Clone)]
struct CardKey(String);

/// A quiet picker: the value sits on a single hairline and opens the same menu as the shared picker.
fn quiet_picker(
    s: &App,
    k: &Kit,
    key: &'static str,
    name: &'static str,
    caption: String,
    options: Vec<(String, bool)>,
    choose: fn(&mut App, usize),
    layer: &mut Vec<El>,
) -> El {
    let t = tone(k.dark);
    let open = s.open_menu == Some(key);
    let trigger = row()
        .key(key)
        .h(28.0)
        .max_w(280.0)
        .px(space::XS)
        .gap(space::SM)
        .items_center()
        .border_sides(
            [0.0, 0.0, 1.0, 0.0],
            if open { t.marker } else { t.hairline },
        )
        .hover_fill(t.ink.alpha(0.04))
        .role("button")
        .label(format!("{name}: {caption}"))
        .focusable(true)
        .expanded(open)
        .on_press(move |s: &mut App| {
            s.open_menu = if s.open_menu == Some(key) {
                None
            } else {
                Some(key)
            }
        })
        .child(label(name, t.third))
        .child(words(caption, body_style(), t.ink).truncate())
        .child(chevron(t.second));
    let mut menu = Menu::new(format!("{key}-menu"))
        .trigger(trigger)
        .open(open)
        .on_close(|s: &mut App| s.open_menu = None);
    if open {
        for (i, (option, checked)) in options.into_iter().enumerate() {
            menu = menu.item(
                MenuItem::new(option)
                    .key(format!("{key}-{i}"))
                    .checked(checked)
                    .on_select_tx(move |s: &mut App, _: &mut Tx| {
                        s.open_menu = None;
                        choose(s, i);
                    }),
            );
        }
    }
    menu.build(k, layer)
}

fn status_filter(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let columns = s.board_columns();
    let selected = s.board.states.len();
    let caption = if selected == 0 {
        "Status".to_owned()
    } else {
        format!("Status {selected}")
    };
    let open = s.open_menu == Some("sprint-status");
    let trigger = row()
        .key("sprint-status")
        .h(28.0)
        .px(space::SM)
        .gap(space::SM)
        .items_center()
        .border_sides(
            [0.0, 0.0, 1.0, 0.0],
            if selected > 0 || open {
                t.marker
            } else {
                t.hairline
            },
        )
        .hover_fill(t.ink.alpha(0.04))
        .role("button")
        .label(if selected == 0 {
            "Filter by status".to_owned()
        } else {
            format!("Filter by status: {selected} selected")
        })
        .focusable(true)
        .expanded(open)
        .on_press(|s: &mut App| {
            s.open_menu = if s.open_menu == Some("sprint-status") {
                None
            } else {
                Some("sprint-status")
            }
        })
        .child(words(
            caption,
            body_style(),
            if selected > 0 { t.ink } else { t.second },
        ))
        .child(chevron(t.second));
    let mut menu = Menu::new("sprint-status-menu")
        .trigger(trigger)
        .open(open)
        .on_close(|s: &mut App| s.open_menu = None);
    if open {
        menu = menu.item(
            MenuItem::new("All statuses")
                .key("status-all")
                .checked(selected == 0)
                .on_select_tx(|s: &mut App, _: &mut Tx| {
                    s.board.states.clear();
                    s.open_menu = None;
                }),
        );
        for (i, state) in columns.into_iter().enumerate() {
            let count = s.column_cards(&state).len();
            let checked = s.board.states.contains(&state);
            let key = state.clone();
            menu = menu.item(
                MenuItem::new(format!("{state} ({count})"))
                    .key(format!("status-{i}"))
                    .checked(checked)
                    .close_on_select(false)
                    .on_select_tx(move |s: &mut App, _: &mut Tx| s.toggle_board_state(&key)),
            );
        }
    }
    menu.build(k, layer)
}

fn head(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let plan = &s.board.plan;
    let mut pickers = row().gap(space::MD).items_center();
    if plan.teams.len() > 1 {
        let caption = plan.team.clone().unwrap_or_else(|| "Team".into());
        let options = plan
            .teams
            .iter()
            .map(|t| (t.name.clone(), Some(&t.name) == plan.team.as_ref()))
            .collect();
        let choose = |s: &mut App, i: usize| {
            if let Some(team) = s.board.plan.teams.get(i).map(|t| t.name.clone()) {
                s.choose_team(team);
            }
        };
        pickers = pickers.child(quiet_picker(
            s,
            k,
            "team-picker",
            "Team",
            caption,
            options,
            choose,
            layer,
        ));
    }
    let step = |key: &'static str,
                name: &'static str,
                help: &'static str,
                forward: bool,
                glyph: &'static rune::Icon| {
        let on = s.can_step_sprint(forward);
        row()
            .key(key)
            .size(28.0, 28.0)
            .center()
            .hover_fill(t.ink.alpha(if on { 0.06 } else { 0.0 }))
            .role("button")
            .label(name)
            .help(help)
            .focusable(on)
            .aria_disabled(!on)
            .on_press(move |s: &mut App| {
                if on {
                    s.step_sprint(forward);
                }
            })
            .child(icon(glyph, 14.0).color(if on { t.second } else { t.third }))
    };
    let caption = s
        .board
        .current()
        .map_or("No sprint".to_owned(), |s| s.name.clone());
    let options = plan
        .sprints
        .iter()
        .enumerate()
        .map(|(i, sprint)| (sprint.name.clone(), s.board.sprint == Some(i)))
        .collect();
    pickers = pickers
        .child(step(
            "sprint-previous",
            "Previous sprint",
            "Previous sprint ([)",
            false,
            &glyphs::CHEVRON_LEFT,
        ))
        .child(quiet_picker(
            s,
            k,
            "sprint-picker",
            "Sprint",
            caption,
            options,
            App::choose_sprint,
            layer,
        ))
        .child(step(
            "sprint-next",
            "Next sprint",
            "Next sprint (])",
            true,
            &glyphs::CHEVRON_RIGHT,
        ));

    // Title, pickers, view tabs and the status filter share one compact header block: every control
    // lives inside `sprint-head`, so the layout contract holds at 1100x640 and 125% text.
    let first = row()
        .w_full()
        .min_h(40.0)
        .gap(space::LG)
        .items_center()
        .child(
            screen_title("Sprint", t.ink)
                .key("screen-title")
                .role("heading"),
        )
        .child(el().w(1.0).h(18.0).fill(t.hairline).a11y_hidden())
        .child(pickers)
        .child(row().grow(1.0));
    let mut views = row()
        .key("sprint-view")
        .role("tablist")
        .h(30.0)
        .gap(PAGE_TAB_GAP)
        .items_end();
    views = views
        .child(
            parts::page_tab(k, "view-backlog", "Backlog", None, !s.board.taskboard)
                .on_press(|s: &mut App| s.board.taskboard = false),
        )
        .child(
            parts::page_tab(k, "view-taskboard", "Taskboard", None, s.board.taskboard)
                .on_press(|s: &mut App| s.board.taskboard = true),
        );
    let mut second = row()
        .w_full()
        .h(32.0)
        .gap(space::LG)
        .items_end()
        .child(views)
        .child(row().grow(1.0));
    if !s.board.taskboard {
        second = second.child(grid::columns_control(s, k, Screen::Sprint, layer));
    }
    let second = second.child(status_filter(s, k, layer));
    col()
        .key("screen-head")
        .w_full()
        .px(space::XL)
        .pt(space::MD)
        .child(
            col()
                .key("sprint-head")
                .w_full()
                .gap(space::XS)
                .child(first)
                .child(second),
        )
}

fn totals(s: &App, k: &Kit) -> El {
    let t = tone(k.dark);
    let mut bar = row()
        .key("sprint-totals")
        .w_full()
        .min_h(48.0)
        .px(space::XL)
        .py(space::SM)
        .gap(space::LG)
        .items_center();
    if let Some((dates, left)) = s.board_dates() {
        bar = bar.child(
            row()
                .gap(space::MD)
                .items_center()
                .child(words(dates, data_style(), t.ink).key("sprint-dates"))
                .child(words(left, body_style(), t.second).key("sprint-left")),
        );
    } else if s.board.current().is_some() {
        bar = bar
            .child(words("This sprint has no dates", body_style(), t.second).key("sprint-dates"));
    }
    let total = &s.board.totals;
    let count = |n: usize, one: &'static str, many: &'static str| if n == 1 { one } else { many };
    let on = s.board.missing;
    let (shown, one, many) = if s.board.taskboard {
        (s.board.cards.len(), "Card", "Cards")
    } else {
        (total.items, "Item", "Items")
    };
    let remaining = (total.remaining * 100.0).round() / 100.0;
    bar = bar
        .child(row().grow(1.0))
        .child(row().key("sprint-count").gap(space::SM).items_baseline().child(words(shown.to_string(), figure_small_style(), t.ink)).child(label(count(shown, one, many), t.second)))
        .child(el().w(1.0).h(18.0).fill(t.hairline).a11y_hidden())
        .child(
            row()
                .key("sprint-hours")
                .gap(space::SM)
                .items_baseline()
                .help(format!("{remaining} h remaining on open items"))
                .child(words(format!("{remaining} h"), figure_small_style(), t.ink))
                .child(label("Remaining", t.second)),
        )
        .child(el().w(1.0).h(18.0).fill(t.hairline).a11y_hidden())
        .child(
            row()
                .key("sprint-missing")
                .h(28.0)
                .px(space::SM)
                .gap(space::SM)
                .items_center()
                .border_sides([0.0, 0.0, 1.0, 0.0], if on { t.marker } else { t.hairline })
                .hover_fill(t.ink.alpha(0.04))
                .role("checkbox")
                .checked(on)
                .focusable(true)
                .label(format!("{} with a missing plan", total.missing))
                .help("Show only open items with no remaining work, estimate, start date or finish date")
                .on_press(|s: &mut App| s.toggle_board_missing())
                .child(dot(if total.missing > 0 { t.danger } else { t.active_dot }))
                .child(words(format!("{} with a missing plan", total.missing), body_small_style(), if on { t.ink } else { t.second })),
        );
    bar
}

fn columns(s: &App, room: f32) -> (Vec<Col>, usize) {
    let hidden = &s.dash.settings.tables.sprint.hidden;
    let wanted: Vec<Col> = grid::SPRINT_COLUMNS
        .iter()
        .filter(|(id, _, _)| grid::is_identity(Screen::Sprint, id) || !hidden.contains(*id))
        .filter_map(|(id, _, _)| Col::field(id))
        .collect();
    fit(wanted, room)
}

fn foot(s: &App, k: &Kit) -> El {
    let t = tone(k.dark);
    let mut bar = row()
        .key("sprint-foot")
        .w_full()
        .min_h(32.0)
        .px(space::XL)
        .py(space::XS)
        .gap(space::LG)
        .items_center()
        .fill(t.panel)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.hairline)
        .clip_x();
    if let Some(first) = s.board.notes.first() {
        let line = if s.board.notes.len() == 1 {
            first.clone()
        } else {
            format!("{} notes: {first}", s.board.notes.len())
        };
        bar = bar.child(
            row()
                .key("sprint-notes")
                .w(0.0)
                .grow(1.0)
                .min_w(0.0)
                .gap(space::SM)
                .items_center()
                .help(s.board.notes.join("\n"))
                .child(dot(t.danger))
                .child(
                    words(line, body_style(), t.danger)
                        .grow(1.0)
                        .min_w(0.0)
                        .w(0.0)
                        .wrap(),
                ),
        );
    } else {
        bar = bar
            .child(
                words(
                    "B switches the view, [ and ] change the sprint, A adds a task",
                    body_style(),
                    t.second,
                )
                .truncate(),
            )
            .child(row().grow(1.0));
    }
    let edited = s.edited_keys().len();
    if edited > 0 {
        bar = bar.child(
            words(format!("{edited} with unsent changes"), body_style(), t.ink)
                .key("sprint-unsent"),
        );
    }
    bar.child(crate::account_button(s, k))
}

fn nothing(s: &App, k: &Kit) -> El {
    if s.board.missing {
        return empty(
            k,
            "No item with a missing plan",
            "Every open item here has hours and dates.",
        )
        .child(
            pill(k, "Show all items", Look::Quiet)
                .on_press(|s: &mut App| s.toggle_board_missing())
                .build(k)
                .key("sprint-show-all"),
        );
    }
    empty(
        k,
        "No items in this sprint",
        "Choose another sprint or team.",
    )
}

fn card(s: &App, k: &Kit, index: usize) -> El {
    let t = tone(k.dark);
    let item = &s.items[index];
    let key = s.item_key(index);
    let on = s.selected.as_ref() == Some(&key);
    let edited = s.is_edited(&key);
    let person = if item.assigned_to.is_empty() {
        "Nobody".to_owned()
    } else {
        item.assigned_to.clone()
    };
    let hours = if is_done(&item.state) {
        String::new()
    } else {
        item.remaining_work.map_or_else(
            || {
                if missing_plan(item) {
                    "No hours".to_owned()
                } else {
                    String::new()
                }
            },
            |h| format!("{h} h"),
        )
    };
    let mut out = col()
        .key(format!("card-{key}"))
        .w_full()
        .padding(space::CARD)
        .gap(space::DENSE)
        .radius(0.0)
        .fill(if on { t.chosen } else { t.float })
        .border(1.0, if on { t.marker } else { t.hairline })
        .hover_fill(if on { t.chosen } else { t.lift })
        .role("button")
        .focusable(true)
        .no_press_on_return()
        .cursor(rune::Cursor::Pointer)
        .drag_payload(CardKey(key.clone()))
        .on_press(move |s: &mut App, tx: &mut Tx| {
            s.open_item(index);
            s.focus_screen(tx);
        });
    let mut name: Vec<String> = s
        .card_parent(index)
        .map(|p| s.items[p].title.clone())
        .into_iter()
        .collect();
    name.extend([
        item.title.clone(),
        item.id.to_string(),
        person.clone(),
        hours.clone(),
    ]);
    if edited {
        name.push(format!("Unsent, was {}", item.state));
    }
    name.retain(|part| !part.is_empty());
    out = out.label(format!(
        "{}, {}, {}",
        name.join(" "),
        item.kind,
        s.shown_state(index)
    ));
    if let Some(parent) = s.card_parent(index) {
        out = out
            .child(words(s.items[parent].title.clone(), body_small_style(), t.second).truncate());
    }
    out = out
        .child(words(item.title.clone(), body_medium_style(), t.ink).wrap())
        .child(
            row()
                .w_full()
                .min_w(0.0)
                .min_h(22.0)
                .gap(space::MD)
                .items_center()
                .child(words(item.id.to_string(), data_style(), t.second))
                .child(row().w(0.0).grow(1.0).min_w(0.0).child(person_avatar_fit(
                    s,
                    k,
                    &person,
                    body_small_style(),
                    t.second,
                    22.0,
                )))
                .child(words(
                    hours.clone(),
                    data_style(),
                    if hours == "No hours" {
                        t.danger
                    } else {
                        t.second
                    },
                )),
        );
    if edited {
        out = out.child(
            row()
                .gap(space::SM)
                .items_center()
                .child(dot(t.marker))
                .child(words(
                    format!("Unsent, was {}", item.state),
                    body_small_style(),
                    t.ink,
                )),
        );
    }
    out
}

fn taskboard(s: &App, k: &Kit) -> El {
    let t = tone(k.dark);
    let lanes: Vec<String> = s.board_lanes();
    let count = lanes.len();
    let lane_fill = if k.dark { t.canvas } else { t.panel };
    let mut board = row().key("taskboard").w_full().grow(1.0).min_h(0.0);
    for (at, state) in lanes.into_iter().enumerate() {
        let cards = s.column_cards(&state);
        let over = s.board.over.as_ref() == Some(&state);
        let (name, dropped, hovered) = (state.clone(), state.clone(), state.clone());
        let mut list = col()
            .key(format!("cards-{state}"))
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .padding(space::CARD)
            .gap(space::LG);
        if cards.is_empty() {
            list = list.child(note(k, "No cards"));
        }
        let list = list.children(cards.iter().map(|&index| card(s, k, index)));
        let last = at + 1 == count;
        board = board.child(
            col()
                .key(format!("lane-{state}"))
                .w(0.0)
                .grow(1.0)
                .min_w(0.0)
                .h_full()
                .fill(if over { t.chosen } else { lane_fill })
                .border_sides(
                    [
                        0.0,
                        if last && !over {
                            0.0
                        } else if over {
                            2.0
                        } else {
                            1.0
                        },
                        0.0,
                        0.0,
                    ],
                    if over { t.marker } else { t.hairline },
                )
                .role("group")
                .label(format!("{state}, {} cards", cards.len()))
                .accepts_payload(|_: &App, payload| payload.is::<CardKey>())
                .on_payload_hover(move |s: &mut App, hover, _| {
                    if hover.phase() == PayloadHoverPhase::Leave {
                        if s.board.over.as_ref() == Some(&hovered) {
                            s.board.over = None;
                        }
                    } else {
                        s.board.over = Some(hovered.clone());
                    }
                })
                .on_payload_drop_as(move |s: &mut App, card: &CardKey, _, _| {
                    if let Some(index) = s.index_of(&card.0) {
                        s.move_card(index, &dropped);
                    }
                })
                .child(
                    row()
                        .w_full()
                        .h(40.0)
                        .px(space::CARD)
                        .gap(space::MD)
                        .items_center()
                        .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
                        .child(status_mark(k, &name, 13.0))
                        .child(section_title(name, t.ink))
                        .child(row().grow(1.0))
                        .child(words(cards.len().to_string(), figure_small_style(), t.ink)),
                )
                .child(list),
        );
    }
    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(board)
        .child(board_foot(s, k))
}

/// One footer bar for the taskboard: the drag/keyboard hint when nothing is selected, the
/// selected card and its quiet actions when one is, then the account chip. It replaces the old
/// separate hint row plus footer.
fn board_foot(s: &App, k: &Kit) -> El {
    let t = tone(k.dark);
    let selected = s.selected_index();
    let mut bar = row()
        .key("sprint-foot")
        .w_full()
        .min_h(48.0)
        .px(space::XL)
        .py(space::SM)
        .gap(space::LG)
        .items_center()
        .fill(t.panel)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.hairline)
        .clip_x();
    if let Some(first) = s.board.notes.first() {
        let line = if s.board.notes.len() == 1 {
            first.clone()
        } else {
            format!("{} notes: {first}", s.board.notes.len())
        };
        bar = bar.child(
            row()
                .key("sprint-notes")
                .w(0.0)
                .grow(1.0)
                .min_w(0.0)
                .gap(space::SM)
                .items_center()
                .help(s.board.notes.join("\n"))
                .child(dot(t.danger))
                .child(
                    words(line, body_style(), t.danger)
                        .grow(1.0)
                        .min_w(0.0)
                        .w(0.0)
                        .wrap(),
                ),
        );
    } else if let Some(index) = selected {
        bar = bar.child(
            words(
                format!("{} {}", s.items[index].id, s.items[index].title),
                body_style(),
                t.ink,
            )
            .w(0.0)
            .grow(1.0)
            .min_w(0.0)
            .truncate(),
        );
    } else {
        bar = bar
            .child(
                words(
                    "Drag a card to another column, or press Shift+Left and Shift+Right.",
                    body_style(),
                    t.second,
                )
                .key("board-drag-hint")
                .w(0.0)
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
            )
            .child(
                words(
                    "B switches the view, [ and ] change the sprint, A adds a task",
                    body_style(),
                    t.second,
                )
                .truncate(),
            );
    }
    if let Some(index) = selected {
        bar = bar
            .child(pending(s, k))
            .child(row().grow(1.0))
            .child(crate::account_button(s, k))
            .child(
                pill(k, "Add task", Look::Quiet)
                    .help("Add a task to the same story (A)")
                    .disabled(s.task_parent().is_none())
                    .on_press(|s: &mut App, tx: &mut Tx| s.start_new_item(tx))
                    .build(k)
                    .key("add-task"),
            )
            .child(
                pill(k, "Open", Look::Quiet)
                    .help("Open the selected card (Enter)")
                    .on_press(move |s: &mut App, tx: &mut Tx| {
                        s.open_item(index);
                        s.focus_screen(tx);
                    })
                    .build(k)
                    .key("open-item"),
            )
            .child(review_button(s, k));
    } else {
        let edited = s.edited_keys().len();
        if edited > 0 {
            bar = bar.child(
                words(format!("{edited} with unsent changes"), body_style(), t.ink)
                    .key("sprint-unsent"),
            );
        }
        bar = bar.child(crate::account_button(s, k));
    }
    bar
}

pub fn view(s: &App, k: &Kit, window: f32, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let page = col().key("sprint").w_full().grow(1.0).min_h(0.0);
    if s.project.is_none() {
        return page.child(grid::choose_project(
            s,
            k,
            "A sprint belongs to one project.",
        ));
    }
    if let Some(error) = &s.board.error {
        return page.child(
            empty(k, "The sprint did not load", "The reason is below.")
                .child(
                    col().key("sprint-error").max_w(720.0).px(space::XL).child(
                        words(error.clone(), body_style(), t.danger)
                            .wrap()
                            .selectable(true),
                    ),
                )
                .child(
                    pill(k, "Try again", Look::Outline)
                        .on_press(|s: &mut App| s.reload_board())
                        .build(k)
                        .key("sprint-retry"),
                ),
        );
    }
    let page = page
        .child(head(s, k, layer))
        .child(rule(k))
        .child(totals(s, k))
        .child(rule(k));
    if s.board.loading && s.board.rows.is_empty() {
        return page.child(empty(
            k,
            "Reading the sprint",
            "The items show when Azure DevOps answers.",
        ));
    }
    if s.board.current().is_none() {
        return page.child(empty(
            k,
            "No sprints",
            "This team has no sprints in Azure DevOps.",
        ));
    }
    if s.board.rows.is_empty() {
        return page.child(nothing(s, k)).child(foot(s, k));
    }
    if s.board.taskboard {
        return page.child(taskboard(s, k));
    }
    let span = window - s.rail_w();
    let room = span - 1.0 - panes::shown(s, Pane::Preview, window, span);
    let (cols, _) = columns(s, room - 16.0);
    let list = col()
        .key("sprint-list")
        .h_full()
        .child(grid::table(s, k, Screen::Sprint, cols, true))
        .child(foot(s, k));
    let pane = panes::shown(s, Pane::Preview, window, span);
    page.child(panes::split(
        s,
        k,
        Pane::Preview,
        window,
        span,
        list,
        work::detail(s, k, pane, layer),
    ))
}
