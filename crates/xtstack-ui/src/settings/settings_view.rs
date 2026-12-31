use rune::{El, Tx, col, row};
use rune_kit::{Dialog, Kit};

use crate::app::App;
use crate::settings::app_update_state::{InstallState, UpdateState};
use crate::settings::settings_appearance_view::{font_section, mode_section, size_section, theme_section};
use crate::settings::settings_tables_view::table_section;
use crate::widgets::controls::{Look, never_enter, pill, rule, section_title, words};
use crate::widgets::theme::{space, tone};
use crate::widgets::type_styles::{body_small_style, body_style, data_style};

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

/// A flat square checkbox: a hairline square at rest, a marker square and tick when on.
pub fn check_line(k: &Kit, key: String, name: &str, on: bool, act: impl Fn(&mut App, &mut Tx) + 'static) -> El {
    check_control(k, key, name, on, "", true, act)
}

pub(crate) fn check_control(
    k: &Kit,
    key: String,
    name: &str,
    on: bool,
    help: &str,
    enabled: bool,
    act: impl Fn(&mut App, &mut Tx) + 'static,
) -> El {
    let t = tone(k.dark);
    let ink = if enabled { t.ink } else { t.second };
    let mark = if enabled { t.marker } else { t.second };
    let mut line = row()
        .key(key)
        .min_h(28.0)
        .gap(space::MD)
        .items_center()
        .hover_fill(t.ink.alpha(0.04))
        .role("checkbox")
        .label(name.to_owned())
        .checked(on)
        .focusable(enabled)
        .aria_disabled(!enabled)
        .disabled(!enabled)
        .on_press(move |s: &mut App, tx: &mut Tx| {
            if enabled {
                act(s, tx);
            }
        })
        .child(
            row()
                .size(16.0, 16.0)
                .items_center()
                .justify_center()
                .radius(2.0)
                .border(1.0, if on { mark } else { t.hairline })
                .children(on.then(|| words("\u{2713}", body_style(), mark))),
        )
        .child(words(name.to_owned(), body_style(), ink));
    if !help.is_empty() {
        line = line.help(help.to_owned());
    }
    line
}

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

/// One settings group: its name and a short note on the left, its controls on the right.
pub(crate) fn section(k: &Kit, key: &'static str, name: &str, note: &str, controls: El) -> El {
    let t = tone(k.dark);
    let mut head = col().w(NAME_W).gap(space::XS).child(section_title(name.to_owned(), t.ink));
    if !note.is_empty() {
        head = head.child(words(note.to_owned(), body_small_style(), t.second).wrap());
    }
    row().key(key).w_full().gap(space::XXXL).items_start().child(head).child(col().w(0.0).grow(1.0).min_w(0.0).child(controls))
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
    section(k, "settings-notifications", "Notifications", "", lines)
}

fn agent_section(s: &App, k: &Kit) -> El {
    let t = tone(k.dark);
    let on = s.dash.settings.agents;
    let hint = if on {
        "On. Agents use the xtstack gui commands. Click to turn it off at once."
    } else {
        "Off. The xtstack gui commands do nothing in this window."
    };
    section(
        k,
        "settings-agents",
        "Agents",
        "Claude Code, Codex and other command line agents.",
        col()
            .w_full()
            .gap(space::XS)
            .child(check_line(k, "agents-switch".into(), "Let agents move this window", on, |s: &mut App, _| s.flip_agents()))
            .child(words(hint, body_small_style(), t.second).key("agents-hint").wrap()),
    )
}

/// The warning before agents may move the window.
fn agents_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    if !s.settings.as_ref().is_some_and(|form| form.ask_agents) {
        return;
    }
    let t = tone(k.dark);
    let mut body = col().key("agents-body").w_full().px(space::XXL).pb(space::XXL).gap(space::LG);
    for line in [
        "Every program that runs as you on this computer can then move this window and read the IDs, titles and states that it shows.",
        "A move looks the same as your own click. There is no notice, it can occur while you type, and an item or pull request that an agent opens counts as seen.",
        "Agents cannot send changes to Azure DevOps from this window. Your unsent text is kept.",
    ] {
        body = body.child(words(line, body_style(), t.ink).wrap());
    }
    let foot = row()
        .w_full()
        .gap(space::MD)
        .child(row().grow(1.0))
        .child(
            pill(k, "Keep it off", Look::Quiet)
                .on_press(|s: &mut App, tx: &mut Tx| s.answer_agents(false, tx))
                .build(k)
                .key("agents-cancel")
                .autofocus(),
        )
        .child(never_enter(
            pill(k, "Let agents move it", Look::Danger)
                .on_press(|s: &mut App, tx: &mut Tx| s.answer_agents(true, tx))
                .build(k)
                .key("agents-confirm"),
        ));
    Dialog::new("agents", "LET AGENTS MOVE THIS WINDOW")
        .open(true)
        .width(560.0)
        .fit()
        .body_scrollable(true)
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
        section(k, "settings-tables", "Tables", "Row height and columns.", table_section(s, k)),
        notification_section(s, k),
        agent_section(s, k),
        section(k, "settings-updates", "Updates", "", update_block(s, k)),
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
    Dialog::new("settings", "SETTINGS")
        .open(true)
        .width(width)
        .fit()
        .body_scrollable(true)
        .child(body)
        .on_close_tx(|s: &mut App, tx: &mut Tx| s.close_settings(tx))
        .build(k, layer);
    layer.append(&mut lists);
    agents_dialog(s, k, layer);
}
