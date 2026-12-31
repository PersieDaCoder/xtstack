mod support;

use std::sync::{Arc, Mutex};

use rune::{Key, Mods};
use support::Page;
use xtstack_core::home::home_data::{HomeData, Said};
use xtstack_core::home::home_events::{Event, EventKind};
use xtstack_core::home::home_view_model::Target;
use xtstack_core::home::read_home::HomeLoad;
use xtstack_core::storage::store::Shelf;
use xtstack_ui::app::{App, Keep, Mode, Notifier, Screen, Stored, keep};
use xtstack_ui::demo;

#[derive(Default)]
struct Banners(Mutex<Vec<Event>>, Mutex<u32>);

impl Notifier for Banners {
    fn post(&self, event: &Event) {
        self.0.lock().unwrap().push(event.clone());
    }

    fn test(&self) {
        *self.1.lock().unwrap() += 1;
    }
}

thread_local! {
    static POSTED: Arc<Banners> = Arc::default();
}

fn live() -> App {
    let mut app = App::empty(Mode::Live);
    app.dash.clock = Some(demo::now());
    app.receive(demo::snapshot());
    app.keyring.book = demo::book();
    app.keyring.loaded = true;
    app.dash.loader = Some(Arc::new(|_| {}));
    app.dash.notifier = Some(POSTED.with(Clone::clone));
    app
}

fn give(page: &mut Page, data: HomeData) {
    page.rt.update(|s, _| {
        s.read_home();
        s.receive_home(Ok(HomeLoad { data, retry_after: None }));
        s.dash.clock = Some(s.now() + 60_000);
    });
    page.settle();
}

fn posted() -> Vec<String> {
    POSTED.with(|p| p.0.lock().unwrap().iter().map(|e| e.text.clone()).collect())
}

/// The work items of the demo, with a mention on the first `count`.
fn mentioned(count: usize) -> (HomeData, HomeData) {
    let old = demo::home(&App::demo()).0;
    let mut new = old.clone();
    for watch in new.items.iter_mut().take(count) {
        watch.others =
            Some(vec![Said { when: xtstack_core::dates::iso(demo::now() + 30_000), mentions_me: true, by: "Kim Example".into() }]);
        watch.comments += 1;
    }
    (old, new)
}

#[test]
fn a_mention_shows_as_a_banner_and_behind_the_bell_until_it_is_opened() {
    let (old, new) = mentioned(1);
    let mut page = Page::new(live, true);
    give(&mut page, old);
    assert!(posted().is_empty() && !page.has("bell-count"));
    let id = new.items[0].item.id;
    give(&mut page, new);
    assert_eq!(posted(), [format!("Kim Example mentioned you in {id}")]);
    assert_eq!(page.under("bell-count"), "1");
    page.click("bell");
    assert!(page.under("told-0").contains(&format!("Kim Example mentioned you in {id}")));
    page.click("told-0");
    assert_eq!(page.rt.state.screen, Screen::Item);
    assert_eq!(page.rt.state.unread(), 0);
    assert!(!page.has("bell-count") && !page.has("bell-body"));
    assert_eq!(page.rt.state.dash.told.len(), 1, "it stays in the list for later");
}

#[test]
fn many_events_at_once_post_few_banners_and_stay_in_the_list() {
    let (old, new) = mentioned(9);
    let mut page = Page::new(live, true);
    give(&mut page, old);
    give(&mut page, new);
    assert_eq!((posted().len(), page.rt.state.unread()), (5, 9));
    page.click("bell");
    page.click("bell-read-all");
    assert_eq!(page.rt.state.unread(), 0);
    assert!(page.has("told-0"));
}

#[test]
fn a_banner_opens_its_work_item() {
    let mut page = Page::demo();
    let target = Target::Item(page.rt.state.items[3].reference());
    page.rt.update(|s, tx| s.open_event(&target, None, tx));
    page.settle();
    assert_eq!(page.rt.state.screen, Screen::Item);
    assert_eq!(page.rt.state.selected_index(), Some(3));
}

#[test]
fn the_keys_open_and_close_the_list() {
    let mut page = Page::demo();
    page.cmd(Key::Command('1'));
    let both = Mods { cmd: true, shift: true, ..Mods::default() };
    page.press(Key::Command('n'), both);
    assert!(page.has("bell-body"));
    assert_eq!(page.focused().and_then(|e| e.key).as_deref(), Some("told-0"));
    page.press(Key::Escape, Mods::default());
    assert!(!page.has("bell-body"));
}

#[test]
fn the_settings_send_a_test_banner_and_say_what_to_check() {
    let mut page = Page::new(live, true);
    page.rt.update(|s, tx| s.open_settings(tx));
    page.settle();
    assert!(!page.has("banner-answer"));
    page.click_scrolled("banner-test");
    assert_eq!(POSTED.with(|p| *p.1.lock().unwrap()), 1);
    assert!(page.under("banner-answer").contains("Focus"));
    assert_eq!(page.rt.state.unread(), 0, "a test is not news");
    page.rt.update(|s, _| s.dash.banners = Some(false));
    page.settle();
    assert!(page.under("banner-answer").contains("blocks"));
}

#[test]
fn a_blocked_system_says_so() {
    assert!(Page::scene("bell-blocked", true).has("bell-allow"));
    assert!(!Page::scene("bell", true).has("bell-allow"));
    for (dark, size) in [(true, xtstack_ui::SIZE), (false, (1100.0, 640.0))] {
        for name in ["bell", "bell-blocked", "bell-empty"] {
            assert_eq!(Page::scene_at(name, dark, size).overflows(), Vec::<String>::new(), "{name}");
        }
    }
}

#[test]
fn the_list_is_kept_and_goes_with_its_account() {
    let folder = std::env::temp_dir().join(format!("xtstack-bell-{}", std::process::id()));
    let shelf = Shelf::new(&folder);
    let told = {
        let mut page = Page::demo();
        page.cmd(Key::Command('1'));
        page.rt.state.dash.told.clone()
    };
    assert!(told.iter().any(|t| t.event.kind == EventKind::Mentioned) && told.iter().any(|t| t.event.kind == EventKind::Comments));
    keep(&shelf, &Keep::Told(told.clone())).unwrap();
    assert_eq!(Stored::read(&shelf).told, told);
    let (org, account) = told[0].event.target.reader();
    shelf.forget(org, account).unwrap();
    assert!(Stored::read(&shelf).told.iter().all(|t| t.event.target.reader() != (org, account)));
    std::fs::remove_dir_all(&folder).unwrap();
}
