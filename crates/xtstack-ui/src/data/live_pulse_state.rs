//! Shows what others change in Azure DevOps a few seconds after they do it, without a sync by hand.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use rune::Tx;
use xtstack_core::data::live_pulse::{Pulse, PulseAsk, Talked};
use xtstack_core::model::{PrKey, PrStatus, PullRequest, Vote, WorkItem};
use xtstack_core::work_items::read_item_lists::ItemLists;

use crate::app::{App, Screen, key_of};
use crate::data::read_queue_state::Want;

pub type PulseLoader = Arc<dyn Fn(PulseAsk) + Send + Sync>;

/// Gets the readers to leave alone.
pub type Lister = Arc<dyn Fn(Vec<String>) + Send + Sync>;

/// While you look at the window. A look at the work items is one small request for each PAT.
const NEAR: i64 = 2_000;

/// Another window has the focus. This one may still be in view, beside the browser.
const BESIDE: i64 = 5_000;

const BESIDE_FOR: i64 = 10 * 60_000;

/// Not used for some time: only for notifications.
const FAR: i64 = 30_000;

/// The pull request lists are larger, so they are read less often.
const PRS_EVERY: i64 = 8_000;

/// Azure DevOps lists pull requests without their comments. Each look reads the threads of some of them.
const TALKS: usize = 12;

const AFTER_ERROR: i64 = 10_000;
const LIST_AGAIN: i64 = 30_000;
const LONGEST_WAIT: i64 = 3_600_000;
const AFTER_REFUSAL: i64 = 5 * 60_000;

/// A change that was saved while the last look ran can carry a slightly older time.
const OVERLAP: i64 = 10_000;

const FIRST_LOOK: i64 = 5 * 60_000;

/// One PAT on one organization. Each has its own clock and its own trouble.
#[derive(Default)]
struct Reader {
    /// The newest change that was seen, by the clock of the server.
    since: Option<i64>,
    /// Not asked before this time.
    hold: i64,
    /// The part of `hold` that a return to the window does not end: a refusal, or a request to wait.
    firm: i64,
    /// The server asked to wait until then.
    slow: i64,
    items_hold: i64,
}

#[derive(Default)]
pub struct Live {
    pub loader: Option<PulseLoader>,
    /// Reads the work item lists, without the pull requests.
    pub lister: Option<Lister>,
    asked: bool,
    asked_at: i64,
    /// Since when another window has the focus.
    away: Option<i64>,
    next: i64,
    prs_next: i64,
    readers: HashMap<String, Reader>,
    items: HashMap<String, u32>,
    /// State and person of changed items that are not in the lists.
    strangers: HashMap<String, (String, String)>,
    /// Items that are read once more, because the reply was old.
    pub(crate) again: HashSet<String>,
    /// The marks of the pull requests of each organization.
    prs: HashMap<String, HashMap<String, u64>>,
    talks: HashMap<String, u64>,
    turn: usize,
    relist: bool,
    relist_items: bool,
    listing: bool,
    list_after: i64,
    /// The open pull request changed and is not read again yet.
    reread: bool,
    home: Option<Vec<(String, u32)>>,
}

fn name(key: &PrKey) -> String {
    format!("{}/{}", key.place.org.to_lowercase(), key.id)
}

impl App {
    /// Looks at once when you come back to the window.
    pub fn look_live(&mut self, focused: bool) {
        self.live.away = (!focused).then(|| self.now());
        if focused {
            (self.live.next, self.live.prs_next) = (0, 0);
            self.live.readers.values_mut().for_each(|r| r.hold = r.firm);
            // You can come back from the settings of the system.
            if let Some(notifier) = &self.dash.notifier {
                notifier.check();
            }
        }
    }

    /// Another window has the focus.
    pub(crate) fn is_away(&self) -> bool {
        self.live.away.is_some()
    }

    /// After a change of the accounts, each PAT gets a new try.
    pub(crate) fn forget_readers(&mut self) {
        self.live.readers.clear();
        self.live.prs.clear();
    }

    /// Azure DevOps asked one of the readers to wait. Large reads that nobody asked for wait too.
    pub(crate) fn is_slowed(&self) -> bool {
        let now = self.now();
        self.live.readers.values().any(|r| now < r.slow)
    }

    fn held(&self, now: i64) -> Vec<String> {
        self.live.readers.iter().filter(|(_, r)| now < r.hold).map(|(name, _)| name.clone()).collect()
    }

    fn live_pace(&self) -> i64 {
        match self.live.away {
            None => NEAR,
            Some(at) if self.now() - at < BESIDE_FOR => BESIDE,
            Some(_) => FAR,
        }
    }

    pub(crate) fn tick_live(&mut self, tx: &mut Tx) {
        if self.live.loader.is_none() || !self.keyring.loaded || self.keyring.book.holders.is_empty() || self.loading {
            return;
        }
        self.settle_live();
        if self.live.asked {
            return;
        }
        let now = self.now();
        if now < self.live.next {
            tx.wake_after(Duration::from_millis((self.live.next - now) as u64));
            return;
        }
        let ask = self.live_ask(now);
        if let Some(loader) = self.live.loader.clone() {
            (self.live.asked, self.live.asked_at) = (true, now);
            loader(ask);
        }
    }

    /// Reads that had to wait for another read or for an open dialog.
    fn settle_live(&mut self) {
        let free = !self.refreshing && !self.live.listing && !self.has_dialog() && !self.is_sending();
        let (now, slowed) = (self.now(), self.is_slowed());
        if free && self.live.relist && !slowed {
            (self.live.relist, self.live.relist_items) = (false, false);
            self.drop_kept();
            self.read_quietly();
        } else if free && self.live.relist_items && now >= self.live.list_after {
            self.live.relist_items = false;
            self.drop_kept();
            match self.live.lister.clone() {
                Some(list) => {
                    // A reader that waits is asked for its list when the wait ends. A refused one is not.
                    let waits = |r: &Reader| now < r.hold && (now < r.slow || now >= r.firm);
                    if let Some(end) = self.live.readers.values().filter(|r| waits(r)).map(|r| r.hold).max() {
                        (self.live.relist_items, self.live.list_after) = (true, end.max(now + LIST_AGAIN));
                    }
                    self.live.listing = true;
                    list(self.held(now));
                }
                None => self.read_quietly(),
            }
        }
        // An overview that was asked for before the change does not count.
        if self.live.reread && !self.pr_loading && self.open_key().is_none_or(|key| !self.library.is_reading(&Want::Overview(key))) {
            self.live.reread = false;
            if self.screen == Screen::PrReview {
                self.need_overview();
            }
        }
        if self.live.home.is_some() && !self.is_reading_home() && !self.is_home_held() && !slowed {
            let changed = self.live.home.take().unwrap_or_default();
            self.ask_home_about(changed);
        }
    }

    fn live_ask(&mut self, now: i64) -> PulseAsk {
        let prs = now >= self.live.prs_next;
        let mut threads: Vec<PrKey> = self.open_pr.iter().filter(|_| self.screen == Screen::PrReview).map(PullRequest::key).collect();
        if prs {
            self.live.prs_next = now + self.live_pace().max(PRS_EVERY);
            let watched: Vec<PrKey> = self
                .dash
                .data
                .iter()
                .flat_map(|d| &d.prs)
                .filter(|w| w.status == PrStatus::Active && (w.mine || w.reviewers.iter().any(|r| r.me)))
                .map(|w| w.pr.key())
                .collect();
            let from = self.live.turn;
            for step in 0..TALKS.min(watched.len()) {
                let key = &watched[(from + step) % watched.len()];
                if !threads.iter().any(|t| name(t) == name(key)) {
                    threads.push(key.clone());
                }
            }
            self.live.turn = if watched.is_empty() { 0 } else { (from + TALKS) % watched.len() };
        }
        let sprint = self.board.place.as_ref().zip(self.board.current()).filter(|_| self.screen == Screen::Sprint);
        PulseAsk {
            since: xtstack_core::dates::iso(now - FIRST_LOOK),
            since_by: self
                .live
                .readers
                .iter()
                .filter_map(|(name, r)| Some((name.clone(), xtstack_core::dates::iso(r.since? - OVERLAP))))
                .collect(),
            skip: self.held(now),
            skip_items: self.live.readers.iter().filter(|(_, r)| now < r.items_hold).map(|(name, _)| name.clone()).collect(),
            items: self.items.iter().map(|i| (i.org.clone(), i.id)).collect(),
            sprint: sprint.map(|(place, sprint)| (place.org.clone(), sprint.path.clone())),
            prs,
            threads,
        }
    }

    pub fn receive_pulse(&mut self, pulse: Result<Pulse, String>) {
        self.live.asked = false;
        let now = self.now();
        let pulse = pulse.unwrap_or_else(|_| Pulse { failed: true, ..Pulse::default() });
        self.live.next = now + if pulse.failed { AFTER_ERROR } else { self.live_pace() };
        self.mind_readers(&pulse, now);
        let (items, moved, talks) = (
            self.new_items(pulse.items),
            pulse.prs.map(|prs| self.new_prs(prs, &pulse.whole)).unwrap_or_default(),
            self.new_talks(pulse.threads),
        );
        if items.is_empty() && moved.is_empty() && talks.is_empty() {
            return self.settle_live();
        }
        self.drop_kept();
        self.show_items(items);
        self.show_prs(&moved, &talks);
        let mut changed: Vec<(String, u32)> =
            moved.iter().map(|pr| (pr.org.clone(), pr.id)).chain(talks.iter().map(|t| (t.key.place.org.clone(), t.key.id))).collect();
        changed.extend(self.live.home.take().unwrap_or_default());
        self.live.home = Some(changed);
        self.settle_live();
    }

    /// The reads that follow must not get a reply from before the change.
    fn drop_kept(&self) {
        if let Some(freshen) = &self.freshen {
            freshen();
        }
    }

    fn mind_readers(&mut self, pulse: &Pulse, now: i64) {
        // Until a change is seen the start stays where it was, so nothing is skipped after a sleep.
        let start = self.live.asked_at - FIRST_LOOK + OVERLAP;
        for (name, newest) in &pulse.looked {
            let reader = self.live.readers.entry(name.clone()).or_default();
            reader.since = (*newest).max(reader.since.or(Some(start)));
        }
        for trouble in &pulse.trouble {
            let asked = trouble.retry_after.map_or(0, |wait| (i64::from(wait) * 1000).min(LONGEST_WAIT));
            let until = now + asked.max(if trouble.refused { AFTER_REFUSAL } else { AFTER_ERROR });
            let reader = self.live.readers.entry(trouble.reader.clone()).or_default();
            if asked > 0 {
                reader.slow = reader.slow.max(until);
            }
            if trouble.items_only {
                reader.items_hold = reader.items_hold.max(until);
                continue;
            }
            reader.hold = reader.hold.max(until);
            if trouble.refused || asked > 0 {
                reader.firm = reader.firm.max(until);
            }
        }
    }

    /// The work item lists, read after a change. Everything else stays as it is, also the filter.
    pub fn receive_items(&mut self, lists: Result<ItemLists, String>) {
        self.live.listing = false;
        let lists = lists.unwrap_or_else(|_| ItemLists { again: true, ..ItemLists::default() });
        if lists.again {
            (self.live.relist_items, self.live.list_after) = (true, self.live.list_after.max(self.now() + LIST_AGAIN));
        }
        if lists.items.is_empty() && (lists.again || !lists.missing.is_empty()) {
            return;
        }
        let ItemLists { mut items, missing, .. } = lists;
        let out = |i: &WorkItem| {
            missing
                .iter()
                .any(|(org, project)| org.eq_ignore_ascii_case(&i.org) && (project.is_empty() || project.eq_ignore_ascii_case(&i.project)))
        };
        let here: HashSet<String> = items.iter().map(|i| key_of(&i.org, i.id)).collect();
        let kept = self.items[..self.listed].iter().filter(|i| out(i) && !here.contains(&key_of(&i.org, i.id)));
        items.extend(kept.cloned());
        items.sort_by(|a, b| b.changed.cmp(&a.changed));
        let edited = self.edited_keys();
        self.take_items(items, &edited);
        self.show_taken_items();
        self.place_kept();
    }

    /// The items that are newer than what the app has.
    fn new_items(&mut self, items: Vec<WorkItem>) -> Vec<WorkItem> {
        items
            .into_iter()
            .filter(|item| {
                let key = key_of(&item.org, item.id);
                let known = self.index_of(&key).map(|at| self.items[at].rev);
                self.live.items.insert(key, item.rev) != Some(item.rev) && known.is_none_or(|rev| rev < item.rev)
            })
            .collect()
    }

    fn show_items(&mut self, items: Vec<WorkItem>) {
        if items.is_empty() {
            return;
        }
        let (mut board, mut lists) = (false, false);
        for item in items {
            let key = key_of(&item.org, item.id);
            match self.index_of(&key) {
                // The lists of the server decide which items are yours.
                Some(at) if at < self.listed => {
                    let old = &self.items[at];
                    lists |= old.assigned_to != item.assigned_to || old.state != item.state;
                }
                Some(_) => {}
                None => {
                    // It can only have come into the lists with a new state or a new person.
                    let now = (item.state.clone(), item.assigned_to.clone());
                    lists |= self.live.strangers.get(&key) != Some(&now);
                    self.live.strangers.insert(key, now);
                    board |= self.screen == Screen::Sprint;
                    continue;
                }
            }
            board |= self.screen == Screen::Sprint && self.items[self.places[&key]].iteration != item.iteration;
            self.adopt(item);
            self.reload_open_item(&key);
        }
        if lists {
            // Another list that waits does not hold this one back.
            (self.live.relist_items, self.live.list_after) = (true, 0);
        }
        self.refilter();
        self.rebuild_board();
        self.rebuild_results();
        if board && !self.board.loading {
            self.reload_board();
        }
    }

    /// The pull requests that changed. One that is new or gone asks for the lists. `whole` names the
    /// organizations whose list is complete.
    fn new_prs(&mut self, prs: Vec<(PullRequest, u64)>, whole: &[String]) -> Vec<PullRequest> {
        let mut here: HashMap<String, HashMap<String, u64>> = whole.iter().map(|org| (org.clone(), HashMap::new())).collect();
        for (pr, mark) in &prs {
            here.entry(pr.org.to_lowercase()).or_default().insert(name(&pr.key()), *mark);
        }
        let mut moved = false;
        let mut out = Vec::new();
        for (pr, mark) in prs {
            // The first look at an organization only learns.
            let Some(old) = self.live.prs.get(&pr.org.to_lowercase()) else { continue };
            match old.get(&name(&pr.key())) {
                Some(was) if *was == mark => {}
                Some(_) => out.push(pr),
                None => moved = true,
            }
        }
        for (org, marks) in here {
            let all = whole.contains(&org);
            let old = self.live.prs.entry(org).or_default();
            if all {
                moved |= old.keys().any(|key| !marks.contains_key(key));
                *old = marks;
            } else {
                old.extend(marks);
            }
        }
        if moved {
            // Once for each change, also when the lists have to wait.
            self.live.relist = true;
            self.live.home.get_or_insert_default();
        }
        out
    }

    /// The first look at a pull request is compared with what the app shows.
    fn new_talks(&mut self, talks: Vec<Talked>) -> Vec<Talked> {
        let mut out = Vec::new();
        for talk in talks {
            let moved = match self.live.talks.insert(name(&talk.key), talk.mark) {
                Some(old) => old != talk.mark,
                None => {
                    let same = |pr: &&PullRequest| pr.id == talk.key.id && pr.org.eq_ignore_ascii_case(&talk.key.place.org);
                    let shown = self.open_pr.iter().chain(&self.prs).find(same).filter(|pr| pr.threads_loaded);
                    shown.is_some_and(|pr| {
                        pr.open_threads != talk.open || xtstack_core::dates::millis(&talk.latest) > xtstack_core::dates::millis(&pr.updated)
                    })
                }
            };
            if moved {
                out.push(talk);
            }
        }
        out
    }

    fn show_prs(&mut self, moved: &[PullRequest], talks: &[Talked]) {
        if moved.is_empty() && talks.is_empty() {
            return;
        }
        let same = |pr: &PullRequest, org: &str, id: u32| pr.id == id && pr.org.eq_ignore_ascii_case(org);
        let mut open_moved = false;
        for fresh in moved {
            open_moved |= self.open_pr.as_ref().is_some_and(|pr| same(pr, &fresh.org, fresh.id));
            // A vote that you chose and did not send stays.
            if self.open_pr.as_ref().is_some_and(|pr| same(pr, &fresh.org, fresh.id)) && self.vote == self.old_vote() {
                self.vote = fresh.my_vote.unwrap_or(Vote::NoVote);
            }
            for pr in self.prs.iter_mut().chain(self.open_pr.iter_mut()).filter(|pr| same(pr, &fresh.org, fresh.id)) {
                pr.title.clone_from(&fresh.title);
                pr.target_branch.clone_from(&fresh.target_branch);
                pr.status = fresh.status;
                pr.draft = fresh.draft;
                pr.auto_complete = fresh.auto_complete;
                pr.my_vote = fresh.my_vote;
                pr.required = fresh.required;
                pr.conflicts = fresh.conflicts;
            }
        }
        for talk in talks {
            open_moved |= self.open_pr.as_ref().is_some_and(|pr| same(pr, &talk.key.place.org, talk.key.id));
            for pr in self.prs.iter_mut().chain(self.open_pr.iter_mut()).filter(|pr| same(pr, &talk.key.place.org, talk.key.id)) {
                (pr.open_threads, pr.threads_loaded) = (talk.open, true);
                if xtstack_core::dates::millis(&talk.latest) > xtstack_core::dates::millis(&pr.updated) {
                    pr.updated.clone_from(&talk.latest);
                }
            }
        }
        self.refilter_prs();
        self.live.reread |= open_moved && self.screen == Screen::PrReview;
    }
}
