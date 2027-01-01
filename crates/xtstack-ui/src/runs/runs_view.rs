//! The Runs screen: one card for each session that does a task.

use rune::{El, ScrollSpec, Tx, col, row};
use xtstack_core::runs::run_model::{Multiplexer, Run, RunState, STEPS};
use xtstack_kit::base::Kit;

use crate::app::{App, clock_of};
use crate::runs::runs_state::bot_of_run;
use xtstack_kit::badges::{step_bars, tag};
use xtstack_kit::bot_icons::mascot;
use xtstack_kit::controls::{Look, callout, card, note, pill, rule, screen_title, words};
use xtstack_kit::theme::{Role, space, tone};
use xtstack_kit::type_styles::{body_semibold_style, body_small_style, body_style, data_style};

fn role_of(state: RunState) -> Role {
    match state {
        RunState::Starting | RunState::Working | RunState::Running => Role::Blue,
        RunState::NeedsYou(_) => Role::Orange,
        RunState::YourTurn | RunState::Finished => Role::Purple,
        RunState::Failed | RunState::Broken => Role::Red,
        RunState::Ended | RunState::Closed => Role::Brown,
    }
}

/// Work items or pull requests that a card shows as buttons.
const SUBJECTS: usize = 8;

/// What the task is about. Each one opens in XTStack.
/// Five bars. The steps up to the newest one are filled.
fn progress(k: &Kit, run: &Run) -> Option<El> {
    let line = run.step_line()?;
    let done = run.step_number().unwrap_or(0);
    let bars = (done > 0).then(|| step_bars(k, done, STEPS.len(), role_of(run.state).solid()));
    Some(col().w_full().gap(space::XS).child(words(line, body_small_style(), tone(k.dark).second)).children(bars))
}

fn subjects(k: &Kit, at: usize, run: &Run) -> El {
    let mut out = row().w(0.0).grow(1.0).min_w(0.0).flex_wrap().gap(space::XS).items_center();
    for (n, subject) in run.subjects.iter().take(SUBJECTS).enumerate() {
        let (target, noun) = (subject.clone(), subject.noun().to_lowercase());
        out = out.child(
            pill(k, &subject.name(), Look::Outline)
                .help(format!("Open {noun} {}: {}", subject.name(), subject.title))
                .on_press(move |s: &mut App, tx: &mut Tx| s.open_subject(&target, tx))
                .build(k)
                .key(format!("run-item-{at}-{n}")),
        );
    }
    if run.subjects.len() > SUBJECTS {
        out = out.child(note(k, format!("and {} more", run.subjects.len() - SUBJECTS)));
    }
    out
}

/// What the user can do, when the state alone does not tell it.
fn tip_of(run: &Run) -> Option<String> {
    let (name, holder) = (run.agent.name(), run.holder.name());
    Some(match run.state {
        RunState::NeedsYou(_) if !run.seen => format!("{name} asks something before it starts. Open it in {holder} to answer."),
        RunState::Running if !run.holder.hears_agents() => {
            format!("{name} is open in {holder}. Look there if it needs you.")
        }
        RunState::Running if run.agent.stays_open() => format!("{name} does not report what it does. Look in {holder} if it needs you."),
        RunState::Finished if run.agent.stays_open() => format!("{name} was closed without an error."),
        RunState::Finished => format!("{name} is done. Its answer is in {holder}. Close the session there when you have read it."),
        RunState::Broken => format!("{name} stopped with an error. Open it in {holder} to read it."),
        _ => return None,
    })
}

fn run_card(k: &Kit, at: usize, run: &Run) -> El {
    let t = tone(k.dark);
    let (show, remove) = (run.block.clone(), run.block.clone());
    let look = if run.state.waits_for_user() { Look::Primary } else { Look::Outline };
    let head = row()
        .w_full()
        .gap(space::LG)
        .items_center()
        .child(mascot(bot_of_run(run), 36.0))
        .child(
            col().w(0.0).grow(1.0).min_w(0.0).child(words(run.title(), body_semibold_style(), t.ink).w_full().truncate()).child(
                words(
                    format!("{} \u{00B7} {} \u{00B7} started {}", run.kind.name(), run.agent.name(), clock_of(run.started)),
                    body_style(),
                    t.second,
                )
                .w_full()
                .truncate(),
            ),
        )
        .child(tag(k, role_of(run.state), run.state.name()));
    let foot = row()
        .w_full()
        .gap(space::MD)
        .items_center()
        .child(subjects(k, at, run))
        .child(
            pill(k, "Remove", Look::Quiet)
                .help("Stop the tracking. The session stays open")
                .on_press(move |s: &mut App| s.remove_run(&remove))
                .build(k)
                .key(format!("run-remove-{at}")),
        )
        .child(pill(k, run.holder.open_name(), look).on_press(move |s: &mut App| s.show_run(&show)).build(k).key(format!("run-show-{at}")));
    let tip = tip_of(run).map(|text| words(text, body_style(), t.ink).wrap());
    card(k)
        .key(format!("run-{at}"))
        .role("group")
        .label(format!("{} {}", run.label, run.state.name()))
        .child(col().w_full().px(space::XL).py(space::XL).gap(space::LG).child(head).children(tip).children(progress(k, run)).child(foot))
}

pub fn view(s: &App, k: &Kit) -> El {
    let t = tone(k.dark);
    let runs = &s.runs.list;
    let waits = runs.iter().filter(|run| run.state.waits_for_user()).count();
    let about = format!("{} open \u{00B7} {waits} waiting for you", s.open_runs());
    let head = row()
        .w_full()
        .h(56.0)
        .px(space::XL)
        .gap(space::LG)
        .items_center()
        .child(screen_title("Runs", t.ink).key("screen-title").role("heading"))
        .child(words(about, data_style(), t.second).key("runs-meta").truncate());
    let mut list = col()
        .key("run-list")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(space::XL)
        .py(space::XL)
        .gap(space::LG)
        .scroll(ScrollSpec { stick_bottom: false })
        .role("region")
        .label("Runs");
    if !s.runs.trouble.is_empty() {
        let line = |(holder, why): &(Multiplexer, String)| format!("{} does not answer: {why}", holder.name());
        let lines: Vec<String> = s.runs.trouble.iter().map(line).collect();
        list = list.child(callout(k, Role::Red).key("runs-trouble").child(words(lines.join("\n"), body_style(), t.danger).wrap()));
    }
    if runs.is_empty() {
        list = list.child(
            note(k, "No runs. Select work items and choose Start task, or select pull requests and choose Resolve.").key("runs-empty"),
        );
    }
    for (at, run) in runs.iter().enumerate() {
        list = list.child(run_card(k, at, run));
    }
    col().key("runs").w_full().grow(1.0).min_h(0.0).child(head).child(rule(k)).child(list)
}
