use rune::{El, Tx, col, row};
use rune_kit::{Dialog, Kit};

use crate::app::{App, InstallState, SCALES, UpdateState};
use crate::parts::{Look, pill, rule, section_title, words};
use crate::theme::{BODY, DATA, tone};

const SWITCHES: [&str; 5] = ["New comments on my pull requests", "Failed checks and conflicts", "Merged pull requests", "Reviews that need me", "The author answered my comments"];

/// A flat square checkbox: a hairline square at rest, a marker square and tick when on.
pub fn check_line(k: &Kit, key: String, name: &str, on: bool, act: impl Fn(&mut App, &mut Tx) + 'static) -> El {
    let t = tone(k.dark);
    row()
        .key(key)
        .min_h(28.0)
        .gap(8.0)
        .items_center()
        .hover_fill(t.ink.alpha(0.04))
        .role("checkbox")
        .label(name.to_owned())
        .checked(on)
        .focusable(true)
        .on_press(act)
        .child(
            row()
                .size(16.0, 16.0)
                .items_center()
                .justify_center()
                .radius(2.0)
                .border(1.0, if on { t.marker } else { t.hairline })
                .children(on.then(|| words("\u{2713}", BODY, t.marker))),
        )
        .child(words(name.to_owned(), BODY, t.ink))
}

fn update_block(s: &App, k: &Kit) -> El {
    let t = tone(k.dark);
    let (message, ink) = match &s.update {
        UpdateState::Idle => ("Not checked yet.".to_owned(), t.second),
        UpdateState::Checking => ("Checking for updates...".to_owned(), t.second),
        UpdateState::Latest { version, .. } => (format!("You have the latest version, {version}."), t.second),
        UpdateState::Newer { version, .. } => (format!("Version {version} is available. You have {}.", crate::VERSION), t.ink),
        UpdateState::Failed(error) => (format!("Update check failed: {error}."), t.danger),
    };
    let check = if s.update.checking() { "Checking..." } else { "Check for updates" };
    let head = row()
        .w_full()
        .gap(12.0)
        .items_center()
        .child(words(format!("XTStack {}", crate::VERSION), DATA, t.ink).key("current-version"))
        .child(row().grow(1.0))
        .child(pill(k, check, Look::Quiet).disabled(s.update.checking()).on_press(|s: &mut App, _: &mut Tx| s.check_update()).build(k).key("update-check"));
    let mut status = row().w_full().gap(12.0).items_center().child(words(message, BODY, ink).key("update-status").wrap());
    if s.update.url().is_some() {
        status = status.child(row().grow(1.0)).child(
            pill(k, "Open release", Look::Quiet).help("Open the release page in the browser").on_press(|s: &mut App, tx: &mut Tx| s.open_update(tx)).build(k).key("update-open"),
        );
    }
    let mut block = col().key("settings-updates").w_full().gap(6.0).child(section_title("Updates", t.ink)).child(head).child(status);
    let newer = s.update.available_version();
    match &s.install {
        InstallState::Idle => {
            if let Some(version) = newer {
                block = block.child(
                    row()
                        .w_full()
                        .gap(12.0)
                        .items_center()
                        .child(row().grow(1.0))
                        .child(pill(k, &format!("Update to {version}"), Look::Primary).help("Download and install this version").on_press(|s: &mut App, _: &mut Tx| s.install_update()).build(k).key("update-install")),
                );
            }
        }
        InstallState::Downloading { version } => {
            block = block.child(words(format!("Downloading XTStack {version}..."), BODY, t.second).key("update-install-status").wrap());
        }
        InstallState::Ready { version, .. } => {
            block = block
                .child(words(format!("XTStack {version} is ready. Restart and update."), BODY, t.ink).key("update-install-status").wrap())
                .child(
                    row()
                        .w_full()
                        .gap(12.0)
                        .items_center()
                        .child(row().grow(1.0))
                        .child(pill(k, "Restart and update", Look::Primary).on_press(|s: &mut App, tx: &mut Tx| s.restart_update(tx)).build(k).key("update-restart")),
                );
            if let Some(error) = &s.update_restart_error {
                block = block.child(words(error.clone(), BODY, t.danger).key("update-restart-error").wrap());
            }
        }
        InstallState::Installing { version } => {
            block = block.child(words(format!("Installing XTStack {version}. The app will restart."), BODY, t.second).key("update-install-status").wrap());
        }
        InstallState::Failed { version, error } => {
            block = block.child(words(format!("The update to {version} did not finish: {error}"), BODY, t.danger).key("update-install-error").wrap());
            if let Some(version) = newer {
                block = block.child(
                    row()
                        .w_full()
                        .gap(12.0)
                        .items_center()
                        .child(row().grow(1.0))
                        .child(pill(k, &format!("Try update to {version} again"), Look::Outline).on_press(|s: &mut App, _: &mut Tx| s.install_update()).build(k).key("update-install")),
                );
            }
        }
    }
    match &s.update_open_error {
        Some(error) => block.child(words(error.clone(), BODY, t.danger).key("update-open-error").wrap()),
        None => block,
    }
}

pub fn dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    if s.settings.is_none() {
        return;
    }
    let t = tone(k.dark);
    let mut sizes = row().w_full().gap(8.0);
    for percent in SCALES {
        let on = s.scale() == percent;
        let look = if on { Look::Primary } else { Look::Outline };
        sizes = sizes.child(pill(k, &format!("{percent}%"), look).on_press(move |s: &mut App, _: &mut Tx| s.set_scale(percent)).build(k).key(format!("scale-{percent}")).a11y_selected(on));
    }
    let size = col().w_full().gap(8.0).child(section_title("Text size", t.ink)).child(sizes);
    let mut themes = row().w_full().gap(8.0);
    for (dark, name, key) in [(true, "Dark", "theme-dark"), (false, "Light", "theme-light")] {
        let on = k.dark == dark;
        let look = if on { Look::Primary } else { Look::Outline };
        let mode = if dark { "Dark mode" } else { "Light mode" };
        themes = themes.child(
            pill(k, name, look)
                .help(mode)
                .on_press(move |s: &mut App, tx: &mut Tx| s.set_theme(dark, tx))
                .build(k)
                .key(key)
                .a11y_selected(on),
        );
    }
    let theme = col().w_full().gap(8.0).child(section_title("Theme", t.ink)).child(themes);
    let on = s.dash.settings.switches;
    let states = [on.comments, on.checks, on.merged, on.review, on.answered];
    let mut tell = col().w_full().gap(2.0).child(section_title("Notifications", t.ink));
    for (i, (name, on)) in SWITCHES.iter().zip(states).enumerate() {
        tell = tell.child(check_line(k, format!("switch-{i}"), name, on, move |s: &mut App, _: &mut Tx| s.flip_switch(i)));
    }
    let body = col().key("settings-body").w_full().px(20.0).pb(16.0).gap(10.0).child(theme).child(size).child(tell).child(rule(k)).child(update_block(s, k));
    Dialog::new("settings", "SETTINGS").open(true).width(480.0).fit().body_scrollable(true).child(body).on_close_tx(|s: &mut App, tx: &mut Tx| s.close_settings(tx)).build(k, layer);
}
