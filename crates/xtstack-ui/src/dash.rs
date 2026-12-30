use rune::{El, ScrollSpec, Tx, col, row};
use rune_kit::Kit;
use xtstack_core::home::{GroupKind, HomeGroup, HomeRow, Reason, SourceState, Target, Tone};

use crate::app::{App, Pane, act_name, group_name, row_id};
use crate::facts;
use crate::glance::{self, CARD, GAP, card};
use crate::panes;
use crate::parts::{Look, dot, note, pill, section_title, words};
use crate::theme::{
    body_long_style, body_medium_style, body_semibold_style, body_style, data_style,
    item_title_style, space, tone,
};
use crate::work::no_account;

pub const LINE_H: f32 = 40.0;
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

pub fn age(now: i64, when: Option<&str>) -> String {
    let Some(at) = when.and_then(xtstack_core::dates::millis) else {
        return String::new();
    };
    let minutes = ((now - at) / 60_000).max(0);
    match minutes {
        0..=59 => format!("{minutes}m"),
        60..=1439 => format!("{}h", minutes / 60),
        _ => format!("{}d", minutes / 1440),
    }
}

fn line(s: &App, k: &Kit, entry: &HomeRow, _wide: bool, detail: bool) -> El {
    let t = tone(k.dark);
    let id = row_id(entry);
    let chosen = s.dash.chosen.as_ref() == Some(&id);
    let blocked = matches!(entry.reason, Reason::CheckFailed { .. } | Reason::Conflict);
    let (mark, ink) = match entry.reason.tone() {
        Tone::Alert if blocked => (t.danger, t.danger),
        // Missing plan data is not "failed" and not a new personal event: keep it neutral
        // here; Sprint already marks the missing cells themselves in Error.
        Tone::Alert if matches!(entry.reason, Reason::Gaps(_)) => (t.second, t.second),
        Tone::Alert => (t.marker, t.ink),
        Tone::Info => (t.active_dot, t.ink),
        Tone::Quiet => (t.second, t.second),
    };
    let reason = if entry.more > 0 {
        format!("{} +{}", entry.reason.text(), entry.more)
    } else {
        entry.reason.text()
    };
    let when = age(s.now(), entry.updated.as_deref().or(entry.when.as_deref()));
    let name_w = if matches!(entry.target, Target::Pr(_)) {
        112.0
    } else {
        44.0
    };
    let title = if entry.fresh {
        body_semibold_style()
    } else {
        body_medium_style()
    };
    let bare = matches!(
        &entry.reason,
        Reason::StillOpen {
            no_screenshot: true,
            ..
        }
    );
    let (cells, facts) = if detail {
        facts::cells(s, k, entry)
    } else {
        None
    }
    .unzip();
    let mut shell = row()
        .key(format!("row-{id}"))
        .w_full()
        .h(LINE_H)
        .px(space::XL)
        .gap(space::LG)
        .items_center()
        .radius(CARD)
        .role("button")
        .label(format!(
            "{}{} {} {}{}{reason}{}",
            if entry.fresh { "New: " } else { "" },
            entry.name,
            entry.title,
            facts.unwrap_or_default(),
            if bare { "No screenshot " } else { "" },
            if when.is_empty() {
                String::new()
            } else {
                format!(" {when} ago")
            }
        ))
        .focusable(true)
        .hover_fill(t.ink.alpha(0.04))
        .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
        .child(facts::name(&entry.name, name_w, t.second))
        .child(
            col()
                .w(0.0)
                .grow(1.0)
                .min_w(0.0)
                .child(words(entry.title.clone(), title, t.ink).truncate()),
        );
    let mut why = row()
        .gap(space::SM)
        .max_w(220.0)
        .min_w(0.0)
        .items_center()
        .child(dot(mark))
        .child(
            words(
                if bare {
                    "No screenshot".to_owned()
                } else {
                    reason
                },
                body_style(),
                ink,
            )
            .truncate(),
        );
    if cells.is_some() {
        why = why.w(facts::REASON_W);
    }
    let done = !detail && matches!(entry.reason, Reason::Done(_));
    shell = shell
        .children(cells)
        .children((!done).then_some(why))
        .child(
            row()
                .w(facts::AGE_W)
                .justify_end()
                .child(words(when, data_style(), t.second)),
        );
    if chosen {
        shell = shell
            .fill(t.chosen)
            .border_sides([0.0, 0.0, 0.0, 2.0], t.marker)
            .a11y_selected(true);
    }
    shell.on_press(move |s: &mut App, tx: &mut Tx| s.open_row(&id, tx))
}

fn group(s: &App, k: &Kit, group: &HomeGroup, wide: bool) -> El {
    let t = tone(k.dark);
    let kind = group.kind;
    let total = group.rows.len();
    let shown = s.shown_in(kind).min(total);
    let mut head = row()
        .w_full()
        .h(40.0)
        .px(space::XL)
        .gap(space::LG)
        .items_center()
        .child(section_title(group_name(kind), t.ink).role("heading"))
        .child(words(total.to_string(), data_style(), t.second))
        .child(row().grow(1.0));
    let all = (total > kind.limit()).then(|| {
        let name = if shown < total {
            format!("Show all {total}")
        } else {
            "Show fewer".into()
        };
        pill(k, &name, Look::Quiet)
            .on_press(move |s: &mut App| s.toggle_group(kind))
            .build(k)
            .key(format!("{}-all", key_of_group(kind)))
    });
    let detail = wide && LEFT.contains(&kind);
    head = if detail {
        head.child(facts::columns(k, kind == GroupKind::MyPrs))
            .child(
                row()
                    .w(facts::REASON_W + facts::AGE_W + space::LG)
                    .justify_end()
                    .children(all),
            )
    } else {
        head.children(all)
    };
    let out = card(k)
        .key(key_of_group(kind))
        .w_full()
        .role("group")
        .label(group_name(kind))
        .border(1.0, t.hairline)
        .child(head);
    out.children(
        group
            .rows
            .iter()
            .take(shown)
            .map(|r| line(s, k, r, wide, detail)),
    )
}

fn foot(s: &App, k: &Kit) -> El {
    let t = tone(k.dark);
    let mut bar = row()
        .key("home-foot")
        .w_full()
        .h(32.0)
        .px(space::XL)
        .gap(space::LG)
        .items_center()
        .fill(t.panel)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.hairline);
    for (i, source) in s.dash.data.iter().flat_map(|d| &d.sources).enumerate() {
        let (mark, text, ink) = match &source.state {
            SourceState::Ok => (t.active_dot, source.org.clone(), t.second),
            SourceState::NoCode => (
                t.second,
                format!("{}: no code access, PRs not read", source.org),
                t.second,
            ),
            SourceState::Failed(error) => (t.danger, format!("{}: {error}", source.org), t.danger),
        };
        bar = bar.child(
            row()
                .key(format!("source-{i}"))
                .min_w(0.0)
                .gap(space::SM)
                .items_center()
                .child(dot(mark))
                .child(words(text, body_style(), ink).truncate()),
        );
    }
    bar = bar.child(row().grow(1.0));
    if let Some(chosen) = s.chosen_row() {
        bar = bar.child(
            words(
                format!("Enter: {}", act_name(chosen)),
                body_style(),
                t.second,
            )
            .key("home-act")
            .truncate(),
        );
    }
    if let Some(error) = &s.dash.error {
        let since = s.dash.at.as_ref().map_or_else(
            || "Not read".to_owned(),
            |at| format!("Not updated since {at}"),
        );
        bar = bar
            .child(
                words(format!("{since}: {error}"), body_style(), t.danger)
                    .key("home-error")
                    .truncate(),
            )
            .child(
                pill(k, "Try again", Look::Outline)
                    .on_press(|s: &mut App| s.read_home())
                    .build(k)
                    .key("home-retry"),
            );
    }
    bar.child(crate::account_button(s, k))
}

fn plural(count: usize, one: &str) -> String {
    format!("{count} {one}{}", if count == 1 { "" } else { "s" })
}

pub fn view(s: &App, k: &Kit, size: (f32, f32)) -> El {
    let t = tone(k.dark);
    let page = col().key("home").w_full().grow(1.0).min_h(0.0);
    if s.needs_account() {
        return page.child(no_account(k));
    }
    let window = size.0;
    let wide = window >= 1200.0;
    let scroll = |key: &'static str, name: &'static str| {
        col()
            .key(key)
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .gap(GAP)
            .pb(GAP)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .role("region")
            .label(name)
    };
    if s.dash.data.is_none() {
        let mut orgs: Vec<String> = s
            .keyring
            .book
            .holders
            .iter()
            .filter(|h| h.enabled)
            .map(|h| h.org.to_lowercase())
            .collect();
        let mut accounts: Vec<String> = s
            .keyring
            .book
            .holders
            .iter()
            .filter(|h| h.enabled)
            .map(|h| h.account.to_lowercase())
            .collect();
        for list in [&mut orgs, &mut accounts] {
            list.sort();
            list.dedup();
        }
        let text = match &s.dash.error {
            Some(error) => error.clone(),
            None if orgs.is_empty() => "Reading your accounts".into(),
            None => format!(
                "Reading {}, {}",
                plural(accounts.len(), "account"),
                plural(orgs.len(), "organization")
            ),
        };
        let failed = s.dash.error.is_some();
        let mut middle = col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .items_center()
            .justify_center()
            .gap(space::MD)
            .child(
                words(
                    text,
                    item_title_style(),
                    if failed { t.danger } else { t.ink },
                )
                .key("home-reading")
                .wrap(),
            );
        if failed {
            middle = middle.child(
                pill(k, "Try again", Look::Outline)
                    .on_press(|s: &mut App| s.read_home())
                    .build(k)
                    .key("home-retry"),
            );
        }
        return page.child(middle);
    }
    let groups = &s.dash.view.groups;
    let nothing = !groups
        .iter()
        .any(|g| g.kind != GroupKind::DoneToday && !g.rows.is_empty());
    let quiet = nothing.then(|| {
        col()
            .key("home-empty")
            .w_full()
            .px(space::XL)
            .py(space::XXXL)
            .gap(space::XS)
            .child(words("Nothing needs you now.", body_long_style(), t.ink))
            .children(
                s.dash
                    .at
                    .as_ref()
                    .map(|at| note(k, format!("Checked {at}"))),
            )
    });
    let of = |left: bool| {
        groups
            .iter()
            .filter(move |g| LEFT.contains(&g.kind) == left && !g.rows.is_empty())
            .map(|g| group(s, k, g, wide))
    };
    let (talk, waiting, progress) = (
        facts::talk(s, k),
        facts::waiting(s, k),
        facts::progress(s, k),
    );
    let body = if wide {
        let half = |card: El| col().w(0.0).grow(1.0).min_w(0.0).child(card);
        let pair = row()
            .w_full()
            .gap(GAP)
            .items_start()
            .children(talk.map(half))
            .children(waiting.map(half));
        let main = scroll("home-left", "Pull requests")
            .pr(GAP / 2.0)
            .children(quiet)
            .children(of(true))
            .child(pair);
        let side = scroll("home-right", "Work items")
            .pl(GAP / 2.0)
            .children(of(false))
            .children(progress);
        col()
            .key("home-rows")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .on_key_preview(|s: &mut App, ev, tx: &mut Tx| s.tab_group(ev, tx))
            .child(panes::split(
                s,
                k,
                Pane::Home,
                window,
                window - s.rail_w() - 2.0 * GAP,
                main,
                side,
            ))
    } else {
        col()
            .key("home-rows")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .on_key_preview(|s: &mut App, ev, tx: &mut Tx| s.tab_group(ev, tx))
            .child(
                scroll("home-left", "What needs you")
                    .children(quiet)
                    .children(of(true))
                    .children(talk)
                    .children(waiting)
                    .children(of(false))
                    .children(progress),
            )
    };
    let board = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(GAP)
        .pt(GAP)
        .gap(GAP)
        .child(glance::strip(s, k, size))
        .child(body);
    page.child(board).child(foot(s, k))
}
