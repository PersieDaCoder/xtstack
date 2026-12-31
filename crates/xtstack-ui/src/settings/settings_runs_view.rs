//! The Tasks group of the settings: the multiplexer, the agent and the folder of the runs.

use rune::{El, col, row};
use rune_kit::{Kit, TextInput};

use crate::app::App;
use crate::settings::settings_view::section;
use crate::widgets::controls::{Look, fact, field, pill, words};
use crate::widgets::theme::{space, tone};
use crate::widgets::type_styles::{body_small_style, body_style};

/// The one that works is chosen. The other one says why it cannot be chosen.
fn choices(k: &Kit, on: (&'static str, &'static str), off: (&'static str, &'static str), why: &'static str) -> El {
    let t = tone(k.dark);
    row()
        .w_full()
        .gap(space::MD)
        .items_center()
        .child(pill(k, on.0, Look::Primary).on_press(|_: &mut App| {}).build(k).key(on.1).a11y_selected(true))
        .child(pill(k, off.0, Look::Outline).disabled(true).build(k).key(off.1))
        .child(words(why, body_small_style(), t.second).w(0.0).grow(1.0).min_w(0.0).wrap())
}

pub(crate) fn runs_section(s: &App, k: &Kit) -> El {
    let t = tone(k.dark);
    let mut body = col()
        .w_full()
        .gap(space::XS)
        .child(fact(k, "Multiplexer", choices(k, ("Rex", "runs-rex"), ("Herdr", "runs-herdr"), "Herdr and Sheprd are not supported yet.")))
        .child(fact(k, "Agent", choices(k, ("Claude Code", "runs-claude"), ("Codex", "runs-codex"), "Codex is not supported yet.")));
    if let Some(form) = &s.settings {
        let input = TextInput::new(&form.run_folder)
            .plain()
            .width(None)
            .label("Folder")
            .placeholder("Empty: the SXP folder")
            .on_edit_opt(|s: &mut App| s.settings.as_mut().map(|form| &mut form.run_folder))
            .on_change(|s: &mut App, _| s.edit_run_folder())
            .build(k)
            .key("runs-folder");
        body = body.child(fact(k, "Folder", field(k, form.run_folder.focused, input)));
    }
    let (line, ink) = match &s.runs.ready {
        None => ("Looking for Rex and the folder.".to_owned(), t.second),
        Some(Ok(folder)) => (format!("Ready. Agents start in {folder}."), t.second),
        Some(Err(error)) => (error.clone(), t.danger),
    };
    section(
        k,
        "settings-runs",
        "Tasks",
        "XTStack opens the agent in its own session and sends the task.",
        body.child(words(line, body_style(), ink).key("runs-ready").wrap()),
    )
}
