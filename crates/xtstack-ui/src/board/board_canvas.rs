//! The board: the way of a pull request from the work to the merge, on a dot grid that pans and
//! zooms. Each card shows a live count and opens its queue.

use rune::{Color, El, LineCap, Shape, Tx, col, el, icon, row};
use xtstack_kit::base::{Canvas, Kit};

use crate::app::{App, Screen};
use crate::home::home_state::row_id;
use crate::pull_requests::pr_filter_state::Tab;
use crate::shell::command_palette_state::Command;
use crate::shell::sidebar_view::skills;
use xtstack_kit::badges::{disc_mark, share_bar};
use xtstack_kit::bot_icons::{BotKind, mascot};
use xtstack_kit::connector_lines::{End, curve, dashed, elbow, foot, left, right, solid, top};
use xtstack_kit::controls::{avatar_at, words};
use xtstack_kit::design_tokens::DOT_PITCH;
use xtstack_kit::icons;
use xtstack_kit::surfaces::dot_grid;
use xtstack_kit::theme::{Role, RoleTone, active, corner, space, tone};
use xtstack_kit::type_styles::{body_long_style, body_medium_style, body_semibold_style, body_small_style, body_style, code_style};

pub const CANVAS_KEY: &str = "board-canvas";
pub const WORLD: [f32; 2] = [690.0, 890.0];
/// Below this scale the text of the cards is too small, so the board pans.
const MIN_SCALE: f32 = 0.8;

/// The anchors of the connectors, in the order that `links` reads them.
const ANCHORS: [&str; 14] = [
    "node-mine",
    "node-asked",
    "node-items",
    "node-sorter",
    "node-ready",
    "node-blocked",
    "node-checks",
    "node-next",
    "node-replier",
    "node-rule",
    "node-skills",
    "node-question",
    "node-open",
    "node-you",
];

fn role_tone(k: &Kit, role: Role) -> RoleTone {
    role.tone(active().theme, k.dark)
}

fn pressable(k: &Kit, node: El, label: String, act: impl Fn(&mut App, &mut Tx) + 'static) -> El {
    let t = tone(k.dark);
    node.role("button")
        .label(label)
        .focusable(true)
        .focus_ring(2.0, 2.0, t.marker)
        .hover_border(t.marker)
        .on_press(move |s: &mut App, tx: &mut Tx| act(s, tx))
}

fn frame(key: &'static str, [x, y, w, h]: [f32; 4], fill: Color, stroke: Color) -> El {
    col().key(key).absolute(x, y).size(w, h).radius(corner::CARD).fill(fill).border(1.0, stroke)
}

fn plural(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

fn input(k: &Kit, key: &'static str, y: f32, text: String, act: impl Fn(&mut App, &mut Tx) + 'static) -> El {
    let t = tone(k.dark);
    let node = frame(key, [30.0, y, 180.0, 40.0], t.canvas, t.outline)
        .items_center()
        .justify_center()
        .px(space::MD)
        .child(words(text.clone(), body_style(), t.ink).truncate());
    pressable(k, node, text, act)
}

/// A mascot with its name and a line of text under it.
fn bot(s: &App, k: &Kit, key: &'static str, kind: BotKind, [x, y]: [f32; 2], size: f32, note: String) -> [El; 2] {
    let t = tone(k.dark);
    let count = s.bot_count(kind);
    let figure = pressable(
        k,
        el().key(key).absolute(x - size / 2.0, y).size(size, size).radius(corner::CARD).child(mascot(kind, size)),
        format!("{}: {count}", kind.name()),
        move |s, tx| s.open_bot(kind, tx),
    );
    let caption = col()
        .absolute(x - 80.0, y + size + 8.0)
        .w(160.0)
        .items_center()
        .child(words(kind.name(), body_semibold_style(), t.ink))
        .child(words(note, body_small_style(), t.second).truncate());
    [figure, caption]
}

fn verdict(s: &App, k: &Kit, key: &'static str, kind: BotKind, role: Role, y: f32, note: &'static str) -> El {
    let (t, hue) = (tone(k.dark), role_tone(k, role));
    let count = s.bot_count(kind);
    let node = frame(key, [446.0, y, 214.0, 60.0], hue.tint, hue.stroke).child(
        row()
            .size(214.0, 60.0)
            .px(space::LG)
            .gap(space::DENSE)
            .items_center()
            .child(disc_mark(hue.solid, role == Role::Green, 24.0))
            .child(
                col()
                    .w(0.0)
                    .grow(1.0)
                    .min_w(0.0)
                    .child(words(format!("{count} {}", kind.name().to_lowercase()), body_semibold_style(), t.ink).truncate())
                    .child(words(note, body_small_style(), t.second).truncate()),
            ),
    );
    pressable(k, node, format!("{count} {} {note}", kind.name()), move |s, tx| s.open_bot(kind, tx))
}

fn checks(s: &App, k: &Kit) -> El {
    let (t, hue) = (tone(k.dark), role_tone(k, Role::Blue));
    let tally = s.tally();
    let node = frame("node-checks", [30.0, 206.0, 630.0, 164.0], hue.tint, hue.stroke).child(
        row()
            .size(630.0, 164.0)
            .px(space::XXXL)
            .gap(space::XL)
            .items_center()
            .child(
                col()
                    .w(0.0)
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(space::DENSE)
                    .child(words("Checks on my open pull requests", body_long_style(), t.ink))
                    .child(share_bar(k, "Pass", tally.pass, tally.total, Role::Green))
                    .child(share_bar(k, "Fail", tally.fail, tally.total, Role::Red)),
            )
            .child(
                col()
                    .w(92.0)
                    .items_center()
                    .gap(space::SM)
                    .child(mascot(BotKind::Scout, 62.0))
                    .child(words(BotKind::Scout.name(), body_semibold_style(), t.ink))
                    .child(words(format!("{} wait", s.bot_count(BotKind::Scout)), body_small_style(), t.second)),
            ),
    );
    let label = format!(
        "Checks on my open pull requests Pass {} of {all} Fail {} of {all} {} {} wait",
        tally.pass,
        tally.fail,
        BotKind::Scout.name(),
        s.bot_count(BotKind::Scout),
        all = tally.total,
    );
    pressable(k, node, label, |s, tx| s.open_bot(BotKind::Scout, tx))
}

/// The bubble with the pull request that waits for an answer, and the rule before a merge.
fn answers(s: &App, k: &Kit) -> Vec<El> {
    let (t, teal) = (tone(k.dark), role_tone(k, Role::Teal));
    let next = s.bot_rows(BotKind::Replier).first().map(|r| r.title.clone());
    let text = next.unwrap_or_else(|| "No comment waits for you.".into());
    let bubble = col()
        .key("node-next")
        .absolute(30.0, 420.0)
        .size(188.0, 92.0)
        .px(space::XL)
        .py(space::LG)
        .shape(
            Shape::new()
                .fill_svg("M12.5 .5H175.5A12 12 0 0 1 187.5 12.5V59.5A12 12 0 0 1 175.5 71.5H56L34 90V71.5H12.5A12 12 0 0 1 .5 59.5V12.5A12 12 0 0 1 12.5 .5Z", t.canvas)
                .stroke_svg("M12.5 .5H175.5A12 12 0 0 1 187.5 12.5V59.5A12 12 0 0 1 175.5 71.5H56L34 90V71.5H12.5A12 12 0 0 1 .5 59.5V12.5A12 12 0 0 1 12.5 .5Z", 1.0, LineCap::Round, t.outline),
        )
        .child(words(text.clone(), body_style(), t.ink).w_full().max_lines(2).help(text.clone()));
    let bubble = pressable(k, bubble, format!("Next to answer: {text}"), |s, tx| s.open_bot(BotKind::Replier, tx));
    let tally = s.tally();
    let mut rule = frame("node-rule", [404.0, 406.0, 256.0, 118.0], teal.tint, teal.stroke)
        .px(space::XL)
        .py(space::LG)
        .gap(space::XS)
        .role("group")
        .label("Before a merge")
        .child(words("Before a merge", body_semibold_style(), t.ink));
    for (name, done) in [("checks pass", tally.pass), ("comments are answered", tally.answered), ("no conflicts", tally.clean)] {
        let all = done == tally.total;
        rule = rule.child(
            row()
                .h(22.0)
                .gap(space::MD)
                .items_center()
                .child(disc_mark(if all { teal.solid } else { t.third }, all, 16.0))
                .child(words(format!("{done} of {}: {name}", tally.total), body_style(), t.ink).truncate()),
        );
    }
    let mut out = vec![bubble, rule];
    out.extend(bot(s, k, "node-replier", BotKind::Replier, [311.0, 424.0], 68.0, plural(s.bot_count(BotKind::Replier), "waits", "wait")));
    out
}

fn question(s: &App, k: &Kit) -> Vec<El> {
    let (t, purple, green) = (tone(k.dark), role_tone(k, Role::Purple), role_tone(k, Role::Green));
    let mut files = frame("node-skills", [30.0, 606.0, 186.0, 156.0], purple.tint, purple.stroke)
        .px(space::XL)
        .py(space::LG)
        .gap(space::XS)
        .role("group")
        .label("Commands")
        .child(words("Commands", body_semibold_style(), t.ink));
    for (slash, command) in skills(s).into_iter().take(3) {
        files = files.child(command_row(k, slash, command, purple.solid));
    }
    let diamond = el()
        .key("node-question")
        .absolute(249.0, 578.0)
        .size(220.0, 186.0)
        .role("group")
        .label("Does something need you?")
        .shape(Shape::new().fill(vec![[110.0, 1.0], [219.0, 93.0], [110.0, 185.0], [1.0, 93.0]], t.canvas).stroke_with(
            vec![[110.0, 1.0], [219.0, 93.0], [110.0, 185.0], [1.0, 93.0]],
            true,
            1.5,
            LineCap::Round,
            t.ink,
        ))
        .child(col().size(220.0, 186.0).center().child(words("does something", body_semibold_style(), t.ink)).child(words(
            "need you?",
            body_semibold_style(),
            t.ink,
        )));
    let first = s.decisions().first().map(|(_, r)| row_id(r));
    let go = first.is_some();
    // White on the solid green is below 4.5, so the pill takes the dark step of the hue.
    let fill = if go { Color::srgb(0x0F7A4C) } else { t.lift };
    let open = row()
        .key("node-open")
        .absolute(540.0, 643.0)
        .size(112.0, 56.0)
        .center()
        .radius(corner::PILL)
        .fill(fill)
        .border(1.0, if go { fill } else { t.hairline })
        .child(words(if go { "open it" } else { "all clear" }, body_semibold_style(), if go { Color::WHITE } else { t.second }));
    let open = match first {
        Some(id) => pressable(k, open, "Open it: the next decision".into(), move |s, tx| s.look_row(&id, tx)),
        None => open,
    };
    let name = s.accounts.first().map_or("You", |a| a.display_name.as_str()).to_owned();
    let done = s
        .dash
        .view
        .groups
        .iter()
        .filter(|g| g.kind == xtstack_core::home::home_view_model::GroupKind::DoneToday)
        .map(|g| g.rows.len())
        .sum::<usize>();
    let you = el()
        .key("node-you")
        .absolute(323.0, 806.0)
        .size(72.0, 72.0)
        .radius(corner::PILL)
        .border(1.5, t.ink)
        .child(avatar_at(s, k, &name, 72.0));
    let caption = col().absolute(411.0, 823.0).w(242.0).child(words("You are up to date", body_semibold_style(), t.ink)).child(words(
        format!("{done} done today"),
        body_small_style(),
        t.second,
    ));
    let tag = |x: f32, y: f32, text: &'static str, ink: Color| el().absolute(x, y).child(words(text, body_medium_style(), ink));
    vec![
        files,
        diamond,
        open,
        you,
        caption,
        tag(492.0, 646.0, "yes", green.label),
        tag(370.0, 774.0, "no", t.ink),
        tag(134.0, 384.0, "next", t.second),
    ]
}

fn command_row(k: &Kit, slash: &'static str, command: Command, ink: Color) -> El {
    let t = tone(k.dark);
    row()
        .key(format!("board{slash}"))
        .w_full()
        .h(32.0)
        .gap(space::DENSE)
        .items_center()
        .radius(corner::CHIP)
        .hover_fill(t.ink.alpha(0.06))
        .role("button")
        .label(command.name())
        .help(command.name())
        .focusable(true)
        .on_press(move |s: &mut App, tx: &mut Tx| s.run_command(command, tx))
        .child(icon(&icons::PAGE, 16.0).color(ink))
        .child(words(slash, code_style(), t.ink))
}

/// Every connector in one shape, from the rectangles that the cards have after layout.
fn links(r: [[f32; 4]; 14], shape: Shape, ink: Color, [red, green, purple]: [Color; 3]) -> Shape {
    let [mine, asked, items, sorter, ready, blocked, checks, next, replier, rule, skills, question, open, you] = r;
    let pad = |p: [f32; 2], x: f32, y: f32| [p[0] + x, p[1] + y];
    let mut shape = shape;
    for from in [mine, asked, items] {
        shape = solid(shape, curve(right(from), pad(left(sorter), -8.0, 0.0)), End::Plain, ink);
    }
    shape = solid(shape, curve(pad(right(sorter), 8.0, -14.0), pad(left(ready), -4.0, 0.0)), End::Arrow, ink);
    shape = solid(shape, curve(pad(right(sorter), 8.0, 14.0), pad(left(blocked), -4.0, 0.0)), End::Arrow, red);
    let (from, to) = (right(ready), pad(right(checks), 4.0, 0.0));
    let lane = from[0].max(to[0]) + 13.0;
    shape = solid(shape, elbow(&[from, [lane, from[1]], [lane, to[1]], to], 10.0), End::Arrow, ink);
    let down = checks[0] + 90.0;
    shape = solid(shape, vec![[down, checks[1] + checks[3]], [down, next[1] - 4.0]], End::Arrow, ink);
    // The bubble has a tail, so its middle is the middle of the box above the tail.
    let level = replier[1] + replier[3] / 2.0;
    shape = solid(shape, vec![[next[0] + next[2] + 5.0, level], [replier[0] - 8.0, level]], End::Arrow, ink);
    shape = solid(shape, vec![[replier[0] + replier[2] + 8.0, level], [rule[0] - 4.0, level]], End::Arrow, ink);
    let (from, to) = (foot(rule), pad(top(question), 0.0, -4.0));
    let level = from[1] + (to[1] - from[1]) * 0.6;
    shape = solid(shape, elbow(&[from, [from[0], level], [to[0], level], to], 14.0), End::Arrow, ink);
    let level = question[1] + question[3] / 2.0;
    shape = solid(shape, vec![[skills[0] + skills[2], level], [question[0] - 3.0, level]], End::Arrow, purple);
    shape = solid(shape, vec![right(question), pad(left(open), -4.0, 0.0)], End::Arrow, green);
    shape = solid(shape, vec![foot(question), pad(top(you), 0.0, -4.0)], End::Arrow, ink);
    let (from, to) = (pad(left(you), -4.0, 0.0), pad(foot(skills), 0.0, 4.0));
    dashed(shape, &elbow(&[from, [to[0], from[1]], to], 14.0), purple)
}

/// The dots reach past the cards so that they fill the pane.
fn dots(k: &Kit, reach: [f32; 2]) -> El {
    let edge = |v: f32| (v / DOT_PITCH).ceil() * DOT_PITCH;
    let (x, y) = (edge(reach[0]), edge(reach[1]));
    dot_grid(k).absolute(-x, -y).size(WORLD[0] + 2.0 * x, WORLD[1] + 2.0 * y)
}

pub fn board(s: &App, k: &Kit, pane: [f32; 2]) -> El {
    let t = tone(k.dark);
    let hues = [Role::Red, Role::Green, Role::Purple].map(|role| role_tone(k, role).solid);
    let ink = t.ink;
    let lines =
        el().absolute(0.0, 0.0).size(WORLD[0], WORLD[1]).a11y_hidden().shape_between(ANCHORS.map(str::to_owned), move |rects, shape| {
            match rects {
                Some(rects) => links(rects, shape, ink, hues),
                None => shape,
            }
        });
    let reach = [0, 1].map(|i| ((pane[i] / MIN_SCALE - WORLD[i]) / 2.0).max(0.0) + 4.0 * DOT_PITCH);
    let mine = s.tab_count(Tab::Mine);
    let asked = s.bot_count(BotKind::Reviewer);
    let content = el()
        .child(dots(k, reach))
        .child(input(k, "node-mine", 22.0, plural(mine, "pull request of mine", "pull requests of mine"), |s, tx| {
            s.set_tab(Tab::Mine);
            s.show(Screen::PrList, tx);
        }))
        .child(input(k, "node-asked", 72.0, plural(asked, "review for me", "reviews for me"), |s, tx| s.open_bot(BotKind::Reviewer, tx)))
        .child(input(k, "node-items", 122.0, plural(s.in_scope, "work item", "work items"), |s, tx| s.show(Screen::Work, tx)))
        .children(bot(s, k, "node-sorter", BotKind::Reviewer, [312.0, 55.0], 74.0, plural(asked, "waits for you", "wait for you")))
        .child(verdict(s, k, "node-ready", BotKind::Lander, Role::Green, 22.0, "all checks pass"))
        .child(verdict(s, k, "node-blocked", BotKind::Fixer, Role::Red, 126.0, "a failed check or a conflict"))
        .child(checks(s, k))
        .children(answers(s, k))
        .children(question(s, k))
        .child(lines);
    Canvas::new(|s: &mut App| &mut s.zoom, WORLD, content)
        .key(CANVAS_KEY)
        .label("Board: the way of a pull request. Plus and minus zoom, 0 fits")
        .padding(space::XL)
        .min_scale(MIN_SCALE)
        .max_scale(2.0)
        .build(&s.zoom, pane)
        .role("document")
        .focus_ring(2.0, -2.0, t.marker)
        // The canvas takes 0 with or without Cmd. Cmd+0 stays "All projects" on every screen.
        .on_key_preview(|s: &mut App, ev, tx: &mut Tx| {
            let all = ev.is_command('0');
            if all {
                s.show_everywhere(Screen::Board, tx);
            }
            all
        })
}
