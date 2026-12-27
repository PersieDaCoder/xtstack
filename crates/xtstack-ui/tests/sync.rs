mod support;

use std::sync::{Arc, Mutex};

use support::Page;
use xtstack_ui::app::{App, Screen};
use rune::{Key, Mods};

type Log = Arc<Mutex<Vec<&'static str>>>;

fn wired() -> (Page, Log) {
    let mut page = Page::demo();
    let log: Log = Arc::default();
    let (freshen, refresh) = (log.clone(), log.clone());
    page.rt.update(move |s, _| {
        s.freshen = Some(Arc::new(move || freshen.lock().unwrap().push("forget")));
        s.refresher = Some(Arc::new(move || refresh.lock().unwrap().push("lists")));
    });
    page.settle();
    (page, log)
}

fn done(page: &mut Page, log: &Log) {
    page.rt.update(|s, _| s.refreshing = false);
    page.settle();
    log.lock().unwrap().clear();
}

#[test]
fn the_button_and_both_keys_forget_first_and_then_read() {
    let (mut page, log) = wired();
    for way in ["button", "cmd-r", "f5"] {
        match way {
            "button" => page.click("sync-now"),
            "cmd-r" => page.cmd(Key::Command('r')),
            _ => page.press(Key::Function(5), Mods::default()),
        }
        assert_eq!(*log.lock().unwrap(), ["forget", "lists"], "{way}");
        done(&mut page, &log);
    }
}

#[test]
fn a_running_sync_is_not_started_again() {
    let (mut page, log) = wired();
    page.click("sync-now");
    assert!(page.disabled("sync-now"));
    assert_eq!(page.get("sync-now").unwrap().label.as_deref(), Some("Syncing"));
    page.press(Key::Function(5), Mods::default());
    assert_eq!(*log.lock().unwrap(), ["forget", "lists"]);
}

#[test]
fn the_open_work_item_is_read_again() {
    let (mut page, log) = wired();
    let loads = log.clone();
    page.rt.update(move |s: &mut App, _| {
        s.item_loader = Some(Arc::new(move |_| loads.lock().unwrap().push("item")));
        s.open_item(0);
        let key = s.item_key(0);
        s.item_loading.remove(&key);
    });
    page.settle();
    log.lock().unwrap().clear();
    page.click("sync-now");
    assert_eq!(*log.lock().unwrap(), ["forget", "item", "lists"]);
    assert_eq!(page.rt.state.screen, Screen::Item);
}

#[test]
fn the_open_pull_request_is_read_again() {
    let (mut page, log) = wired();
    let loads = log.clone();
    page.rt.update(move |s: &mut App, _| {
        let key = s.pr_key(0);
        s.open_pr_key(&key);
        s.loader = Some(Arc::new(move |_| loads.lock().unwrap().push("pull request")));
    });
    page.settle();
    log.lock().unwrap().clear();
    page.press(Key::Function(5), Mods::default());
    assert_eq!(*log.lock().unwrap(), ["forget", "pull request", "lists"]);
}
