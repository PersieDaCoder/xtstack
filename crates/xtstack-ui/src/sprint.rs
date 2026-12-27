use rune::{El, PayloadHoverPhase, ScrollSpec, Tx, col, row};
use rune_kit::{Kit, Menu, MenuItem, SegmentedControl};

use crate::app::{App, Pane, Screen, is_done, missing_plan};
use crate::grid::{self, Col, fit};
use crate::panes;
use crate::parts::{Look, Picker, chevron, dot, label, note, person_avatar_fit, picker, pill, rule, status_mark, words};
use crate::theme::{BODY, BODY_SMALL, DATA, tone};
use crate::work::{self, empty, pending, review_button};

#[derive(Clone)]
struct CardKey(String);

fn status_filter(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let columns = s.board_columns();
    let selected = s.board.states.len();
    let caption = if selected == 0 { "Status".to_owned() } else { format!("Status {selected}") };
    let open = s.open_menu == Some("sprint-status");
    let trigger = row()
        .key("sprint-status")
        .h(28.0)
        .px(8.0)
        .gap(6.0)
        .items_center()
        .radius(2.0)
        .border(1.0, if selected > 0 { t.ink } else { t.outline })
        .hover_fill(t.ink.alpha(0.06))
        .role("button")
        .label(if selected == 0 { "Filter by status".to_owned() } else { format!("Filter by status: {selected} selected") })
        .focusable(true)
        .expanded(open)
        .on_press(|s: &mut App| s.open_menu = if s.open_menu == Some("sprint-status") { None } else { Some("sprint-status") })
        .child(words(caption, BODY, if selected > 0 { t.ink } else { t.second }))
        .child(chevron(t.second));
    let mut menu = Menu::new("sprint-status-menu").trigger(trigger).open(open).on_close(|s: &mut App| s.open_menu = None);
    if open {
        menu = menu.item(
            MenuItem::new("All active columns")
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
    let plan = &s.board.plan;
    let mut left = row().gap(8.0).items_center();
    if plan.teams.len() > 1 {
        let caption = plan.team.clone().unwrap_or_else(|| "Team".into());
        let options = plan.teams.iter().map(|t| (t.name.clone(), Some(&t.name) == plan.team.as_ref())).collect();
        let choose = |s: &mut App, i: usize| {
            if let Some(team) = s.board.plan.teams.get(i).map(|t| t.name.clone()) {
                s.choose_team(team);
            }
        };
        left = left.child(picker(s, k, Picker { key: "team-picker", name: "Team", caption, options, choose }, layer));
    }
    let step = |name: &'static str, key: &'static str, help: &'static str, forward: bool| {
        pill(k, name, Look::Outline).help(help).disabled(!s.can_step_sprint(forward)).on_press(move |s: &mut App| s.step_sprint(forward)).build(k).key(key)
    };
    let caption = s.board.current().map_or("No sprint".to_owned(), |s| s.name.clone());
    let options = plan.sprints.iter().enumerate().map(|(i, sprint)| (sprint.name.clone(), s.board.sprint == Some(i))).collect();
    left = left
        .child(step("\u{2039}", "sprint-previous", "Previous sprint ([)", false))
        .child(picker(s, k, Picker { key: "sprint-picker", name: "Sprint", caption, options, choose: App::choose_sprint }, layer))
        .child(step("\u{203A}", "sprint-next", "Next sprint (])", true));
    let views = SegmentedControl::new(&["Backlog", "Taskboard"], Some(usize::from(s.board.taskboard)))
        .key("sprint-view")
        .segment_key(0, "view-backlog")
        .segment_key(1, "view-taskboard")
        .as_tabs()
        .on_pick(|s: &mut App, i, _: &mut Tx| s.board.taskboard = i == 1)
        .build(k);
    let right = row().gap(8.0).items_center().child(status_filter(s, k, layer)).child(views);
    row()
        .key("sprint-head")
        .w_full()
        .min_h(44.0)
        .px(16.0)
        .py(4.0)
        .gap(8.0)
        .items_center()
        .flex_wrap()
        .child(left)
        .child(row().grow(1.0).min_w(0.0))
        .child(right)
}

fn totals(s: &App, k: &Kit) -> El {
    let t = tone(k.dark);
    let mut bar = row().key("sprint-totals").w_full().h(32.0).px(16.0).gap(16.0).items_center();
    if let Some((dates, left)) = s.board_dates() {
        bar = bar.child(words(dates, BODY, t.ink).key("sprint-dates")).child(words(left, BODY, t.ink).key("sprint-left"));
    } else if s.board.current().is_some() {
        bar = bar.child(words("This sprint has no dates", BODY, t.second).key("sprint-dates"));
    }
    let total = &s.board.totals;
    let count = |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    let on = s.board.missing;
    let (shown, one, many) = if s.board.taskboard { (s.board.cards.len(), "card", "cards") } else { (total.items, "item", "items") };
    bar.child(words(count(shown, one, many), BODY, t.second).key("sprint-count"))
        .child(words(format!("{} h remaining on open items", (total.remaining * 100.0).round() / 100.0), BODY, t.second).key("sprint-hours"))
        .child(
            row()
                .key("sprint-missing")
                .h(24.0)
                .px(8.0)
                .gap(6.0)
                .items_center()
                .radius(2.0)
                .border(1.0, if on { t.ink } else { t.outline })
                .hover_fill(t.ink.alpha(0.06))
                .role("checkbox")
                .checked(on)
                .focusable(true)
                .label(format!("{} with a missing plan", count(total.missing, "item", "items")))
                .help("Show only open items with no remaining work, estimate, start date or finish date")
                .on_press(|s: &mut App| s.toggle_board_missing())
                .child(dot(if total.missing > 0 { t.danger } else { t.active_dot }))
                .child(words(format!("{} with a missing plan", total.missing), BODY, if on { t.ink } else { t.second })),
        )
}

fn columns(_s: &App, room: f32) -> (Vec<Col>, usize) {
    let wanted = ["System.Id", "System.Title", "System.State", "System.AssignedTo", "Microsoft.VSTS.Scheduling.RemainingWork", "Microsoft.VSTS.Scheduling.OriginalEstimate", "Microsoft.VSTS.Scheduling.StartDate", "Microsoft.VSTS.Scheduling.FinishDate"];
    fit(wanted.into_iter().filter_map(Col::field).collect(), room)
}

fn foot(s: &App, k: &Kit) -> El {
    let t = tone(k.dark);
    let mut bar = row().key("sprint-foot").w_full().min_h(28.0).px(16.0).py(4.0).gap(16.0).items_center().fill(t.panel).border_sides([1.0, 0.0, 0.0, 0.0], t.hairline).clip_x();
    if let Some(first) = s.board.notes.first() {
        let line = if s.board.notes.len() == 1 { first.clone() } else { format!("{} notes: {first}", s.board.notes.len()) };
        bar = bar.child(row().key("sprint-notes").w(0.0).grow(1.0).min_w(0.0).gap(6.0).items_center().help(s.board.notes.join("\n")).child(dot(t.danger)).child(words(line, BODY, t.danger).grow(1.0).min_w(0.0).w(0.0).wrap()));
    } else {
        bar = bar.child(words("B switches the view, [ and ] change the sprint, A adds a task", BODY, t.second).truncate()).child(row().grow(1.0));
    }
    let edited = s.edited_keys().len();
    if edited > 0 {
        bar = bar.child(words(format!("{edited} with unsent changes"), BODY, t.ink).key("sprint-unsent"));
    }
    bar.child(crate::account_button(s, k))
}

fn nothing(s: &App, k: &Kit) -> El {
    if s.board.missing {
        return empty(k, "No item with a missing plan", "Every open item here has hours and dates.").child(
            pill(k, "Show all items", Look::Outline).on_press(|s: &mut App| s.toggle_board_missing()).build(k).key("sprint-show-all"),
        );
    }
    empty(k, "No items in this sprint", "Choose another sprint or team.")
}

fn card(s: &App, k: &Kit, index: usize) -> El {
    let t = tone(k.dark);
    let item = &s.items[index];
    let key = s.item_key(index);
    let on = s.selected.as_ref() == Some(&key);
    let edited = s.is_edited(&key);
    let person = if item.assigned_to.is_empty() { "Nobody".to_owned() } else { item.assigned_to.clone() };
    let hours = if is_done(&item.state) {
        String::new()
    } else {
        item.remaining_work.map_or_else(|| if missing_plan(item) { "No hours".to_owned() } else { String::new() }, |h| format!("{h} h"))
    };
    let mut out = col()
        .key(format!("card-{key}"))
        .w_full()
        .padding(10.0)
        .gap(6.0)
        .fill(if on { t.chosen } else { t.canvas })
        .border(1.0, if on { t.marker } else { t.outline })
        .hover_fill(t.lift)
        .role("button")
        .focusable(true)
        .no_press_on_return()
        .cursor(rune::Cursor::Pointer)
        .drag_payload(CardKey(key.clone()))
        .on_press(move |s: &mut App| s.select_item(index))
        .on_double_press(move |s: &mut App, tx: &mut Tx| {
            s.open_item(index);
            s.focus_screen(tx);
        });
    let mut name: Vec<String> = s.card_parent(index).map(|p| s.items[p].title.clone()).into_iter().collect();
    name.extend([item.title.clone(), item.id.to_string(), person.clone(), hours.clone()]);
    if edited {
        name.push(format!("Unsent, was {}", item.state));
    }
    name.retain(|part| !part.is_empty());
    out = out.label(format!("{}, {}, {}", name.join(" "), item.kind, s.shown_state(index)));
    if let Some(parent) = s.card_parent(index) {
        out = out.child(words(s.items[parent].title.clone(), BODY_SMALL, t.second).truncate());
    }
    out = out.child(words(item.title.clone(), BODY, t.ink).wrap()).child(
        row()
            .w_full()
            .gap(8.0)
            .items_center()
            .child(words(item.id.to_string(), DATA, t.second))
            .child(row().w(0.0).grow(1.0).min_w(0.0).child(person_avatar_fit(s, k, &person, BODY_SMALL, t.second, 22.0)))
            .child(words(hours.clone(), BODY_SMALL, if hours == "No hours" { t.danger } else { t.ink })),
    );
    if edited {
        out = out.child(row().gap(6.0).items_center().child(dot(t.marker)).child(words(format!("Unsent, was {}", item.state), BODY_SMALL, t.ink)));
    }
    out
}

fn taskboard(s: &App, k: &Kit) -> El {
    let t = tone(k.dark);
    let mut lanes = row().key("taskboard").w_full().grow(1.0).min_h(0.0).padding(12.0).gap(12.0);
    for state in s.board_lanes() {
        let cards = s.column_cards(&state);
        let over = s.board.over.as_ref() == Some(&state);
        let (name, dropped, hovered) = (state.clone(), state.clone(), state.clone());
        let mut list = col().key(format!("cards-{state}")).w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).padding(8.0).gap(8.0);
        if cards.is_empty() {
            list = list.child(note(k, "No cards"));
        }
        let list = list.children(cards.iter().map(|&index| card(s, k, index)));
        lanes = lanes.child(
            col()
                .key(format!("lane-{state}"))
                .w(0.0)
                .grow(1.0)
                .min_w(0.0)
                .h_full()
                .fill(t.panel)
                .border(if over { 2.0 } else { 1.0 }, if over { t.marker } else { t.hairline })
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
                        .h(32.0)
                        .px(12.0)
                        .gap(8.0)
                        .items_center()
                        .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
                        .child(status_mark(k, &name, 13.0))
                        .child(label(name, t.ink))
                        .child(row().grow(1.0))
                        .child(words(cards.len().to_string(), DATA, t.second)),
                )
                .child(list),
        );
    }
    let mut bar = row().key("board-bar").w_full().h(44.0).px(16.0).gap(8.0).items_center().border_sides([1.0, 0.0, 0.0, 0.0], t.hairline);
    match s.selected_index() {
        Some(index) => {
            bar = bar
                .child(words(format!("{} {}", s.items[index].id, s.items[index].title), BODY, t.ink).truncate())
                .child(pending(s, k))
                .child(row().grow(1.0))
                .child(pill(k, "Add task", Look::Outline).help("Add a task to the same story (A)").disabled(s.task_parent().is_none()).on_press(|s: &mut App, tx: &mut Tx| s.start_new_item(tx)).build(k).key("add-task"))
                .child(
                    pill(k, "Open", Look::Outline)
                        .help("Open the selected card (Enter)")
                        .on_press(move |s: &mut App, tx: &mut Tx| {
                            s.open_item(index);
                            s.focus_screen(tx);
                        })
                        .build(k)
                        .key("open-item"),
                )
                .child(review_button(s, k));
        }
        None => bar = bar.child(words("Drag a card to another column, or press Shift+Left and Shift+Right.", BODY, t.second)),
    }
    col().w_full().grow(1.0).min_h(0.0).child(lanes).child(bar)
}

pub fn view(s: &App, k: &Kit, window: f32, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let page = col().key("sprint").w_full().grow(1.0).min_h(0.0);
    if s.project.is_none() {
        return page.child(grid::choose_project(s, k, "A sprint belongs to one project."));
    }
    let page = page.child(head(s, k, layer)).child(rule(k)).child(totals(s, k)).child(rule(k));
    if let Some(error) = &s.board.error {
        return page.child(
            empty(k, "The sprint did not load", "The reason is below.")
                .child(col().key("sprint-error").max_w(720.0).px(16.0).child(words(error.clone(), BODY, t.danger).wrap().selectable(true)))
                .child(pill(k, "Try again", Look::Outline).on_press(|s: &mut App| s.reload_board()).build(k).key("sprint-retry")),
        );
    }
    if s.board.loading && s.board.rows.is_empty() {
        return page.child(empty(k, "Reading the sprint", "The items show when Azure DevOps answers."));
    }
    if s.board.current().is_none() {
        return page.child(empty(k, "No sprints", "This team has no sprints in Azure DevOps."));
    }
    if s.board.rows.is_empty() {
        return page.child(nothing(s, k)).child(foot(s, k));
    }
    if s.board.taskboard {
        return page.child(taskboard(s, k)).child(foot(s, k));
    }
    let span = window - s.rail_w();
    let room = span - 1.0 - panes::shown(s, Pane::Preview, window, span);
    let (cols, _) = columns(s, room - 16.0);
    let list = col().key("sprint-list").h_full().child(grid::table(s, k, Screen::Sprint, cols, true)).child(foot(s, k));
    let pane = panes::shown(s, Pane::Preview, window, span);
    page.child(panes::split(s, k, Pane::Preview, window, span, list, work::detail(s, k, pane, layer)))
}
