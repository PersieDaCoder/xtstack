//! The dialog that starts a task on work items or on pull requests.

use rune::{El, Tx, col, row};
use rune_kit::{Dialog, Kit};
use xtstack_core::runs::run_model::{MAX_OPEN, RunAgent};
use xtstack_core::tasks::task_prompts::{Subject, TaskKind};

use crate::app::App;
use crate::pull_requests::pr_dialogs_view::area;
use crate::tasks::start_task_state::TaskForm;
use crate::widgets::controls::{Look, callout, card, kind_chip, label, note, pill, segmented, send_key, words};
use crate::widgets::theme::{Role, space, tone};
use crate::widgets::type_styles::{body_style, code_style, data_style};

const KINDS: [(&str, &str); 3] = [("Build feature", "task-build-feature"), ("Fix bug", "task-fix-bug"), ("Refactor", "task-refactor")];
const SESSIONS: [(&str, &str); 2] = [("One for all", "task-one"), ("One for each", "task-each")];
/// An agent works in one folder, so each project has its own session.
const PROJECT_SESSIONS: [(&str, &str); 2] = [("One for each project", "task-one"), ("One for each", "task-each")];
const AGENTS: [(&str, &str); 4] =
    [("Claude Code", "task-agent-claude"), ("Codex", "task-agent-codex"), ("agy", "task-agent-agy"), ("dsh", "task-agent-dsh")];
const TERMINAL_NOTE: &str = " XTStack shows when it is open and how it ends.";
/// Subjects that the dialog lists by name.
const LISTED: usize = 6;

fn part(k: &Kit, name: &'static str, body: El) -> El {
    col().w_full().gap(space::SM).child(label(name, tone(k.dark).second)).child(body)
}

fn subject_line(k: &Kit, subject: &Subject) -> El {
    let t = tone(k.dark);
    let about = match &subject.repo {
        Some(repo) => words(repo.clone(), body_style(), t.second).truncate().max_w(180.0),
        None => kind_chip(k, subject.kind.clone()),
    };
    row()
        .w_full()
        .h(32.0)
        .px(space::LG)
        .gap(space::MD)
        .items_center()
        .child(words(subject.name(), data_style(), t.second).shrink_by(0.0))
        .child(words(subject.title.clone(), body_style(), t.ink).w(0.0).grow(1.0).min_w(0.0).truncate())
        .child(about)
}

fn subjects(k: &Kit, form: &TaskForm) -> El {
    let mut list = col().key("task-subjects").w_full().py(space::XS);
    for subject in form.subjects.iter().take(LISTED) {
        list = list.child(subject_line(k, subject));
    }
    if form.subjects.len() > LISTED {
        list = list.child(row().px(space::LG).pb(space::XS).child(note(k, format!("and {} more", form.subjects.len() - LISTED))));
    }
    let mut out = col().w_full().gap(space::SM).child(card(k).child(list));
    if form.in_runs > 0 {
        out = out.child(note(k, format!("{} left out, because an open run has it.", form.in_runs)));
    }
    out
}

fn confirm_name(form: &TaskForm, sessions: usize) -> String {
    match (form.busy, form.kind) {
        (true, _) => "Opening...".to_owned(),
        (_, TaskKind::Resolve) => "Resolve".to_owned(),
        _ if sessions > 1 => format!("Start {sessions} tasks"),
        _ => "Start task".to_owned(),
    }
}

pub fn dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(form) = &s.runs.start else { return };
    let t = tone(k.dark);
    let pulls = form.kind == TaskKind::Resolve;
    let room = s.run_room();
    let jobs = form.jobs(room, &s.dash.settings.runs);
    let mut body = col().key("task-body").w_full().px(space::XXL).pb(space::XXL).gap(space::XL);
    if !pulls {
        let at = TaskKind::FOR_ITEMS.iter().position(|kind| *kind == form.kind).unwrap_or(0);
        let pick = |s: &mut App, i: usize, _: &mut Tx| {
            if let Some(form) = &mut s.runs.start {
                form.kind = TaskKind::FOR_ITEMS[i];
            }
        };
        body = body.child(part(k, "Task", segmented(k, "task-kind", &KINDS, at, Some(360.0), pick)));
    }
    let name = if pulls { "Pull requests" } else { "Work items" };
    body = body.child(part(k, name, subjects(k, form)));
    if form.subjects.len() > 1 {
        let pick = |s: &mut App, i: usize, _: &mut Tx| {
            if let Some(form) = &mut s.runs.start {
                form.each = i == 1;
                s.check_runs();
            }
        };
        let left = form.subjects.len() - jobs.iter().map(|job| job.subjects.len()).sum::<usize>();
        let more = (left > 0).then(|| note(k, format!("{left} stay selected. At most {MAX_OPEN} runs are open at the same time.")));
        let switch = if form.has_many_projects() {
            segmented(k, "task-sessions", &PROJECT_SESSIONS, usize::from(form.each), Some(320.0), pick)
        } else {
            segmented(k, "task-sessions", &SESSIONS, usize::from(form.each), Some(240.0), pick)
        };
        body = body.child(part(k, "Sessions", col().w_full().gap(space::SM).child(switch).children(more)));
    }
    let pick = |s: &mut App, i: usize, _: &mut Tx| {
        if let Some(form) = &mut s.runs.start {
            form.agent = RunAgent::ALL[i];
            s.check_runs();
        }
    };
    let at = RunAgent::ALL.iter().position(|agent| *agent == form.agent).unwrap_or(0);
    let advice = form.agent.advice().map(|text| note(k, text).key("task-agent-note"));
    let switch = segmented(k, "task-agent", &AGENTS, at, Some(400.0), pick);
    body = body.child(part(k, "Agent", col().w_full().gap(space::SM).child(switch).children(advice)));
    let extra = area(
        k,
        "task-extra",
        "Extra instructions",
        "Optional. The agent gets this after the task.",
        &form.extra,
        |s| s.runs.start.as_mut().map(|form| &mut form.extra),
        (3, 8),
    );
    body = body.child(part(k, "Extra instructions", extra.on_key(App::on_confirm_key)));
    let shown = form.show_prompt;
    let toggle = pill(k, if shown { "Hide the prompt" } else { "Show the prompt" }, Look::Outline)
        .on_press(|s: &mut App| {
            if let Some(form) = &mut s.runs.start {
                form.show_prompt = !form.show_prompt;
            }
        })
        .build(k)
        .key("task-prompt-toggle");
    body = body.child(row().child(toggle));
    if let Some(job) = jobs.first().filter(|_| shown) {
        let text = words(job.prompt.clone(), code_style(), t.ink).key("task-prompt").w_full().wrap().selectable(true);
        body = body.child(card(k).child(col().w_full().px(space::LG).py(space::LG).child(text)));
    }
    body = body.child(match (s.run_holder().zip(s.run_folders()), s.run_problem()) {
        (_, Some(error)) => callout(k, Role::Red).key("task-problem").child(words(error.to_owned(), body_style(), t.danger).wrap()),
        (Some((holder, folders)), None) => {
            let mut names: Vec<&str> = folders.iter().flatten().map(String::as_str).collect();
            names.dedup();
            let mut line = format!("{} starts at once in {}. It opens in {}.", form.agent.name(), names.join(" and "), holder.name());
            if !holder.hears_agents() {
                line.push_str(TERMINAL_NOTE);
            }
            words(line, body_style(), t.second).key("task-folder").wrap()
        }
        _ => note(k, format!("Looking for {} and the folder.", form.agent.name())),
    });
    if let Some(error) = &form.error {
        body = body.child(callout(k, Role::Red).key("task-error").child(words(error.clone(), body_style(), t.danger).wrap()));
    }
    let may = s.may_start_task();
    let foot = row()
        .w_full()
        .gap(space::MD)
        .items_center()
        .child(row().grow(1.0))
        .child(pill(k, "Cancel", Look::Quiet).on_press(|s: &mut App, tx: &mut Tx| s.close_task(tx)).build(k).key("task-cancel"))
        .child(
            pill(k, &format!("{}  {}", confirm_name(form, jobs.len()), send_key()), if may { Look::Primary } else { Look::Outline })
                .disabled(!may)
                .on_press(|s: &mut App, tx: &mut Tx| s.confirm_task(tx))
                .build(k)
                .key("task-confirm"),
        );
    Dialog::new("task", if pulls { "Resolve pull requests" } else { "Start task" })
        .open(true)
        .width(640.0)
        .fit()
        .body_scrollable(true)
        .child(body)
        .footer(foot)
        .on_close_tx(|s: &mut App, tx: &mut Tx| s.close_task(tx))
        .build(k, layer);
}
