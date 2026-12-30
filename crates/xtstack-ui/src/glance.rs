use rune::{Color, El, LineCap, Shape, Tx, canvas_with, col, row};
use rune_kit::Kit;
use xtstack_core::dates::millis;
use xtstack_core::home::{GroupKind, HomeRow, Reason};

use crate::app::{ALL_PROJECTS, App, Screen, Tab, row_id};
use crate::facts;
use crate::parts::{dot, section_title, words};
use crate::theme::{
    body_small_style, body_style, data_style, figure_big_style, figure_small_style, figure_style,
    space, tone,
};

/// Home fields are square. Depth comes from field changes and hairlines, never rounded cards.
pub const CARD: f32 = 0.0;
pub const GAP: f32 = 16.0;

const SPAN: f32 = 2880.0;

pub fn card(k: &Kit) -> El {
    col().radius(CARD).fill(tone(k.dark).panel)
}

pub fn pad(_tight: bool) -> f32 {
    16.0
}

fn minutes(now: i64, row: &HomeRow) -> Option<f32> {
    let at = row.when.as_deref().and_then(millis)?;
    Some(((now - at) as f32 / 60_000.0).max(0.0))
}

fn place(minutes: f32) -> f32 {
    1.0 - (1.0 + minutes.min(SPAN)).ln() / (1.0 + SPAN).ln()
}

fn cause(reason: &Reason) -> Option<usize> {
    match reason {
        Reason::Comments { .. } => Some(0),
        Reason::CheckFailed { .. } => Some(1),
        Reason::Conflict => Some(2),
        Reason::AuthorAnswered { .. } => Some(3),
        Reason::Required => Some(4),
        _ => None,
    }
}

const CAUSES: [(&str, &str); 5] = [
    ("to answer", "to answer"),
    ("failed check", "failed checks"),
    ("conflict", "conflicts"),
    ("author reply", "author replies"),
    ("to review", "to review"),
];

fn waiting(s: &App) -> Vec<&HomeRow> {
    s.dash
        .view
        .groups
        .iter()
        .flat_map(|g| &g.rows)
        .filter(|r| r.reason.needs_me())
        .collect()
}

/// Time waited as a survey strip: one baseline, log ticks and a 2px mark per waiting pull request.
/// Error marks are failing tests/conflicts; the rest take the on-navy marker. Equal heights:
/// height is not a value. Marks that land on the same moment stack left of the “now” end.
fn waits(marks: Vec<(f32, bool)>, dark: bool) -> El {
    canvas_with(move |[w, h], _| {
        let t = tone(dark);
        let (left, right, base) = (2.0, (w - 2.0).max(2.0), (h - 3.0).max(4.0));
        let mut shape = Shape::new().line(
            [left, base],
            [right, base],
            1.0,
            LineCap::Butt,
            t.on_hero.alpha(0.36),
        );
        for minutes in [0.0, 60.0, 480.0, SPAN] {
            let x = left + place(minutes) * (right - left);
            shape = shape.line(
                [x, base],
                [x, (base - 5.0).max(0.0)],
                1.0,
                LineCap::Butt,
                t.on_hero.alpha(0.5),
            );
        }
        let mut used: Vec<f32> = Vec::new();
        for (at, severe) in &marks {
            let mut x = (left + at * (right - left)).min(right - 2.0);
            while used.iter().any(|slot| (slot - x).abs() < 3.0) && x > left + 2.0 {
                x -= 4.0;
            }
            used.push(x);
            let top = (base - 18.0).max(0.0);
            let ink = if *severe {
                t.on_hero_danger
            } else {
                t.on_hero_marker
            };
            shape = shape.rect([x - 1.0, top, 2.0, (base - top).max(1.0)], ink);
        }
        shape
    })
}

fn severe(reason: &Reason) -> bool {
    matches!(reason, Reason::CheckFailed { .. } | Reason::Conflict)
}

fn hero(s: &App, k: &Kit, tight: bool) -> El {
    let t = tone(k.dark);
    let v = &s.dash.view;
    let now = s.now();
    let rows = waiting(s);
    let untimed = rows.iter().filter(|r| minutes(now, r).is_none()).count();
    let marks: Vec<(f32, bool)> = rows
        .iter()
        .map(|r| (minutes(now, r).map_or(1.0, place), severe(&r.reason)))
        .collect();
    let (snow, pale) = (t.on_hero, t.on_hero_muted);
    let fresh = match (v.fresh, &s.dash.since) {
        (0, _) => "Nothing new".to_owned(),
        (n, Some(at)) => format!("{n} new since {at}"),
        (n, None) => format!("{n} new"),
    };
    let empty_line = rows.is_empty().then(|| {
        words(
            "All clear. No pull request waits for you.",
            body_style(),
            pale,
        )
    });
    let (pad_x, pad_y, gap) = if tight {
        (12.0, 10.0, 6.0)
    } else {
        (16.0, 16.0, 8.0)
    };
    let mut count_col = col()
        .w(if tight { 0.0 } else { 140.0 })
        .min_w(0.0)
        .gap(space::XXS)
        .child(
            words(
                v.need_you.to_string(),
                if tight {
                    figure_style()
                } else {
                    figure_big_style()
                },
                snow,
            )
            .key("home-need"),
        )
        .child(words(fresh, body_style(), pale).key("home-fresh"));
    if tight {
        count_col = count_col.grow(1.0);
        if let Some(line) = empty_line.clone() {
            count_col = count_col.child(line.w_full().wrap());
        }
    }
    let mut body = row()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(space::XXL)
        .items_end();
    if tight {
        body = body.child(count_col);
    } else {
        let ticks = [("2d", SPAN), ("8h", 480.0), ("1h", 60.0), ("now", 0.0)];
        let mut scale = row().w_full().h(16.0).a11y_hidden();
        for (i, (name, _)) in ticks.iter().enumerate() {
            let share = ticks
                .get(i + 1)
                .map_or(0.0, |next| place(next.1) - place(ticks[i].1));
            scale = scale.child(if share > 0.0 {
                row()
                    .w(0.0)
                    .grow(share)
                    .child(words(*name, data_style(), pale))
            } else {
                row().child(words(*name, data_style(), pale))
            });
        }
        let mut side = col().w(0.0).grow(1.0).min_w(0.0).h_full();
        if marks.is_empty() {
            side = side.justify_end().child(
                empty_line
                    .clone()
                    .unwrap_or_else(|| words("", body_style(), pale))
                    .w_full()
                    .wrap(),
            );
        } else {
            let waited = if untimed > 0 {
                format!("Time waited \u{00B7} {untimed} untimed")
            } else {
                "Time waited".to_owned()
            };
            side =
                side.child(row().w_full().justify_end().child(words(
                    waited,
                    body_small_style(),
                    pale,
                )))
                .child(
                    waits(marks, k.dark)
                        .w_full()
                        .h(0.0)
                        .grow(1.0)
                        .min_h(0.0)
                        .label("How long each item has waited, up to 2 days"),
                )
                .child(scale);
        }
        body = body.child(count_col).child(side);
    }
    let mut causes = row().w_full().gap(space::SM).items_center().flex_wrap();
    for (i, (one, many)) in CAUSES.iter().enumerate() {
        let mine: Vec<&&HomeRow> = rows
            .iter()
            .filter(|r| cause(&r.reason) == Some(i))
            .collect();
        let Some(first) = mine.first() else { continue };
        let id = row_id(first);
        let (severe, warm) = (
            severe(&first.reason),
            matches!(
                first.reason,
                Reason::Comments { .. } | Reason::AuthorAnswered { .. }
            ),
        );
        let text = format!(
            "{} {}",
            mine.len(),
            if mine.len() == 1 { one } else { many }
        );
        let (height, font) = if tight {
            (24.0, body_small_style())
        } else {
            (26.0, body_style())
        };
        causes = causes.child(
            row()
                .key(format!("home-cause-{i}"))
                .h(height)
                .px(if tight { space::MD } else { space::DENSE })
                .gap(space::SM)
                .items_center()
                .radius(2.0)
                .fill(t.on_hero.alpha(0.07))
                .border(1.0, t.on_hero.alpha(0.16))
                .hover_fill(t.on_hero.alpha(0.14))
                .role("button")
                .label(text.clone())
                .focusable(true)
                .focus_ring(2.0, 1.0, t.on_hero_marker)
                .on_press(move |s: &mut App, tx: &mut Tx| s.jump_row(&id, tx))
                .child(dot(if severe {
                    t.on_hero_danger
                } else if warm {
                    t.on_hero_marker
                } else {
                    pale
                }))
                .child(words(text, font, snow).truncate()),
        );
    }
    causes = causes.child(row().grow(1.0));
    if v.elsewhere > 0 {
        let text = format!("{} in other projects", v.elsewhere);
        causes = causes.child(
            row()
                .key("home-elsewhere")
                .h(26.0)
                .px(if tight { space::MD } else { space::DENSE })
                .items_center()
                .radius(2.0)
                .hover_fill(t.on_hero.alpha(0.14))
                .role("button")
                .label(text.clone())
                .focusable(true)
                .focus_ring(2.0, 1.0, t.on_hero_marker)
                .on_press(|s: &mut App, tx: &mut Tx| {
                    s.choose_project(ALL_PROJECTS);
                    s.focus_screen(tx);
                })
                .child(words(text, body_style(), pale)),
        );
    }
    col()
        .key("home-hero")
        .w(0.0)
        .grow(1.55)
        .h_full()
        .fill(t.hero)
        .role("group")
        .label("Needs you")
        .child(
            col()
                .w_full()
                .h_full()
                .px(pad_x)
                .py(pad_y)
                .gap(gap)
                .child(section_title("Needs you", snow).role("heading"))
                .child(body)
                .child(causes),
        )
}

struct Step {
    name: &'static str,
    count: usize,
    ink: Color,
    first: Option<String>,
}

fn steps(s: &App, k: &Kit) -> Vec<Step> {
    let t = tone(k.dark);
    let mine = s
        .dash
        .view
        .groups
        .iter()
        .find(|g| g.kind == GroupKind::MyPrs);
    let of = |name, ink, test: fn(&Reason) -> bool| {
        let rows: Vec<&HomeRow> = mine
            .iter()
            .flat_map(|g| &g.rows)
            .filter(|r| test(&r.reason))
            .collect();
        Step {
            name,
            count: rows.len(),
            ink,
            first: rows.first().map(|r| row_id(r)),
        }
    };
    let blocked = |r: &Reason| matches!(r, Reason::CheckFailed { .. } | Reason::Conflict);
    vec![
        Step {
            name: "In review",
            count: s.dash.view.waiting.len(),
            ink: t.ink,
            first: None,
        },
        of("To answer", t.marker, |r| {
            matches!(r, Reason::Comments { .. })
        }),
        of("Blocked", t.danger, blocked),
        of("Ready", t.active, |r| matches!(r, Reason::Ready)),
    ]
}

fn flow(s: &App, k: &Kit, tight: bool) -> El {
    let t = tone(k.dark);
    let steps = steps(s, k);
    let drafts = s
        .dash
        .view
        .groups
        .iter()
        .map(|g| g.idle)
        .sum::<usize>()
        .saturating_sub(s.dash.view.waiting.len());
    let total = steps.iter().map(|s| s.count).sum::<usize>() + drafts;
    let total = if drafts == 0 {
        format!("{total} open")
    } else {
        format!(
            "{total} open, {drafts} draft{}",
            if drafts == 1 { "" } else { "s" }
        )
    };
    let out = card(k)
        .key("home-flow")
        .w(0.0)
        .grow(1.0)
        .h_full()
        .px(pad(tight))
        .py(pad(tight))
        .gap(space::MD)
        .role("group")
        .label("My open pull requests")
        .child(
            row()
                .w_full()
                .items_center()
                .gap(space::MD)
                .child(
                    section_title(
                        if tight {
                            "Pull requests"
                        } else {
                            "My pull requests"
                        },
                        t.ink,
                    )
                    .truncate()
                    .role("heading"),
                )
                .child(row().grow(1.0).min_w(0.0))
                .child(words(total, body_small_style(), t.second).truncate()),
        )
        .child(col().w_full().h(1.0).fill(t.hairline));
    let mut list = col().w_full().grow(1.0).min_h(0.0);
    for (i, step) in steps.into_iter().enumerate() {
        let Step {
            name,
            count,
            ink,
            first,
        } = step;
        let ink = if count == 0 { t.second } else { ink };
        let mut cell = row()
            .key(format!("home-step-{i}"))
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .gap(space::DENSE)
            .items_center()
            .radius(CARD)
            .border_sides(
                if i == 0 {
                    [0.0, 0.0, 0.0, 0.0]
                } else {
                    [1.0, 0.0, 0.0, 0.0]
                },
                t.hairline,
            )
            .child(words(count.to_string(), figure_small_style(), ink).w(44.0))
            .child(
                words(
                    name,
                    body_style(),
                    if count == 0 { t.second } else { t.ink },
                )
                .truncate(),
            )
            .child(row().grow(1.0).min_w(0.0));
        if count > 0 {
            cell = cell
                .role("button")
                .label(format!("{count} {name}"))
                .focusable(true)
                .hover_fill(t.ink.alpha(0.06))
                .on_press(move |s: &mut App, tx: &mut Tx| match &first {
                    Some(id) => s.jump_row(id, tx),
                    None => {
                        s.set_tab(Tab::Mine);
                        s.show(Screen::Inbox, tx);
                    }
                });
        }
        list = list.child(cell);
    }
    out.child(list)
}

pub fn strip(s: &App, k: &Kit, window: (f32, f32)) -> El {
    let t = tone(k.dark);
    let tight = window.0 < 1200.0 || window.1 < 760.0;
    let height = if window.1 >= 720.0 { 256.0 } else { 228.0 };
    row()
        .key("home-strip")
        .w_full()
        .h(height)
        .fill(t.panel)
        .border(1.0, t.hairline)
        .child(hero(s, k, tight))
        .child(rune::el().w(1.0).h_full().fill(t.hairline).a11y_hidden())
        .child(flow(s, k, tight))
        .child(rune::el().w(1.0).h_full().fill(t.hairline).a11y_hidden())
        .child(facts::due(s, k, tight))
}
