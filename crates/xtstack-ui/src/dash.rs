use xtstack_core::home::{GroupKind, HomeGroup, HomeRow, Reason, SourceState, Target, Tone};
use rune::{El, ScrollSpec, TextStyle, Tx, col, row};
use rune_kit::Kit;

use crate::app::{ALL_PROJECTS, App, Pane, RAIL_W, Screen, Tab, act_name, group_name, row_id};
use crate::panes;
use crate::parts::{Look, chip, dot, label, note, pill, rule, words};
use crate::theme::{BODY, BODY_LONG, DATA, ITEM_TITLE, ROW_H, tone};
use crate::work::no_account;

const LEFT: [GroupKind; 2] = [GroupKind::MyPrs, GroupKind::ToReview];

fn key_of_group(kind: GroupKind) -> &'static str {
    match kind {
        GroupKind::MyPrs => "home-prs",
        GroupKind::ToReview => "home-review",
        GroupKind::StillOpen => "home-merged",
        GroupKind::PlanGaps => "home-gaps",
        GroupKind::News => "home-news",
        GroupKind::DoneToday => "home-done",
    }
}

fn age(now: i64, when: Option<&str>) -> String {
    let Some(at) = when.and_then(xtstack_core::dates::millis) else { return String::new() };
    let minutes = ((now - at) / 60_000).max(0);
    match minutes {
        0..=59 => format!("{minutes}m"),
        60..=1439 => format!("{}h", minutes / 60),
        _ => format!("{}d", minutes / 1440),
    }
}

fn line(s: &App, k: &Kit, entry: &HomeRow, wide: bool) -> El {
    let t = tone(k.dark);
    let id = row_id(entry);
    let chosen = s.dash.chosen.as_ref() == Some(&id);
    let (mark, ink) = match entry.reason.tone() {
        Tone::Alert => (t.danger, t.danger),
        Tone::Info => (t.active_dot, t.active),
        Tone::Quiet => (t.second, t.second),
    };
    let reason = if entry.more > 0 { format!("{} +{}", entry.reason.text(), entry.more) } else { entry.reason.text() };
    let when = age(s.now(), entry.when.as_deref());
    let name_w = if matches!(entry.target, Target::Pr(_)) { if wide { 150.0 } else { 120.0 } } else { 64.0 };
    let title = TextStyle { weight: if entry.fresh { 600.0 } else { 400.0 }, ..BODY };
    let bare = matches!(&entry.reason, Reason::StillOpen { no_screenshot: true, .. });
    let mut shell = row()
        .key(format!("row-{id}"))
        .w_full()
        .h(ROW_H)
        .px(12.0)
        .gap(12.0)
        .items_center()
        .role("button")
        .label(format!("{}{} {} {}{reason}{}", if entry.fresh { "New: " } else { "" }, entry.name, entry.title, if bare { "No screenshot " } else { "" }, if when.is_empty() { String::new() } else { format!(" {when} ago") }))
        .focusable(true)
        .hover_fill(t.ink.alpha(0.04))
        .child(row().w(name_w).child(words(entry.name.clone(), DATA, t.second).truncate()))
        .child(col().w(0.0).grow(1.0).min_w(0.0).child(words(entry.title.clone(), title, t.ink).truncate()));
    if bare {
        shell = shell.child(chip(k, "No screenshot"));
    }
    shell = shell.child(row().gap(6.0).max_w(220.0).min_w(0.0).items_center().child(dot(mark)).child(words(reason, BODY, ink).truncate())).child(row().w(32.0).justify_end().child(words(when, DATA, t.second)));
    if chosen {
        shell = shell.fill(if k.dark { t.chosen } else { t.panel }).border_sides([0.0, 0.0, 0.0, 2.0], t.marker).a11y_selected(true);
    }
    let (open, pick) = (id.clone(), id);
    shell
        .on_press(move |s: &mut App, tx: &mut Tx| {
            if tx.press_clicks() == 0 { s.open_row(&pick, tx) } else { s.choose_row(&pick) }
        })
        .on_double_press(move |s: &mut App, tx: &mut Tx| s.open_row(&open, tx))
}

fn group(s: &App, k: &Kit, group: &HomeGroup, wide: bool) -> El {
    let t = tone(k.dark);
    let kind = group.kind;
    let total = group.rows.len();
    let shown = s.shown_in(kind).min(total);
    let mut head = row().w_full().h(32.0).px(12.0).gap(8.0).items_center().child(label(group_name(kind), t.second)).child(words(total.to_string(), DATA, t.second)).child(row().grow(1.0));
    if total > kind.limit() {
        let name = if shown < total { format!("Show all {total}") } else { "Show fewer".into() };
        head = head.child(pill(k, &name, Look::Outline).on_press(move |s: &mut App| s.toggle_group(kind)).build(k).key(format!("{}-all", key_of_group(kind))));
    }
    let mut out = col().key(key_of_group(kind)).w_full().role("group").label(group_name(kind)).border_sides([0.0, 0.0, 1.0, 0.0], t.hairline).pb(8.0).child(head);
    out = out.children(group.rows.iter().take(shown).map(|r| line(s, k, r, wide)));
    if group.idle > 0 {
        let text = format!("{} {}nothing to do, waiting for review", group.idle, if total > 0 { "more: " } else { "with " });
        out = out.child(
            row()
                .key("home-idle")
                .w_full()
                .h(ROW_H)
                .px(12.0)
                .items_center()
                .role("button")
                .label(text.clone())
                .focusable(true)
                .hover_fill(t.ink.alpha(0.04))
                .on_press(|s: &mut App, tx: &mut Tx| {
                    s.set_tab(Tab::Mine);
                    s.show(Screen::Inbox, tx);
                })
                .child(words(text, BODY, t.second)),
        );
    }
    out
}

fn strip(s: &App, k: &Kit, wide: bool) -> El {
    let t = tone(k.dark);
    let v = &s.dash.view;
    let mut bar = row().key("home-strip").w_full().h(32.0).px(16.0).gap(16.0).items_center();
    let need = if v.need_you == 0 { "Nothing needs you now.".to_owned() } else { format!("{} {} you", v.need_you, if v.need_you == 1 { "needs" } else { "need" }) };
    bar = bar.child(words(need, TextStyle { weight: 600.0, ..BODY }, if v.need_you > 0 { t.ink } else { t.second }).key("home-need"));
    if v.fresh > 0 {
        let since = s.dash.since.as_ref().filter(|_| wide).map(|c| format!(" since {c}")).unwrap_or_default();
        bar = bar.child(words(format!("{} new{since}", v.fresh), BODY, t.ink).key("home-fresh"));
    }
    if wide {
        for (i, sprint) in v.sprints.iter().take(2).enumerate() {
            let days = if sprint.work_days_left == 1 { "1 work day left".to_owned() } else { format!("{} work days left", sprint.work_days_left) };
            let name = if v.sprints.len() > 1 { format!("{} {}", sprint.place.project, sprint.name) } else { sprint.name.clone() };
            bar = bar.child(words(format!("{name}: {days}, {} h remaining", (sprint.remaining * 100.0).round() / 100.0), BODY, t.second).key(format!("home-sprint-{i}")).truncate());
        }
    } else {
        for g in v.groups.iter().filter(|g| !LEFT.contains(&g.kind) && !g.rows.is_empty()) {
            let kind = g.kind;
            let name = match kind {
                GroupKind::StillOpen => "to close",
                GroupKind::PlanGaps => "plan gaps",
                GroupKind::News => "news",
                _ => "done",
            };
            let text = format!("{} {name}", g.rows.len());
            bar = bar.child(row().key(format!("jump-{}", key_of_group(kind))).h(24.0).px(6.0).items_center().radius(2.0).role("button").label(text.clone()).focusable(true).hover_fill(t.ink.alpha(0.06)).on_press(move |s: &mut App, tx: &mut Tx| s.jump_group(kind, tx)).child(words(text, BODY, t.second)));
        }
    }
    bar = bar.child(row().grow(1.0));
    if v.elsewhere > 0 {
        let text = format!("{} in other projects", v.elsewhere);
        bar = bar.child(
            row().key("home-elsewhere").h(24.0).px(6.0).items_center().radius(2.0).role("button").label(text.clone()).focusable(true).hover_fill(t.ink.alpha(0.06)).on_press(|s: &mut App, tx: &mut Tx| {
                s.choose_project(ALL_PROJECTS);
                s.focus_screen(tx);
            }).child(words(text, BODY, t.danger)),
        );
    }
    bar
}

fn foot(s: &App, k: &Kit) -> El {
    let t = tone(k.dark);
    let mut bar = row().key("home-foot").w_full().h(28.0).px(16.0).gap(16.0).items_center().fill(t.panel).border_sides([1.0, 0.0, 0.0, 0.0], t.hairline);
    for (i, source) in s.dash.data.iter().flat_map(|d| &d.sources).enumerate() {
        let (mark, text, ink) = match &source.state {
            SourceState::Ok => (t.active_dot, source.org.clone(), t.second),
            SourceState::NoCode => (t.second, format!("{}: no code access, PRs not read", source.org), t.second),
            SourceState::Failed(error) => (t.danger, format!("{}: {error}", source.org), t.danger),
        };
        bar = bar.child(row().key(format!("source-{i}")).min_w(0.0).gap(6.0).items_center().child(dot(mark)).child(words(text, BODY, ink).truncate()));
    }
    bar = bar.child(row().grow(1.0));
    if let Some(chosen) = s.chosen_row() {
        bar = bar.child(words(format!("Enter: {}", act_name(chosen)), BODY, t.second).key("home-act").truncate());
    }
    if let Some(error) = &s.dash.error {
        let since = s.dash.at.as_ref().map_or_else(|| "Not read".to_owned(), |at| format!("Not updated since {at}"));
        return bar.child(words(format!("{since}: {error}"), BODY, t.danger).key("home-error").truncate()).child(pill(k, "Try again", Look::Outline).on_press(|s: &mut App| s.read_home()).build(k).key("home-retry"));
    }
    let state = match (&s.dash.at, s.is_reading_home()) {
        (Some(at), false) => format!("Synced {at}"),
        (Some(at), true) => format!("Synced {at}, reading"),
        (None, _) => "Reading".into(),
    };
    bar.child(words(state, BODY, t.second).key("home-synced"))
}

fn plural(count: usize, one: &str) -> String {
    format!("{count} {one}{}", if count == 1 { "" } else { "s" })
}

pub fn view(s: &App, k: &Kit, window: f32) -> El {
    let t = tone(k.dark);
    let page = col().key("home").w_full().grow(1.0).min_h(0.0);
    if s.needs_account() {
        return page.child(no_account(k));
    }
    let wide = window >= 1200.0;
    let scroll = |key: &'static str, name: &'static str| col().key(key).w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).role("region").label(name);
    if s.dash.data.is_none() {
        let mut orgs: Vec<String> = s.keyring.book.holders.iter().filter(|h| h.enabled).map(|h| h.org.to_lowercase()).collect();
        let mut accounts: Vec<String> = s.keyring.book.holders.iter().filter(|h| h.enabled).map(|h| h.account.to_lowercase()).collect();
        for list in [&mut orgs, &mut accounts] {
            list.sort();
            list.dedup();
        }
        let text = match &s.dash.error {
            Some(error) => error.clone(),
            None if orgs.is_empty() => "Reading your accounts".into(),
            None => format!("Reading {}, {}", plural(accounts.len(), "account"), plural(orgs.len(), "organization")),
        };
        let failed = s.dash.error.is_some();
        let mut middle = col().w_full().grow(1.0).min_h(0.0).items_center().justify_center().gap(8.0).child(words(text, ITEM_TITLE, if failed { t.danger } else { t.ink }).key("home-reading").wrap());
        if failed {
            middle = middle.child(pill(k, "Try again", Look::Outline).on_press(|s: &mut App| s.read_home()).build(k).key("home-retry"));
        }
        return page.child(middle);
    }
    let groups = &s.dash.view.groups;
    let nothing = !groups.iter().any(|g| g.kind != GroupKind::DoneToday && !g.rows.is_empty());
    let quiet = nothing.then(|| {
        col()
            .key("home-empty")
            .w_full()
            .px(12.0)
            .py(24.0)
            .gap(4.0)
            .child(words("Nothing needs you now.", BODY_LONG, t.ink))
            .children(s.dash.at.as_ref().map(|at| note(k, format!("Checked {at}"))))
    });
    let of = |left: bool| groups.iter().filter(move |g| LEFT.contains(&g.kind) == left).map(|g| group(s, k, g, wide));
    let body = if wide {
        let main = scroll("home-left", "Pull requests").children(quiet).children(of(true));
        let side = scroll("home-right", "Work items").children(of(false));
        col().key("home-rows").w_full().grow(1.0).min_h(0.0).on_key_preview(|s: &mut App, ev, tx: &mut Tx| s.tab_group(ev, tx)).child(panes::split(s, k, Pane::Home, window, window - RAIL_W, main, side))
    } else {
        col().key("home-rows").w_full().grow(1.0).min_h(0.0).on_key_preview(|s: &mut App, ev, tx: &mut Tx| s.tab_group(ev, tx)).child(scroll("home-left", "What needs you").children(quiet).children(of(true)).children(of(false)))
    };
    page.child(strip(s, k, wide)).child(rule(k)).child(body).child(foot(s, k))
}
