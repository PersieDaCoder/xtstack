mod support;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use support::Page;
use xtstack_core::update::{CURRENT_VERSION, Latest, Report};
use xtstack_ui::app::{App, Mode, UpdateState};

fn report(version: &str, newer: bool) -> Report {
    let tag = format!("v{version}");
    Report {
        current: CURRENT_VERSION.to_owned(),
        latest: Latest {
            tag: tag.clone(),
            version: version.to_owned(),
            name: format!("XTStack {version}"),
            url: format!("https://github.com/PersieDaCoder/xtstack/releases/tag/{tag}"),
        },
        newer,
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
fn the_update_action_says_it_opens_the_release_page() {
    let mut page = Page::new(|| App::empty(Mode::Live), true);
    page.rt.update(|s, _| s.receive_update(Ok(report("0.2.0", true))));
    page.settle();
    let button = page.under("update-available");
    assert!(button.contains("Get 0.2.0"), "update button says {button:?}");
    page.click("update-available");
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
