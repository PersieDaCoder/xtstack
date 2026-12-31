//! The Tasks group of the settings: the multiplexer, the agent and the folders of the runs.

use rune::{El, TextEdit, Tx, col, row};
use rune_kit::{Kit, TextInput};
use xtstack_core::connectors::provider::place_name;
use xtstack_core::runs::run_model::{Multiplexer, Ready, RunAgent};

use crate::app::App;
use crate::settings::settings_view::section;
use crate::widgets::controls::{Look, fact, field, note, pill, segmented, words};
use crate::widgets::theme::{space, tone};
use crate::widgets::type_styles::{body_small_style, body_style};

const AGENTS: [(&str, &str); 4] = [("Claude Code", "runs-claude"), ("Codex", "runs-codex"), ("agy", "runs-agy"), ("dsh", "runs-dsh")];

const MULTIPLEXERS: [&str; 3] = ["runs-terminal", "runs-rex", "runs-herdr"];

/// What the choice means, and which of the others are not installed.
fn multiplexer_note(s: &App) -> String {
    let about = match s.dash.settings.runs.multiplexer {
        Multiplexer::Terminal => "Each session gets its own terminal. XTStack shows when it is open and how it ends.",
        Multiplexer::Rex => "XTStack also shows the state that an agent reports to Rex.",
        Multiplexer::Hc => "XTStack also shows the state that an agent reports to `hc`, which Herdr and Sheprd use.",
    };
    let optional = Multiplexer::ALL.into_iter().filter(|one| *one != Multiplexer::Terminal && s.missing(*one).is_some());
    let names: Vec<&str> = optional.map(Multiplexer::name).collect();
    if names.is_empty() { about.to_owned() } else { format!("{about} Optional, and not installed here: {}.", names.join(", ")) }
}

/// One that is not installed cannot be chosen.
fn multiplexers(s: &App, k: &Kit) -> El {
    let chosen = s.dash.settings.runs.multiplexer;
    let mut choices = row().key("runs-multiplexer").gap(space::MD).items_center();
    for (one, key) in Multiplexer::ALL.into_iter().zip(MULTIPLEXERS) {
        let mut choice = pill(k, one.name(), if one == chosen { Look::Primary } else { Look::Outline })
            .disabled(one != chosen && s.missing(one).is_some())
            .on_press(move |s: &mut App| s.choose_multiplexer(one));
        if let Some(why) = s.missing(one) {
            choice = choice.help(why.to_owned());
        }
        choices = choices.child(choice.build(k).key(key).a11y_selected(one == chosen));
    }
    let about = note(k, multiplexer_note(s)).key("runs-multiplexer-note");
    col().w_full().gap(space::XS).child(choices).child(about)
}

fn agents(s: &App, k: &Kit) -> El {
    let agent = s.dash.settings.runs.agent;
    let at = RunAgent::ALL.iter().position(|one| *one == agent).unwrap_or(0);
    let pick = |s: &mut App, i: usize, _: &mut Tx| s.choose_run_agent(RunAgent::ALL[i]);
    let advice = agent.advice().map(|text| note(k, text).key("runs-agent-note"));
    col().w_full().gap(space::XS).child(segmented(k, "runs-agent", &AGENTS, at, Some(400.0), pick)).children(advice)
}

/// The folder of one project, and what is wrong with it.
fn project_folder(s: &App, k: &Kit, at: usize, id: &str, edit: &TextEdit) -> El {
    let t = tone(k.dark);
    let place = s.projects.iter().find(|project| project.id() == id);
    let name = place.map_or_else(|| id.to_owned(), |project| place_name(&project.org, &project.project));
    let found = s.run_folders().and_then(|folders| {
        let at = s.runs.places.iter().position(|p| format!("{}/{}", p.org, p.project) == id)?;
        folders.get(at)
    });
    let hint = found.and_then(|folder| folder.as_deref().ok()).filter(|_| edit.text.is_empty()).unwrap_or("No folder found");
    let key = id.to_owned();
    let input = TextInput::new(edit)
        .plain()
        .width(None)
        .label(format!("Folder of {name}"))
        .placeholder(hint)
        .on_edit_opt(move |s: &mut App| s.settings.as_mut().and_then(|form| form.project_folders.get_mut(at)).map(|(_, edit)| edit))
        .on_change(move |s: &mut App, _| s.edit_project_folder(&key))
        .build(k)
        .key(format!("runs-folder-{at}"));
    let wrong = found.and_then(|folder| folder.as_ref().err());
    // A project without code needs a folder only when a task starts, so an empty field is no error.
    let ink = if edit.text.trim().is_empty() { t.second } else { t.danger };
    let line = wrong.map(|error| words(error.clone(), body_small_style(), ink).key(format!("runs-folder-note-{at}")).wrap());
    fact(k, name, col().w_full().gap(space::XXS).child(field(k, edit.focused, input)).children(line))
}

pub(crate) fn runs_section(s: &App, k: &Kit) -> El {
    let t = tone(k.dark);
    let mut body = col().w_full().gap(space::XS).child(fact(k, "Multiplexer", multiplexers(s, k))).child(fact(k, "Agent", agents(s, k)));
    if let Some(form) = &s.settings {
        for (at, (id, edit)) in form.project_folders.iter().enumerate() {
            body = body.child(project_folder(s, k, at, id, edit));
        }
        let input = TextInput::new(&form.run_folder)
            .plain()
            .width(None)
            .label("Folder of other projects")
            .placeholder("For a project without a folder and without a clone")
            .on_edit_opt(|s: &mut App| s.settings.as_mut().map(|form| &mut form.run_folder))
            .on_change(|s: &mut App, _| s.edit_run_folder())
            .build(k)
            .key("runs-folder");
        body = body.child(fact(k, "Other projects", field(k, form.run_folder.focused, input)));
    }
    let name = s.dash.settings.runs.agent.name();
    let (line, ink) = match &s.runs.ready {
        None => (format!("Looking for {name} and the folders."), t.second),
        Some(Ready { holder: Err(error), .. } | Ready { folders: Err(error), .. }) => (error.clone(), t.danger),
        Some(Ready { holder: Ok(holder), .. }) if holder.hears_agents() => {
            (format!("{} and {name} are installed.", holder.name()), t.second)
        }
        Some(_) => (format!("{name} is installed."), t.second),
    };
    section(
        k,
        "settings-runs",
        "Tasks",
        "XTStack opens the agent in its own session, in the folder of the project, and sends the task.",
        body.child(words(line, body_style(), ink).key("runs-ready").wrap()),
    )
}
