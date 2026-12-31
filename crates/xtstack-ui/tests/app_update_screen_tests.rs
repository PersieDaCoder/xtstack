mod support;

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use support::Page;
use xtstack_core::settings::release_check::{Asset, CURRENT_VERSION, Latest, Report};
use xtstack_ui::app::{App, InstallState, Mode, UpdateState};

fn report_with_assets(version: &str, newer: bool, assets: Vec<Asset>) -> Report {
    let tag = format!("v{version}");
    Report {
        current: CURRENT_VERSION.to_owned(),
        latest: Latest {
            tag: tag.clone(),
            version: version.to_owned(),
            name: format!("XTStack {version}"),
            url: format!("https://github.com/PersieDaCoder/xtstack/releases/tag/{tag}"),
            assets,
        },
        newer,
    }
}

fn report(version: &str, newer: bool) -> Report {
    report_with_assets(version, newer, Vec::new())
}

fn package(version: &str) -> Asset {
    Asset {
        name: format!("xtstack-{version}-macos-universal.zip"),
        url: format!("https://github.com/PersieDaCoder/xtstack/releases/download/v{version}/xtstack-{version}-macos-universal.zip"),
        size: 55_000_000,
    }
}

#[test]
fn settings_shows_the_version_and_checks_for_updates() {
    let mut page = Page::new(|| App::empty(Mode::Live), true);
    let calls = Arc::new(AtomicUsize::new(0));
    let log = calls.clone();
    page.rt.update(move |s, _| {
        s.update_loader = Some(Arc::new(move || {
            log.fetch_add(1, Ordering::SeqCst);
        }));
    });
    page.rt.update(|s, tx| s.open_settings(tx));
    page.settle();
    assert!(page.under("settings-updates").contains(CURRENT_VERSION));
    assert!(page.under("update-status").contains("Not checked yet"));
    page.click_scrolled("update-check");
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(page.rt.state.update, UpdateState::Checking);
    assert!(page.disabled("update-check"));
    assert!(page.under("update-status").contains("Checking"));
    page.rt.update(|s, _| s.receive_update(Ok(report("0.2.0", true))));
    page.settle();
    let status = page.under("update-status");
    assert!(status.contains("Version 0.2.0 is available") && status.contains(CURRENT_VERSION), "{status}");
    assert!(page.under("update-available").contains("0.2.0"));
    assert!(page.has("update-open"));
    assert!(page.has("update-install"));
    assert!(!page.disabled("update-check"));
}

#[test]
fn the_latest_version_and_errors_are_shown_in_settings() {
    let mut page = Page::new(|| App::empty(Mode::Live), true);
    page.rt.update(|s, tx| s.open_settings(tx));
    page.rt.update(|s, _| s.receive_update(Ok(report("0.1.0", false))));
    page.settle();
    assert!(page.under("update-status").contains("latest version, 0.1.0"));
    assert!(!page.has("update-available"));
    assert!(!page.has("update-install"));
    page.rt.update(|s, _| s.receive_update(Err("could not reach GitHub (offline)".into())));
    page.settle();
    let status = page.under("update-status");
    assert!(status.contains("Update check failed") && status.contains("offline"), "{status}");
    assert!(!page.has("update-open"));
    assert!(!page.has("update-available"));
}

#[test]
fn a_new_release_does_not_replace_another_notice() {
    let mut page = Page::new(|| App::empty(Mode::Live), true);
    page.rt.update(|s, _| {
        s.notice = Some("The saved queries were not read.".into());
        s.receive_update(Ok(report("0.2.0", true)));
    });
    page.settle();
    assert_eq!(page.rt.state.notice.as_deref(), Some("The saved queries were not read."));
    assert!(page.has("update-available"));
}

#[test]
fn the_update_button_starts_an_in_app_update() {
    let mut page = Page::new(|| App::empty(Mode::Live), true);
    let calls: Arc<Mutex<Vec<(String, Vec<Asset>)>>> = Arc::new(Mutex::new(Vec::new()));
    let log = calls.clone();
    page.rt.update(move |s, _| {
        s.update_downloader = Some(Arc::new(move |version, assets| {
            log.lock().unwrap().push((version, assets));
        }));
    });
    page.rt.update(|s, _| s.receive_update(Ok(report_with_assets("0.2.0", true, vec![package("0.2.0")]))));
    page.settle();
    let button = page.under("update-available");
    assert!(button.contains("Update to 0.2.0"), "update button says {button:?}");
    page.click("update-available");
    assert_eq!(page.rt.state.install, InstallState::Downloading { version: "0.2.0".into() });
    let calls = calls.lock().unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, "0.2.0");
    assert_eq!(calls[0].1, vec![package("0.2.0")]);
    page.rt.update(|s, tx| s.open_settings(tx));
    page.settle();
    assert!(page.under("update-install-status").contains("Downloading XTStack 0.2.0"));
    assert!(!page.has("update-install"));
}

#[test]
fn a_staged_update_restarts_and_quits() {
    let mut page = Page::new(|| App::empty(Mode::Live), true);
    let restarts: Arc<Mutex<Vec<(PathBuf, String)>>> = Arc::new(Mutex::new(Vec::new()));
    let log = restarts.clone();
    page.rt.update(move |s, _| {
        s.update_downloader = Some(Arc::new(|_, _| {}));
        s.update_restarter = Some(Arc::new(move |staged, version| {
            log.lock().unwrap().push((staged.to_path_buf(), version.to_owned()));
            Ok(())
        }));
    });
    page.rt.update(|s, _| s.receive_update(Ok(report_with_assets("0.2.0", true, vec![package("0.2.0")]))));
    page.rt.update(|s, tx| s.open_settings(tx));
    page.settle();
    page.click_scrolled("update-install");
    let staged = PathBuf::from("/tmp/xtstack-0.2.0-macos-universal.zip");
    page.rt.update(|s, _| s.receive_update_staged("0.2.0", Ok(staged.clone())));
    page.settle();
    assert_eq!(page.rt.state.install, InstallState::Ready { version: "0.2.0".into(), staged: staged.clone() });
    assert!(page.under("update-install-status").contains("ready"));
    assert!(page.has("update-restart"));
    page.click_scrolled("update-restart");
    assert_eq!(page.rt.state.install, InstallState::Installing { version: "0.2.0".into() });
    assert_eq!(*restarts.lock().unwrap(), vec![(staged, "0.2.0".to_owned())]);
}

#[test]
fn a_failed_download_is_shown_and_can_be_retried() {
    let mut page = Page::new(|| App::empty(Mode::Live), true);
    page.rt.update(|s, tx| {
        s.update_downloader = Some(Arc::new(|_, _| {}));
        s.receive_update(Ok(report_with_assets("0.2.0", true, vec![package("0.2.0")])));
        s.open_settings(tx);
    });
    page.settle();
    page.click_scrolled("update-install");
    page.rt.update(|s, _| s.receive_update_staged("0.2.0", Err("the downloaded update did not match its checksum".into())));
    page.settle();
    let error = page.under("update-install-error");
    assert!(error.contains("did not finish") && error.contains("did not match its checksum"), "{error}");
    assert!(page.has("update-install"));
}

#[test]
fn unsent_changes_block_restarting_until_they_are_finished() {
    let mut page = Page::new(|| App::empty(Mode::Live), true);
    let restarts = Arc::new(AtomicUsize::new(0));
    let log = restarts.clone();
    page.rt.update(move |s, tx| {
        s.update_downloader = Some(Arc::new(|_, _| {}));
        s.update_restarter = Some(Arc::new(move |_, _| {
            log.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }));
        s.receive_update(Ok(report_with_assets("0.2.0", true, vec![package("0.2.0")])));
        s.open_settings(tx);
    });
    page.settle();
    let staged = PathBuf::from("/tmp/xtstack-0.2.0-macos-universal.zip");
    page.rt.update(|s, _| {
        s.install = InstallState::Ready { version: "0.2.0".into(), staged };
        let mut talk = xtstack_ui::app::Talk::new();
        talk.text = rune::TextEdit::new("unsent comment");
        s.comments.insert("item/1".into(), talk);
    });
    page.settle();
    page.click_scrolled("update-restart");
    assert_eq!(restarts.load(Ordering::SeqCst), 0);
    assert_eq!(
        page.rt.state.install,
        InstallState::Ready { version: "0.2.0".into(), staged: PathBuf::from("/tmp/xtstack-0.2.0-macos-universal.zip") }
    );
    let error = page.under("update-restart-error");
    assert!(error.contains("unsent changes"), "{error}");
    assert!(page.has("update-restart"));
}

#[test]
fn a_helper_that_cannot_start_keeps_the_staged_update_for_a_retry() {
    let mut page = Page::new(|| App::empty(Mode::Live), true);
    page.rt.update(|s, tx| {
        s.update_downloader = Some(Arc::new(|_, _| {}));
        s.update_restarter = Some(Arc::new(|_, _| Err("could not start the update helper".into())));
        s.receive_update(Ok(report_with_assets("0.2.0", true, vec![package("0.2.0")])));
        s.open_settings(tx);
    });
    page.settle();
    let staged = PathBuf::from("/tmp/xtstack-0.2.0-macos-universal.zip");
    page.rt.update(|s, _| {
        s.install = InstallState::Ready { version: "0.2.0".into(), staged: staged.clone() };
    });
    page.settle();
    page.click_scrolled("update-restart");
    assert_eq!(page.rt.state.install, InstallState::Ready { version: "0.2.0".into(), staged });
    assert!(page.under("update-restart-error").contains("could not start the update helper"));
    assert!(page.has("update-restart"));
}

#[test]
fn the_open_release_action_opens_the_release_page() {
    let mut page = Page::new(|| App::empty(Mode::Live), true);
    page.rt.update(|s, tx| {
        s.receive_update(Ok(report("0.2.0", true)));
        s.open_settings(tx);
    });
    page.settle();
    page.click_scrolled("update-open");
    let opened = page.rt.take_url_requests();
    assert_eq!(opened, vec!["https://github.com/PersieDaCoder/xtstack/releases/tag/v0.2.0".to_owned()]);
    assert!(page.rt.state.update_open_error.is_none());
}

#[test]
fn a_browser_that_did_not_open_is_reported_in_settings_and_the_notice() {
    let mut page = Page::new(|| App::empty(Mode::Live), true);
    page.rt.update(|s, tx| {
        s.receive_update(Ok(report("0.2.0", true)));
        s.open_settings(tx);
    });
    page.settle();
    let url = "https://github.com/PersieDaCoder/xtstack/releases/tag/v0.2.0";
    page.rt.update(|s, _| s.update_open_failed(url, "no app opened it"));
    page.settle();
    let shown = page.under("update-open-error");
    assert!(shown.contains("The browser did not open") && shown.contains("no app opened it") && shown.contains(url), "{shown}");
    assert!(page.under("notice").contains("no app opened it"));
    page.rt.update(|s, _| s.receive_update(Ok(report("0.2.0", true))));
    page.settle();
    assert!(page.rt.state.update_open_error.is_none());
    assert!(!page.has("update-open-error"));
}

#[test]
fn the_demo_does_not_contact_github() {
    let mut page = Page::demo();
    page.click("settings-open");
    page.click_scrolled("update-check");
    assert!(page.says("live app"));
    assert_eq!(page.rt.state.update, UpdateState::Failed("update checks need the live app".into()));
}
