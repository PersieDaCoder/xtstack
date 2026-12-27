use xtstack_core::dates::millis;
use xtstack_core::home::{GroupKind, HomeRow, Reason, Tone as Mood};
use rune::{Color, El, ShapeGradient as Gradient, LineCap, Path, Shape, Tx, canvas_with, col, row};
use rune_kit::Kit;

use crate::app::{ALL_PROJECTS, App, Screen, Tab, row_id};
use crate::facts;
use crate::parts::{dot, words};
use crate::theme::{BODY, BODY_SMALL, BRAND_NAVY, DATA, EMBER, ERROR, FIGURE, FIGURE_BIG, FIGURE_SMALL, GLACIER, HEADING, LIMB_PALE, NIGHT, SNOW, tone};

pub const CARD: f32 = 2.0;
pub const GAP: f32 = 12.0;

const SPAN: f32 = 2880.0;

pub fn card(k: &Kit) -> El {
    col().radius(CARD).fill(tone(k.dark).panel)
}

pub fn pad(tight: bool) -> f32 {
    if tight { 14.0 } else { 18.0 }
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

const CAUSES: [(&str, &str); 5] = [("to answer", "to answer"), ("failed check", "failed checks"), ("conflict", "conflicts"), ("author reply", "author replies"), ("to review", "to review")];

fn waiting(s: &App) -> Vec<&HomeRow> {
    s.dash.view.groups.iter().flat_map(|g| &g.rows).filter(|r| r.reason.needs_me()).collect()
}

fn strands(marks: Vec<(f32, bool)>) -> El {
    canvas_with(move |[w, h], _| {
        let (left, right, base) = (4.0, w - 6.0, h - 5.0);
        let mut shape = Shape::new().line([left, base], [right, base], 1.0, LineCap::Butt, SNOW.alpha(0.28));
        for minutes in [0.0, 60.0, 480.0, SPAN] {
            let x = left + place(minutes) * (right - left);
            shape = shape.line([x, base], [x, base - 5.0], 1.0, LineCap::Butt, SNOW.alpha(0.5));
        }
        let most = (base - 6.0).max(8.0);
        for (i, (at, alert)) in marks.iter().enumerate() {
            let x = left + at * (right - left);
            let reach = (right - x) / (right - left).max(1.0);
            let top = base - most * (0.30 + 0.95 * reach + 0.07 * i as f32).min(1.32);
            if reach < 0.03 {
                continue;
            }
            let lean = (right - x) * 0.18;
            let path = Path::new().move_to([x, base]).cubic_to([x + lean, top], [right - lean, top], [right, base]);
            let ink = if *alert { ERROR.alpha(0.95) } else { SNOW.alpha(0.62) };
            shape = shape.stroke_path(&path, 1.25, LineCap::Round, ink);
        }
        for (at, alert) in &marks {
            let x = left + at * (right - left);
            shape = shape.rounded_rect([x - 3.0, base - 3.0, 6.0, 6.0], 3.0, if *alert { ERROR.color() } else { SNOW.color() });
        }
        shape.rounded_rect([right - 5.0, base - 5.0, 10.0, 10.0], 5.0, SNOW.color())
    })
}

fn backdrop(heat: f32) -> El {
    canvas_with(move |[w, h], _| {
        let all = [0.0, 0.0, w, h];
        let clear = |c: crate::theme::Hex| c.alpha(0.0);
        Shape::new()
            .rounded_rect_gradient(all, CARD, Gradient::linear([0.0, 0.0], [w * 0.7, h], [(0.0, NIGHT.alpha(0.55)), (1.0, NIGHT.alpha(0.0))]))
            .rounded_rect_gradient(all, CARD, Gradient::radial([w * 0.94, h * 1.1], [w * 0.75, h * 1.25], [(0.0, GLACIER.alpha(0.95)), (0.5, GLACIER.alpha(0.42)), (1.0, clear(GLACIER))]))
            .rounded_rect_gradient(all, CARD, Gradient::radial([w * 0.62, -h * 0.22], [w * 0.50, h * 0.95], [(0.0, EMBER.alpha(0.95 * heat)), (0.4, EMBER.alpha(0.5 * heat)), (1.0, clear(EMBER))]))
    })
}

fn hero(s: &App, tight: bool) -> El {
    let v = &s.dash.view;
    let now = s.now();
    let rows = waiting(s);
    let alerts = rows.iter().filter(|r| r.reason.tone() == Mood::Alert).count();
    let heat = if rows.is_empty() { 0.0 } else { 0.35 + 0.65 * alerts as f32 / rows.len() as f32 };
    let marks: Vec<(f32, bool)> = rows.iter().filter_map(|r| Some((place(minutes(now, r)?), r.reason.tone() == Mood::Alert))).collect();
    let (snow, pale) = (SNOW.color(), LIMB_PALE.color());
    let fresh = match (v.fresh, &s.dash.since) {
        (0, _) => "Nothing new".to_owned(),
        (n, Some(at)) => format!("{n} new since {at}"),
        (n, None) => format!("{n} new"),
    };
    let count = col()
        .gap(2.0)
        .child(words("Needs you", HEADING, snow).role("heading"))
        .child(row().grow(1.0))
        .child(words(v.need_you.to_string(), if tight { FIGURE } else { FIGURE_BIG }, snow).key("home-need"))
        .child(words(fresh, BODY, pale).key("home-fresh"));
    let mut side = col().w(0.0).grow(1.0).h_full();
    if marks.is_empty() {
        let text = if rows.is_empty() { "All clear. No pull request waits for you." } else { "" };
        side = side.justify_end().items_end().child(words(text, BODY, pale).w_full().wrap());
    } else {
        let ticks = [("2d", SPAN), ("8h", 480.0), ("1h", 60.0), ("now", 0.0)];
        let mut scale = row().w_full().h(16.0).a11y_hidden();
        for (i, (name, _)) in ticks.iter().enumerate() {
            let share = ticks.get(i + 1).map_or(0.0, |next| place(next.1) - place(ticks[i].1));
            scale = scale.child(if share > 0.0 { row().w(0.0).grow(share).child(words(*name, DATA, pale)) } else { row().child(words(*name, DATA, pale)) });
        }
        side = side
            .child(row().w_full().justify_end().child(words("Time waited", BODY_SMALL, pale)))
            .child(strands(marks).w_full().h(0.0).grow(1.0).min_h(0.0).label("How long each item has waited, up to 2 days"))
            .child(scale);
    }
    let mut causes = row().w_full().gap(8.0).items_center().flex_wrap();
    for (i, (one, many)) in CAUSES.iter().enumerate() {
        let mine: Vec<&&HomeRow> = rows.iter().filter(|r| cause(&r.reason) == Some(i)).collect();
        let Some(first) = mine.first() else { continue };
        let (id, alert) = (row_id(first), first.reason.tone() == Mood::Alert);
        let text = format!("{} {}", mine.len(), if mine.len() == 1 { one } else { many });
        causes = causes.child(
            row()
                .key(format!("home-cause-{i}"))
                .h(28.0)
                .px(if tight { 8.0 } else { 12.0 })
                .gap(6.0)
                .items_center()
                .radius(CARD)
                .fill(NIGHT.alpha(0.42))
                .hover_fill(NIGHT.alpha(0.7))
                .role("button")
                .label(text.clone())
                .focusable(true)
                .on_press(move |s: &mut App, tx: &mut Tx| s.jump_row(&id, tx))
                .child(dot(if alert { ERROR.color() } else { snow }))
                .child(words(text, BODY, snow).truncate()),
        );
    }
    causes = causes.child(row().grow(1.0));
    if v.elsewhere > 0 {
        let text = format!("{} in other projects", v.elsewhere);
        causes = causes.child(
            row().key("home-elsewhere").h(28.0).px(10.0).items_center().radius(CARD).hover_fill(NIGHT.alpha(0.42)).role("button").label(text.clone()).focusable(true).on_press(|s: &mut App, tx: &mut Tx| {
                s.choose_project(ALL_PROJECTS);
                s.focus_screen(tx);
            }).child(words(text, BODY, snow)),
        );
    }
    col()
        .key("home-hero")
        .w(0.0)
        .grow(1.5)
        .h_full()
        .radius(CARD)
        .fill(BRAND_NAVY.color())
        .role("group")
        .label("Needs you")
        .child(backdrop(heat).absolute(0.0, 0.0).w_full().h_full().a11y_hidden())
        .child(col().w_full().h_full().px(pad(tight)).py(pad(tight)).gap(12.0).child(row().w_full().grow(1.0).min_h(0.0).gap(20.0).child(count.h_full()).child(side)).child(causes))
}

struct Step {
    name: &'static str,
    count: usize,
    ink: Color,
    solid: bool,
    first: Option<String>,
}

fn steps(s: &App, k: &Kit) -> Vec<Step> {
    let t = tone(k.dark);
    let mine = s.dash.view.groups.iter().find(|g| g.kind == GroupKind::MyPrs);
    let of = |name, ink, solid, test: fn(&Reason) -> bool| {
        let rows: Vec<&HomeRow> = mine.iter().flat_map(|g| &g.rows).filter(|r| test(&r.reason)).collect();
        Step { name, count: rows.len(), ink, solid, first: rows.first().map(|r| row_id(r)) }
    };
    let blocked = |r: &Reason| matches!(r, Reason::CheckFailed { .. } | Reason::Conflict);
    vec![
        Step { name: "In review", count: s.dash.view.waiting.len(), ink: t.second, solid: false, first: None },
        of("To answer", t.danger, false, |r| matches!(r, Reason::Comments { .. })),
        of("Blocked", t.danger, true, blocked),
        of("Ready", t.active_dot, true, |r| matches!(r, Reason::Ready)),
    ]
}

fn hatch(mut shape: Shape, [x, y, w, h]: [f32; 4], ink: Color) -> Shape {
    let mut c = 5.0;
    while c < w + h {
        let (a, b) = ((c - h).max(0.0), c.min(w));
        shape = shape.line([x + a, y + (c - a)], [x + b, y + (c - b)], 1.5, LineCap::Butt, ink);
        c += 6.0;
    }
    shape
}

fn flow(s: &App, k: &Kit, tight: bool) -> El {
    let t = tone(k.dark);
    let steps = steps(s, k);
    let drafts = s.dash.view.groups.iter().map(|g| g.idle).sum::<usize>().saturating_sub(s.dash.view.waiting.len());
    let total = steps.iter().map(|s| s.count).sum::<usize>() + drafts;
    let total = if drafts == 0 { format!("{total} open") } else { format!("{total} open, {drafts} draft{}", if drafts == 1 { "" } else { "s" }) };
    let most = steps.iter().map(|s| s.count).max().unwrap_or(1).max(1) as f32;
    let bars: Vec<(f32, Color, bool)> = steps.iter().map(|s| (s.count as f32 / most, s.ink, s.solid)).collect();
    let chart = canvas_with(move |[w, h], _| {
        let cell = w / bars.len() as f32;
        let (bar, base) = (cell * 0.72, h);
        let tall = |share: f32| if share > 0.0 { (h * share).max(6.0) } else { 2.0 };
        let mut shape = Shape::new();
        for (i, (share, ink, solid)) in bars.iter().enumerate() {
            let (x, high) = (cell * i as f32, tall(*share));
            let rect = [x, base - high, bar, high];
            if let Some((next, _, _)) = bars.get(i + 1) {
                shape = shape.fill([[x + bar, base - high], [x + cell, base - tall(*next)], [x + cell, base], [x + bar, base]], ink.alpha(0.12));
            }
            if *share == 0.0 {
                shape = shape.rect(rect, ink.alpha(0.4));
            } else if *solid {
                shape = shape.rect_gradient(rect, Gradient::vertical(*ink, ink.alpha(0.55)));
            } else {
                shape = hatch(shape.rect(rect, ink.alpha(0.14)), rect, ink.alpha(0.6)).rect([x, base - high, bar, 2.0], *ink);
            }
        }
        shape
    });
    let mut heads = row().w_full().gap(4.0);
    for (i, step) in steps.into_iter().enumerate() {
        let Step { name, count, first, .. } = step;
        let ink = if count == 0 { t.second } else { t.ink };
        let mut head = col().key(format!("home-step-{i}")).w(0.0).grow(1.0).min_w(0.0).radius(CARD).child(words(count.to_string(), FIGURE_SMALL, ink)).child(words(name, BODY_SMALL, t.second).truncate());
        if count > 0 {
            head = head.role("button").label(format!("{count} {name}")).focusable(true).hover_fill(t.ink.alpha(0.06)).on_press(move |s: &mut App, tx: &mut Tx| match &first {
                Some(id) => s.jump_row(id, tx),
                None => {
                    s.set_tab(Tab::Mine);
                    s.show(Screen::Inbox, tx);
                }
            });
        }
        heads = heads.child(head);
    }
    card(k)
        .key("home-flow")
        .w(0.0)
        .grow(1.0)
        .h_full()
        .px(pad(tight)).py(pad(tight))
        .gap(10.0)
        .role("group")
        .label("My open pull requests")
        .child(
            row()
                .w_full()
                .items_center()
                .child(words(if tight { "Pull requests" } else { "My pull requests" }, HEADING, t.ink).truncate().role("heading"))
                .child(row().grow(1.0))
                .child(words(total, BODY, t.second)),
        )
        .child(heads)
        .child(chart.w_full().h(0.0).grow(1.0).min_h(0.0).a11y_hidden())
}

pub fn strip(s: &App, k: &Kit, window: (f32, f32)) -> El {
    let tight = window.0 < 1200.0 || window.1 < 760.0;
    row().key("home-strip").w_full().h(if tight { 216.0 } else { 256.0 }).gap(GAP).child(hero(s, tight)).child(flow(s, k, tight)).child(facts::due(s, k, tight))
}
