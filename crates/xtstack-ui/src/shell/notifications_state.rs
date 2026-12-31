//! The notifications: the list behind the bell, and the banners of the system.

use rune::Tx;
use xtstack_core::home::home_events::{Event, EventKind, Told};
use xtstack_core::home::home_view_model::Target;

use crate::app::{App, Screen};
use crate::home::home_state::Keep;
use crate::pull_requests::pr_page_state::PrPage;

pub const BELL: &str = "bell";
const KEPT: usize = 200;

/// More than this at once, such as after a weekend, go only to the list.
const BANNERS: usize = 5;

impl App {
    pub fn unread(&self) -> usize {
        self.dash.told.iter().filter(|t| !t.read).count()
    }

    pub(crate) fn take_events(&mut self, events: Vec<Event>) {
        if events.is_empty() {
            return;
        }
        let at = self.now();
        let mut banners = 0;
        for event in events {
            let read = self.is_in_view(&event.target);
            if let Some(notifier) = self.dash.notifier.as_ref().filter(|_| !read && banners < BANNERS) {
                notifier.post(&event);
                banners += 1;
            }
            self.dash.told.insert(0, Told { event, at, read });
        }
        self.dash.told.truncate(KEPT);
        self.keep_told();
    }

    /// You look at it now, so it is not news.
    fn is_in_view(&self, target: &Target) -> bool {
        if self.is_away() {
            return false;
        }
        match target {
            Target::Pr(_) => {
                self.screen == Screen::PrReview && self.open_pr.as_ref().is_some_and(|pr| target.is_same(&Target::Pr(pr.key())))
            }
            Target::Item(_) => {
                self.screen == Screen::Item
                    && self.selected_index().is_some_and(|at| target.is_same(&Target::Item(self.items[at].reference())))
            }
        }
    }

    fn keep_told(&self) {
        self.keep(Keep::Told(self.dash.told.clone()));
    }

    pub(crate) fn read_told(&mut self, target: &Target) {
        let mut moved = false;
        for told in self.dash.told.iter_mut().filter(|t| !t.read && t.event.target.is_same(target)) {
            (told.read, moved) = (true, true);
        }
        if moved {
            self.keep_told();
        }
    }

    pub fn read_all_told(&mut self) {
        self.dash.told.iter_mut().for_each(|t| t.read = true);
        self.keep_told();
    }

    pub fn test_banner(&mut self) {
        if let Some(notifier) = &self.dash.notifier {
            notifier.test();
            notifier.check();
            self.dash.tested = true;
        }
    }

    /// After an account is removed.
    pub fn drop_told(&mut self, org: &str, account: &str) {
        self.dash.told.retain(|t| {
            let (o, a) = t.event.target.reader();
            !(o.eq_ignore_ascii_case(org) && a.eq_ignore_ascii_case(account))
        });
        self.keep_told();
    }

    pub fn flip_bell(&mut self, tx: &mut Tx) {
        if self.open_menu == Some(BELL) {
            self.open_menu = None;
            return;
        }
        self.open_menu = Some(BELL);
        if let Some(notifier) = &self.dash.notifier {
            notifier.check();
        }
        if tx.by_keys() {
            tx.focus_when_shown(if self.dash.told.is_empty() { "bell-switches" } else { "told-0" }, true);
        }
    }

    pub fn open_told(&mut self, at: usize, tx: &mut Tx) {
        let Some(event) = self.dash.told.get(at).map(|t| t.event.clone()) else { return };
        self.open_menu = None;
        self.open_event(&event.target, event.thread, tx);
    }

    /// From the list, or from a banner of the system.
    pub fn open_event(&mut self, target: &Target, thread: Option<u32>, tx: &mut Tx) {
        if self.has_dialog() {
            return;
        }
        self.open_menu = None;
        // A banner knows only where the item is. The list knows the rest.
        let known = self.dash.told.iter().map(|t| &t.event).find(|e| e.target.is_same(target)).cloned();
        let talk = known.as_ref().is_some_and(|e| matches!(e.kind, EventKind::Mentioned | EventKind::ItemComments));
        self.read_told(target);
        match known.as_ref().map_or(target, |e| &e.target) {
            Target::Pr(key) => {
                let watched = |d: &xtstack_core::home::home_data::HomeData| {
                    d.prs.iter().any(|p| p.pr.id == key.id && p.pr.org.eq_ignore_ascii_case(&key.place.org))
                };
                if self.known_pr(&key.place.org, key.id).is_some() || self.dash.data.as_ref().is_some_and(watched) {
                    self.open_watched(key, thread, PrPage::Overview, tx);
                } else {
                    // Closed some time ago, so it is not in the lists.
                    crate::widgets::browse::browse(self, tx, &xtstack_core::pull_requests::read_pr::web_of(key));
                }
            }
            Target::Item(item) => {
                let home = self.screen == Screen::Home;
                if home {
                    self.leave_home();
                }
                self.open_reference(item, tx);
                self.from_home = home;
                if talk {
                    tx.scroll_into_view("item-comments");
                }
            }
        }
    }
}
