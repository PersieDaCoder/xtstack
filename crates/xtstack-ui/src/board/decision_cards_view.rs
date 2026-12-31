//! The cards that ask for a decision: a mascot, what it is about, and one or two buttons.

use rune::{El, ScrollSpec, Tx, col, row};
use rune_kit::Kit;
use xtstack_core::home::home_view_model::{HomeRow, Reason};

use crate::app::{App, Screen};
use crate::home::home_state::row_id;
use crate::home::home_view::age;
use crate::widgets::bot_icons::{BotKind, mascot};
use crate::widgets::controls::{Look, note, pill, section_title, words};
use crate::widgets::theme::{corner, space, tone};
use crate::widgets::type_styles::{body_medium_style, body_small_style};

const MOST: usize = 12;

fn act(reason: &Reason) -> &'static str {
    match reason {
        Reason::Comments { .. } => "Answer",
        Reason::CheckFailed { .. } => "See checks",
        Reason::Conflict => "See conflict",
        _ => "Open",
    }
}

pub fn card(s: &App, k: &Kit, bot: BotKind, item: &HomeRow) -> El {
    let t = tone(k.dark);
    let id = row_id(item);
    let when = age(s.now(), item.updated.as_deref().or(item.when.as_deref()));
    let about = [item.name.clone(), item.reason.text(), when].into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" \u{00B7} ");
    let vote = s.may_approve(bot, item);
    let (look, main) = (id.clone(), id.clone());
    let press = move |s: &mut App, tx: &mut Tx| if vote { s.approve_row(&main, tx) } else { s.look_row(&main, tx) };
    let name = if vote { "Approve" } else { act(&item.reason) };
    let mut buttons = row().w_full().gap(space::MD).justify_end();
    if vote {
        buttons = buttons.child(
            pill(k, "Look", Look::Ghost).on_press(move |s: &mut App, tx: &mut Tx| s.look_row(&look, tx)).build(k).key(format!("look-{id}")),
        );
    }
    buttons = buttons.child(pill(k, name, Look::Primary).on_press(press).build(k).key(format!("decide-{id}")));
    col()
        .key(format!("decision-{id}"))
        .w_full()
        .px(space::CARD)
        .py(space::CARD)
        .gap(space::DENSE)
        .radius(corner::CARD)
        .fill(t.canvas)
        .border(1.0, t.hairline)
        .role("group")
        .label(format!("{}: {}", bot.name(), item.title))
        .child(
            row().w_full().gap(space::LG).items_center().child(mascot(bot, 32.0)).child(
                col()
                    .w(0.0)
                    .grow(1.0)
                    .min_w(0.0)
                    .child(words(item.title.clone(), body_medium_style(), t.ink).w_full().max_lines(2).help(item.title.clone()))
                    .child(words(about.clone(), body_small_style(), t.second).w_full().truncate().help(about)),
            ),
        )
        .child(buttons)
}

pub fn panel(s: &App, k: &Kit, width: f32) -> El {
    let t = tone(k.dark);
    let all = s.decisions();
    let head = match all.len() {
        0 => "Nothing needs a decision".to_owned(),
        1 => "I need you for 1 decision".to_owned(),
        n => format!("I need you for {n} decisions"),
    };
    let mut list = col()
        .key("decisions")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(space::XL)
        .pb(space::XL)
        .gap(space::DENSE)
        .scroll(ScrollSpec { stick_bottom: false })
        .role("region")
        .label("Decisions");
    if all.is_empty() {
        let text = if s.dash.data.is_none() { "Reading your accounts." } else { "Reviews, comments and failed checks show here." };
        list = list.child(note(k, text));
    }
    let more = all.len().saturating_sub(MOST);
    list = list.children(all.into_iter().take(MOST).map(|(bot, item)| card(s, k, bot, item)));
    if more > 0 {
        list = list.child(
            pill(k, &format!("Show {more} more on Home"), Look::Quiet)
                .on_press(|s: &mut App, tx: &mut Tx| s.show(Screen::Home, tx))
                .build(k)
                .key("decisions-more"),
        );
    }
    col()
        .key("decision-panel")
        .w(width)
        .h_full()
        .fill(t.canvas)
        .border_sides([0.0, 0.0, 0.0, 1.0], t.hairline)
        .child(row().w_full().h(52.0).px(space::XL).items_center().child(section_title(head, t.ink).role("heading").truncate()))
        .child(list)
}
