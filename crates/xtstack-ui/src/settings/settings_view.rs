use rune::{El, Tx, col, row};
use xtstack_kit::base::Kit;
use xtstack_kit::surfaces;
use xtstack_kit::surfaces::dialog_body;
use xtstack_kit::surfaces::dialog_foot;

use crate::app::App;
use crate::settings::app_update_state::{InstallState, UpdateState};
use crate::settings::settings_appearance_view::{font_section, mode_section, size_section, theme_section};
use crate::settings::settings_runs_view::runs_section;
use crate::settings::settings_tables_view::table_section;
use xtstack_kit::controls::{Look, never_enter, pill, rule, words};
use xtstack_kit::form_controls::check_line;
use xtstack_kit::surfaces::settings_section;
use xtstack_kit::theme::{space, tone};
use xtstack_kit::type_styles::{body_small_style, body_style, data_style};

const WIDTH: f32 = 1120.0;

/// Clear space between the dialog and the window edges.
const MARGIN: f32 = 24.0;

const NAME_W: f32 = 200.0;

const SWITCHES: [&str; 9] = [
    "New comments on my pull requests",
    "Failed checks and conflicts",
    "Merged pull requests",
    "Reviews that need me",
    "The author answered my comments",
    "Votes on my pull requests",
    "Somebody mentions me",
    "Work items assigned to me",
    "Comments and new states on my work items",
];

fn update_block(s: &App, k: &Kit) -> El {
    let t = tone(k.dark);
    let (message, ink) = match &s.update {
        UpdateState::Idle => ("Not checked yet.".to_owned(), t.second),
        UpdateState::Checking => ("Checking for updates...".to_owned(), t.second),
        UpdateState::Latest { version, .. } => (format!("You have the latest version, {version}."), t.second),
        UpdateState::Newer { version, .. } => {
            (format!("Version {version} is available. You have {}.", crate::shell::window_view::VERSION), t.ink)
        }
        UpdateState::Failed(error) => (format!("Update check failed: {error}."), t.danger),
    };
    let check = if s.update.checking() { "Checking..." } else { "Check for updates" };
    let head = row()
        .w_full()
        .gap(space::LG)
        .items_center()
        .child(words(format!("XTStack {}", crate::shell::window_view::VERSION), data_style(), t.ink).key("current-version"))
        .child(row().grow(1.0))
        .child(
            pill(k, check, Look::Quiet)
                .disabled(s.update.checking())
                .on_press(|s: &mut App, _: &mut Tx| s.check_update())
                .build(k)
                .key("update-check"),
        );
    let mut status = row().w_full().gap(space::LG).items_center().child(words(message, body_style(), ink).key("update-status").wrap());
    if s.update.url().is_some() {
        status = status.child(row().grow(1.0)).child(
            pill(k, "Open release", Look::Quiet)
                .help("Open the release page in the browser")
                .on_press(|s: &mut App, tx: &mut Tx| s.open_update(tx))
                .build(k)
                .key("update-open"),
        );
    }
    let mut block = col().w_full().gap(space::MD).child(head).child(status);
    let newer = s.update.available_version();
    match &s.install {
        InstallState::Idle => {
            if let Some(version) = newer {
                block = block.child(
                    row().w_full().gap(space::LG).items_center().child(row().grow(1.0)).child(
                        pill(k, &format!("Update to {version}"), Look::Primary)
                            .help("Download and install this version")
                            .on_press(|s: &mut App, _: &mut Tx| s.install_update())
                            .build(k)
                            .key("update-install"),
                    ),
                );
            }
        }
        InstallState::Downloading { version } => {
            block =
                block.child(words(format!("Downloading XTStack {version}..."), body_style(), t.second).key("update-install-status").wrap());
        }
        InstallState::Ready { version, .. } => {
            block = block
                .child(
                    words(format!("XTStack {version} is ready. Restart and update."), body_style(), t.ink)
                        .key("update-install-status")
                        .wrap(),
                )
                .child(
                    row().w_full().gap(space::LG).items_center().child(row().grow(1.0)).child(
                        pill(k, "Restart and update", Look::Primary)
                            .on_press(|s: &mut App, tx: &mut Tx| s.restart_update(tx))
                            .build(k)
                            .key("update-restart"),
                    ),
                );
            if let Some(error) = &s.update_restart_error {
                block = block.child(words(error.clone(), body_style(), t.danger).key("update-restart-error").wrap());
            }
        }
        InstallState::Installing { version } => {
            block = block.child(
                words(format!("Installing XTStack {version}. The app will restart."), body_style(), t.second)
                    .key("update-install-status")
                    .wrap(),
            );
        }
        InstallState::Failed { version, error } => {
            block = block.child(
                words(format!("The update to {version} did not finish: {error}"), body_style(), t.danger)
                    .key("update-install-error")
                    .wrap(),
            );
            if let Some(version) = newer {
                block = block.child(
                    row().w_full().gap(space::LG).items_center().child(row().grow(1.0)).child(
                        pill(k, &format!("Try update to {version} again"), Look::Outline)
                            .on_press(|s: &mut App, _: &mut Tx| s.install_update())
                            .build(k)
                            .key("update-install"),
                    ),
                );
            }
        }
    }
    match &s.update_open_error {
        Some(error) => block.child(words(error.clone(), body_style(), t.danger).key("update-open-error").wrap()),
        None => block,
    }
}

fn notification_section(s: &App, k: &Kit) -> El {
    let on = s.dash.settings.switches;
    let states = [on.comments, on.checks, on.merged, on.review, on.answered, on.votes, on.mentions, on.assigned, on.items];
    let mut lines = col().w_full().gap(space::XS);
    let all: Vec<(usize, &str, bool)> = SWITCHES.iter().zip(states).enumerate().map(|(i, (name, on))| (i, *name, on)).collect();
    for pair in all.chunks(2) {
        let mut line = row().w_full().gap(space::HUGE).items_center();
        for &(i, name, on) in pair {
            line = line
                .child(check_line(k, format!("switch-{i}"), name, on, move |s: &mut App, _| s.flip_switch(i)).w(0.0).grow(1.0).min_w(0.0));
        }
        if pair.len() == 1 {
            line = line.child(row().w(0.0).grow(1.0));
        }
        lines = lines.child(line);
    }
    let t = tone(k.dark);
    let live = s.dash.notifier.is_some();
    lines = lines.child(
        row()
            .w_full()
            .gap(space::MD)
            .items_center()
            .child(
                pill(k, "Send a test banner", Look::Outline)
                    .disabled(!live)
                    .on_press(|s: &mut App, _: &mut Tx| s.test_banner())
                    .build(k)
                    .key("banner-test"),
            )
            .child(
                pill(k, "System settings", Look::Quiet)
                    .help("Open the notification settings of the system")
                    .disabled(!live)
                    .on_press(|s: &mut App, _: &mut Tx| {
                        if let Some(notifier) = &s.dash.notifier {
                            notifier.settings();
                        }
                    })
                    .build(k)
                    .key("banner-settings"),
            ),
    );
    let answer = match s.dash.banners {
        Some(false) => Some("Your system blocks the banners of XTStack."),
        _ if s.dash.tested => Some("Sent. No banner? Look at the system settings, and turn off Focus or Do Not Disturb."),
        _ => None,
    };
    lines = lines.children(answer.map(|text| words(text.to_owned(), body_small_style(), t.second).key("banner-answer").wrap()));
    settings_section(k, "settings-notifications", "Notifications", "", lines)
}

fn agent_section(s: &App, k: &Kit) -> El {
    let t = tone(k.dark);
    let on = s.dash.settings.agents;
    let hint = if on {
        "On. Agents use the xtstack gui commands. Click to turn it off at once."
    } else {
        "Off. The xtstack gui commands do nothing in this window."
    };
    settings_section(
        k,
        "settings-agents",
        "Agents",
        "Claude Code, Codex and other command line agents.",
        col()
            .w_full()
            .gap(space::XS)
            .child(check_line(k, "agents-switch", "Let agents move this window", on, |s: &mut App, _| s.flip_agents()))
            .child(words(hint, body_small_style(), t.second).key("agents-hint").wrap()),
    )
}

/// The warning before agents may move the window.
fn agents_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    if !s.settings.as_ref().is_some_and(|form| form.ask_agents) {
        return;
    }
    let t = tone(k.dark);
    let mut body = dialog_body("agents-body");
    for line in [
        "Every program that runs as you on this computer can then move this window and read the IDs, titles and states that it shows.",
        "A move looks the same as your own click. There is no notice, it can occur while you type, and an item or pull request that an agent opens counts as seen.",
        "Agents cannot send changes from this window. Your unsent text is kept.",
    ] {
        body = body.child(words(line, body_style(), t.ink).wrap());
    }
    let foot = dialog_foot()
        .child(
            pill(k, "Keep it off", Look::Quiet)
                .on_press(|s: &mut App, tx: &mut Tx| s.answer_agents(false, tx))
                .build(k)
                .key("agents-cancel")
                .autofocus(),
        )
        .child(never_enter::<App>(
            pill(k, "Let agents move it", Look::Danger)
                .on_press(|s: &mut App, tx: &mut Tx| s.answer_agents(true, tx))
                .build(k)
                .key("agents-confirm"),
        ));
    surfaces::dialog("agents", "Let agents move this window", 560.0)
        .child(body)
        .footer(foot)
        .on_close_tx(|s: &mut App, tx: &mut Tx| s.answer_agents(false, tx))
        .build(k, layer);
}

pub fn dialog(s: &App, k: &Kit, window: f32, layer: &mut Vec<El>) {
    if s.settings.is_none() {
        return;
    }
    let width = (window - 2.0 * MARGIN).min(WIDTH);
    let room = width - 2.0 * space::XXL - NAME_W - space::XXXL;
    let mut lists = Vec::new();
    let groups = [
        mode_section(k),
        theme_section(s, k, room),
        font_section(s, k, &mut lists),
        size_section(s, k),
        settings_section(k, "settings-tables", "Tables", "Row height and columns.", table_section(s, k)),
        notification_section(s, k),
        runs_section(s, k),
        agent_section(s, k),
        settings_section(k, "settings-updates", "Updates", "", update_block(s, k)),
    ];
    let mut body = col()
        .key("settings-body")
        .w_full()
        .px(space::XXL)
        // The scroll area cuts at its edge; the focus ring reaches 5px above the first row.
        .pt(space::MD)
        .pb(space::XXL)
        .gap(space::XXL);
    for (i, group) in groups.into_iter().enumerate() {
        if i > 0 {
            body = body.child(rule(k));
        }
        body = body.child(group);
    }
    surfaces::dialog("settings", "Settings", width)
        .child(body)
        .on_close_tx(|s: &mut App, tx: &mut Tx| s.close_settings(tx))
        .build(k, layer);
    layer.append(&mut lists);
    agents_dialog(s, k, layer);
}
