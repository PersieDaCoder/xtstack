use xtstack_core::home::{
    Due, Event, GroupKind, HomeData, HomeRow, HomeView, Lens, Marks, Pace, Reason, SourceState,
    Target as Subject, Told, look, view,
};
use xtstack_core::live::{HomeAsk, HomeLoad};
use xtstack_core::model::PrKey;
use xtstack_core::store::{self, Cached, CachedHome, Settings, Shelf};

use super::*;

pub type HomeLoader = Arc<dyn Fn(HomeAsk) + Send + Sync>;
pub type Keeper = Arc<dyn Fn(Keep) + Send + Sync>;

pub trait Notifier: Send + Sync {
    fn post(&self, event: &Event);
    /// Ask the system if it shows the banners. The answer goes to `Dash::banners`.
    fn check(&self) {}
    /// Open the notification settings of the system.
    fn settings(&self) {}
    /// Post a banner that is about nothing, to see if the system shows it.
    fn test(&self) {}
}

#[derive(Clone, Debug, PartialEq)]
pub enum Keep {
    Marks(Marks),
    Told(Vec<Told>),
    Settings(Settings),
    Draft(store::Draft),
    Drop(String),
    Home(Box<HomeData>, String),
    Snapshot(Box<Snapshot>, String),
}

pub fn keep(shelf: &Shelf, what: &Keep) -> Result<(), String> {
    match what {
        Keep::Marks(marks) => shelf.save_marks(marks),
        Keep::Told(told) => shelf.save_told(told),
        Keep::Settings(settings) => shelf.save_settings(settings),
        Keep::Draft(draft) => shelf.keep_draft(draft),
        Keep::Drop(key) => shelf.drop_draft(key),
        Keep::Home(data, at) => shelf.save_home(data, at),
        Keep::Snapshot(snapshot, at) => shelf.save_snapshot(snapshot, at),
    }
}

#[derive(Clone, Debug, Default)]
pub struct Stored {
    pub marks: Marks,
    pub told: Vec<Told>,
    pub settings: Settings,
    pub drafts: Vec<store::Draft>,
    pub snapshot: Option<Cached>,
    pub home: Option<CachedHome>,
    pub problems: Vec<String>,
}

impl Stored {
    pub fn read(shelf: &Shelf) -> Stored {
        fn take<T: Default>(result: Result<T, String>, problems: &mut Vec<String>) -> T {
            result.unwrap_or_else(|error| {
                problems.push(error);
                T::default()
            })
        }
        let mut problems = Vec::new();
        Stored {
            marks: take(shelf.marks(), &mut problems),
            told: take(shelf.told(), &mut problems),
            settings: take(shelf.settings(), &mut problems),
            drafts: take(shelf.drafts(), &mut problems),
            snapshot: take(shelf.snapshot(), &mut problems),
            home: take(shelf.home(), &mut problems),
            problems,
        }
    }
}

#[derive(Default)]
pub struct Dash {
    pub loader: Option<HomeLoader>,
    pub notifier: Option<Arc<dyn Notifier>>,
    /// The notifications, newest first.
    pub told: Vec<Told>,
    /// The system shows the banners. `None` when it did not say.
    pub banners: Option<bool>,
    /// A test banner was sent since the settings opened.
    pub tested: bool,
    pub keeper: Option<Keeper>,
    pub flusher: Option<Arc<dyn Fn() + Send + Sync>>,
    pub auditor: Option<Auditor>,
    pub data: Option<HomeData>,
    pub view: HomeView,
    pub news: BTreeMap<String, &'static str>,
    pub checks: BTreeMap<String, &'static str>,
    pub holds: BTreeSet<String>,
    pub marks: Marks,
    pub settings: Settings,
    pub at: Option<String>,
    pub error: Option<String>,
    pub since: Option<String>,
    pub chosen: Option<String>,
    pub opened: BTreeSet<u8>,
    pub clock: Option<i64>,
    pace: Pace,
    asked: Option<Due>,
    thread_due: Option<u32>,
    moved: Option<f64>,
}

pub fn row_id(row: &HomeRow) -> String {
    match &row.target {
        Subject::Pr(key) => format!("pr-{}/{}", key.place.org.to_lowercase(), key.id),
        Subject::Item(item) => format!("item-{}", key_of(&item.org, item.id)),
    }
}

pub fn group_name(kind: GroupKind) -> &'static str {
    match kind {
        GroupKind::MyPrs => "My PRs",
        GroupKind::ToReview => "To review",
        GroupKind::StillOpen => "Merged, item still open",
        GroupKind::PlanGaps => "Plan gaps",
        GroupKind::News => "News on my items",
        GroupKind::DoneToday => "Done today",
    }
}

pub fn act_name(row: &HomeRow) -> String {
    match &row.reason {
        Reason::Comments { count, .. } => format!(
            "open {count} new {}",
            if *count == 1 { "comment" } else { "comments" }
        ),
        Reason::CheckFailed { .. } => "open the checks".into(),
        Reason::Conflict => "open the pull request".into(),
        Reason::Ready => "open the pull request to complete it".into(),
        Reason::AuthorAnswered { .. } => "open the answered thread".into(),
        Reason::Required | Reason::Optional => "open the review".into(),
        Reason::StillOpen { .. } => "open the item and choose the state".into(),
        Reason::Gaps(_) => "open the item and fill in the plan".into(),
        Reason::ItemComments { .. } => "open the comments".into(),
        _ => "open it".into(),
    }
}

impl App {
    pub fn now(&self) -> i64 {
        let real = || {
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as i64
        };
        self.dash.clock.unwrap_or_else(|| {
            if self.mode == Mode::Demo {
                demo::now()
            } else {
                real()
            }
        })
    }

    fn clock(&self) -> String {
        clock_at(self.now())
    }

    fn day_start(&self) -> i64 {
        let now = self.now();
        if self.mode == Mode::Demo {
            now - now.rem_euclid(86_400_000)
        } else {
            xtstack_core::dates::day_start(now)
        }
    }

    fn lens(&self) -> Lens {
        Lens {
            now: self.now(),
            day_start: self.day_start(),
            today: self.today,
            project: self
                .current_project()
                .map(|p| (p.org.clone(), p.project.clone())),
            focus: self
                .open_pr
                .as_ref()
                .filter(|_| self.screen == Screen::Review)
                .map(PullRequest::key),
            switches: self.dash.settings.switches,
        }
    }

    pub fn keep(&self, what: Keep) {
        if let Some(keeper) = &self.dash.keeper {
            keeper(what);
        }
    }

    pub fn restore(&mut self, stored: Stored) {
        self.dash.marks = stored.marks;
        self.dash.told = stored.told;
        self.dash.since = self
            .dash
            .marks
            .visited
            .as_deref()
            .and_then(xtstack_core::dates::millis)
            .map(clock_at);
        self.widths.load(&stored.settings.widths);
        self.dash.settings = stored.settings;
        self.font_applied = None;
        self.apply_all_table_prefs();
        self.theme = self.dash.settings.dark;
        if let Some(dark) = self.theme {
            self.was_dark = dark;
        }
        if let Some(cached) = stored.snapshot
            && self.items.is_empty()
        {
            let keeper = self.dash.keeper.take();
            self.receive(cached.snapshot.clone());
            self.stamp_reads(&cached.snapshot, &cached.at);
            self.dash.keeper = keeper;
            self.synced = Some(cached.at.clone());
            self.stale_at = Some(cached.at);
        }
        if let Some(cached) = stored.home {
            self.dash.at = Some(cached.at);
            self.dash.view = view(&cached.data, &self.dash.marks, &self.lens());
            self.dash.data = Some(cached.data);
            self.relook_prs();
        }
        self.take_drafts(stored.drafts);
        if let Some(problem) = stored.problems.into_iter().next() {
            self.notice = Some(problem);
        }
    }

    pub fn read_home(&mut self) {
        self.want_fresh();
        self.dash.pace = Pace::default();
        self.ask_home(Due::Deep);
    }

    pub fn is_reading_home(&self) -> bool {
        self.dash.asked.is_some()
    }

    fn ask_home(&mut self, due: Due) {
        self.ask_home_with(due, Vec::new());
    }

    pub(super) fn is_home_held(&self) -> bool {
        self.dash.pace.is_held(self.now())
    }

    /// Reads the lists of Home, and all of the pull requests that changed.
    pub(super) fn ask_home_about(&mut self, changed: Vec<(String, u32)>) {
        if self.dash.loader.is_some() {
            self.ask_home_with(Due::Lists, changed);
        }
    }

    fn ask_home_with(&mut self, due: Due, changed: Vec<(String, u32)>) {
        if self.dash.asked.is_some() {
            return;
        }
        let Some(loader) = self.dash.loader.clone() else {
            if self.mode == Mode::Demo {
                self.demo_home();
            }
            return;
        };
        let ask = HomeAsk {
            emails: self.dash.settings.emails.clone(),
            since: xtstack_core::dates::iso(self.day_start()),
            deep: due == Due::Deep,
            prs_only: false,
            include_closed: false,
            marks: self.dash.marks.clone(),
            changed,
            before: self.dash.data.clone().map(Box::new),
        };
        self.dash.asked = Some(due);
        loader(ask);
    }

    pub fn demo_home(&mut self) {
        let (old, new) = demo::home(self);
        let lens = self.lens();
        let first = look(
            &old,
            &Marks::default(),
            &Lens {
                now: lens.now - 3_600_000,
                ..lens.clone()
            },
        );
        self.dash.marks = first.marks;
        self.dash.since = Some(clock_at(lens.now - 48 * 60_000));
        self.take_home(new);
    }

    pub fn receive_home(&mut self, result: Result<HomeLoad, String>) {
        let Some(due) = self.dash.asked.take() else {
            return;
        };
        let now = self.now();
        let load = match result {
            Ok(load) => load,
            Err(error) => {
                self.dash.pace.done(due, now, None);
                self.dash.error = Some(error);
                return;
            }
        };
        self.dash.pace.done(due, now, load.retry_after);
        let failed: Vec<&String> = load
            .data
            .sources
            .iter()
            .filter_map(|s| {
                if let SourceState::Failed(error) = &s.state {
                    Some(error)
                } else {
                    None
                }
            })
            .collect();
        if !failed.is_empty() && failed.len() == load.data.sources.len() {
            self.dash.error = Some(failed[0].clone());
            if self.dash.data.is_some() {
                return;
            }
        }
        self.take_home(load.data);
    }

    fn take_home(&mut self, data: HomeData) {
        self.library.learn(data.prs.iter().flat_map(|watch| {
            watch
                .reviewers
                .iter()
                .map(|reviewer| reviewer.person.clone())
                .chain(watch.threads.iter().flatten().flat_map(|thread| {
                    thread.comments.iter().map(|comment| comment.author.clone())
                }))
        }));
        let seen = look(&data, &self.dash.marks, &self.lens());
        if !data
            .sources
            .iter()
            .all(|s| matches!(s.state, SourceState::Failed(_)))
            || data.sources.is_empty()
        {
            self.dash.error = None;
        }
        self.dash.at = Some(self.clock());
        self.dash.marks = seen.marks;
        self.dash.view = seen.view;
        self.dash.data = Some(data);
        self.take_events(seen.events);
        self.keep(Keep::Marks(self.dash.marks.clone()));
        if let (Some(data), Some(at), true) =
            (&self.dash.data, &self.dash.at, self.dash.keeper.is_some())
        {
            self.keep(Keep::Home(Box::new(data.clone()), at.clone()));
        }
        self.settle_row();
        self.relook_prs();
        self.need_avatars();
    }

    pub(super) fn relook(&mut self) {
        if let Some(data) = &self.dash.data {
            self.dash.view = view(data, &self.dash.marks, &self.lens());
            self.settle_row();
        }
    }

    fn settle_row(&mut self) {
        let ids: Vec<String> = self.home_rows().iter().map(|r| row_id(r)).collect();
        if self.dash.chosen.as_ref().is_none_or(|c| !ids.contains(c)) {
            self.dash.chosen = ids.first().cloned();
        }
    }

    pub fn shown_in(&self, kind: GroupKind) -> usize {
        if self.dash.opened.contains(&(kind as u8)) {
            usize::MAX
        } else {
            kind.limit()
        }
    }

    pub fn home_rows(&self) -> Vec<&HomeRow> {
        self.dash
            .view
            .groups
            .iter()
            .flat_map(|g| g.rows.iter().take(self.shown_in(g.kind)))
            .collect()
    }

    pub fn chosen_row(&self) -> Option<&HomeRow> {
        let chosen = self.dash.chosen.as_ref()?;
        self.home_rows().into_iter().find(|r| row_id(r) == *chosen)
    }

    pub(super) fn visit_home(&mut self) {
        if self.dash.data.is_none() && self.mode == Mode::Demo {
            self.demo_home();
        }
        self.relook();
    }

    pub(super) fn leave_home(&mut self) {
        let now = self.now();
        self.dash.marks.visited = Some(xtstack_core::dates::iso(now));
        self.dash.since = Some(self.clock());
        self.keep(Keep::Marks(self.dash.marks.clone()));
    }

    pub(super) fn saw_pr(&mut self) {
        let Some(key) = self.open_pr.as_ref().map(PullRequest::key) else {
            return;
        };
        self.read_told(&Subject::Pr(key.clone()));
        if let Some(data) = &self.dash.data {
            self.dash.marks.opened_pr(data, &key);
            self.keep(Keep::Marks(self.dash.marks.clone()));
            self.relook();
        }
    }

    pub(super) fn acted_on_pr(&mut self) {
        let now = self.now();
        if let Some(key) = self.open_pr.as_ref().map(PullRequest::key) {
            self.dash.marks.acted_on_pr(&key, now);
            self.saw_pr();
        }
    }

    pub(super) fn saw_item(&mut self, index: usize) {
        let (org, id) = (self.items[index].org.clone(), self.items[index].id);
        self.read_told(&Subject::Item(self.items[index].reference()));
        if let Some(data) = &self.dash.data {
            self.dash.marks.opened_item(data, &org, id);
            self.keep(Keep::Marks(self.dash.marks.clone()));
            self.relook();
        }
    }

    pub fn choose_row(&mut self, id: &str) {
        self.dash.chosen = Some(id.to_owned());
    }

    pub fn open_row(&mut self, id: &str, tx: &mut Tx) {
        self.choose_row(id);
        let Some(row) = self.chosen_row().cloned() else {
            return;
        };
        if self.screen == Screen::Home {
            self.leave_home();
        }
        match &row.target {
            Subject::Pr(key) => {
                let thread = match &row.reason {
                    Reason::Comments { thread, .. } | Reason::AuthorAnswered { thread } => *thread,
                    _ => None,
                };
                self.open_watched(key, thread, PrPage::Overview, tx);
            }
            Subject::Item(item) => {
                self.open_reference(item, tx);
                self.from_home = true;
                match &row.reason {
                    Reason::StillOpen { .. } if self.can_write() => self.open_menu = Some("state"),
                    Reason::Gaps(gaps) if self.can_write() => {
                        use xtstack_core::home::Gap;
                        let field = match gaps.first() {
                            Some(Gap::Remaining) => "edit-remaining",
                            Some(Gap::Estimate) => "edit-estimate",
                            Some(Gap::Start) => "edit-start",
                            _ => "edit-finish",
                        };
                        tx.focus_when_shown(field, true);
                    }
                    Reason::ItemComments { .. } => tx.scroll_into_view("item-comments"),
                    _ => {}
                }
            }
        }
    }

    pub fn open_home_pr(&mut self, key: &PrKey, thread: Option<u32>, page: PrPage, tx: &mut Tx) {
        self.leave_home();
        self.open_watched(key, thread, page, tx);
    }

    pub fn open_home_item(&mut self, item: &xtstack_core::model::ItemRef, tx: &mut Tx) {
        self.leave_home();
        self.open_reference(item, tx);
        self.from_home = true;
    }

    pub fn open_watched(&mut self, key: &PrKey, thread: Option<u32>, page: PrPage, tx: &mut Tx) {
        let known = self.known_pr(&key.place.org, key.id);
        let index = match known {
            Some(index) => index,
            None => {
                let Some(pr) = self
                    .dash
                    .data
                    .as_ref()
                    .and_then(|d| {
                        d.prs.iter().find(|p| {
                            p.pr.id == key.id && p.pr.org.eq_ignore_ascii_case(&key.place.org)
                        })
                    })
                    .map(|p| p.pr.clone())
                else {
                    return;
                };
                self.adopt_pr(pr)
            }
        };
        let at = self.pr_key(index);
        self.open_pr_key(&at);
        self.from_home = self.screen == Screen::Review;
        self.pulls.page = page;
        self.dash.thread_due = thread;
        self.focus_screen(tx);
    }

    pub(super) fn adopt_pr(&mut self, pr: PullRequest) -> usize {
        let same = |p: &PullRequest| {
            p.id == pr.id
                && p.org.eq_ignore_ascii_case(&pr.org)
                && p.repo.eq_ignore_ascii_case(&pr.repo)
        };
        if let Some(at) = self.prs.iter().position(same) {
            return at;
        }
        self.guests.retain(|p| !same(p));
        self.guests.push(pr.clone());
        self.prs.push(pr);
        self.refilter_prs();
        self.prs.len() - 1
    }

    pub fn hide_row(&mut self) {
        let Some(row) = self.chosen_row().cloned() else {
            return;
        };
        let ids: Vec<String> = self.home_rows().iter().map(|r| row_id(r)).collect();
        let at = ids
            .iter()
            .position(|id| *id == row_id(&row))
            .unwrap_or_default();
        self.dash.marks.hide(&row);
        self.keep(Keep::Marks(self.dash.marks.clone()));
        self.relook();
        let left: Vec<String> = self.home_rows().iter().map(|r| row_id(r)).collect();
        self.dash.chosen = left.get(at).or(left.last()).cloned();
        self.notice = Some(format!(
            "Hidden: {}. It comes back when it changes.",
            row.name
        ));
    }

    fn step_row(&mut self, by: isize, tx: &mut Tx) {
        let ids: Vec<String> = self.home_rows().iter().map(|r| row_id(r)).collect();
        let at = self
            .dash
            .chosen
            .as_ref()
            .and_then(|c| ids.iter().position(|id| id == c))
            .unwrap_or_default() as isize;
        if let Some(id) = ids.get((at + by).clamp(0, ids.len().saturating_sub(1) as isize) as usize)
        {
            self.dash.chosen = Some(id.clone());
            tx.focus(format!("row-{id}"), tx.by_keys());
            tx.scroll_into_view(format!("row-{id}"));
        }
    }

    pub fn step_group(&mut self, forward: bool, tx: &mut Tx) -> bool {
        let firsts: Vec<String> = self
            .dash
            .view
            .groups
            .iter()
            .filter_map(|g| g.rows.first().map(row_id))
            .collect();
        let at = self.dash.chosen.as_ref().and_then(|c| {
            self.dash
                .view
                .groups
                .iter()
                .filter(|g| !g.rows.is_empty())
                .position(|g| g.rows.iter().any(|r| row_id(r) == *c))
        });
        let next = match (at, forward) {
            (Some(at), true) => at + 1,
            (Some(0), false) => return false,
            (Some(at), false) => at - 1,
            (None, _) => 0,
        };
        let Some(id) = firsts.get(next) else {
            return false;
        };
        self.dash.chosen = Some(id.clone());
        tx.focus(format!("row-{id}"), tx.by_keys());
        tx.scroll_into_view(format!("row-{id}"));
        true
    }

    pub fn jump_group(&mut self, kind: GroupKind, tx: &mut Tx) {
        if let Some(id) = self
            .dash
            .view
            .groups
            .iter()
            .find(|g| g.kind == kind)
            .and_then(|g| g.rows.first())
            .map(row_id)
        {
            self.dash.chosen = Some(id.clone());
            tx.focus(format!("row-{id}"), tx.by_keys());
            tx.scroll_into_view(format!("row-{id}"));
        }
    }

    pub fn jump_row(&mut self, id: &str, tx: &mut Tx) {
        if !self.home_rows().iter().any(|r| row_id(r) == id)
            && let Some(kind) = self
                .dash
                .view
                .groups
                .iter()
                .find(|g| g.rows.iter().any(|r| row_id(r) == id))
                .map(|g| g.kind)
        {
            self.dash.opened.insert(kind as u8);
        }
        self.dash.chosen = Some(id.to_owned());
        // Reachable from a pointer click on the Home glance strip and from the keyboard; only
        // the keyboard should light the row.
        tx.focus(format!("row-{id}"), tx.by_keys());
        tx.scroll_into_view(format!("row-{id}"));
    }

    pub fn toggle_group(&mut self, kind: GroupKind) {
        let bit = kind as u8;
        if !self.dash.opened.remove(&bit) {
            self.dash.opened.insert(bit);
        }
        self.settle_row();
    }

    pub(super) fn focus_home(&mut self, tx: &mut Tx) {
        self.settle_row();
        if let Some(id) = &self.dash.chosen {
            tx.focus(format!("row-{id}"), tx.by_keys());
        }
    }

    pub fn browse_row(&mut self, tx: &mut Tx) {
        let Some(url) = self.chosen_row().map(|r| r.url.clone()) else {
            return;
        };
        crate::item::browse(self, tx, &url);
    }

    pub fn tab_group(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        ev.key == Key::Tab
            && !(ev.mods.cmd || ev.mods.alt || ev.mods.ctrl)
            && self.step_group(!ev.mods.shift, tx)
    }

    pub(super) fn on_home_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if ev.mods.cmd || ev.mods.alt || ev.mods.ctrl || tx.text_focused() {
            return false;
        }
        match &ev.key {
            Key::Down => self.step_row(1, tx),
            Key::Up => self.step_row(-1, tx),
            Key::Enter => {
                let Some(id) = self
                    .dash
                    .chosen
                    .clone()
                    .filter(|id| tx.focus_within(&format!("row-{id}")))
                else {
                    return false;
                };
                self.open_row(&id, tx);
            }
            Key::Text(t) if t == "x" => self.hide_row(),
            Key::Text(t) if t == "o" => self.browse_row(tx),
            _ => return false,
        }
        true
    }

    pub(super) fn read_quietly(&mut self) {
        if let Some(read) = self.refresher.clone() {
            self.refreshing = true;
            read();
        }
    }

    pub(super) fn tick_home(&mut self, tx: &mut Tx) {
        if let Some(id) = self
            .dash
            .thread_due
            .filter(|_| self.detail.is_some() && !self.pr_loading)
        {
            self.dash.thread_due = None;
            self.show_thread(id, tx);
        }
        if self.dash.loader.is_none()
            || !self.keyring.loaded
            || self.keyring.book.holders.is_empty()
            || self.dash.asked.is_some()
        {
            return;
        }
        let now = self.now();
        match self.dash.pace.due(now) {
            Some(_) if self.is_slowed() => tx.wake_after(Duration::from_secs(1)),
            Some(due) => {
                self.ask_home(due);
                if due == Due::Deep
                    && !self.refreshing
                    && !self.loading
                    && !self.has_dialog()
                    && !self.is_sending()
                    && self.screen != Screen::Review
                {
                    self.read_quietly();
                }
            }
            None => tx.wake_after(Duration::from_millis(
                (self.dash.pace.next() - now).max(500) as u64,
            )),
        }
    }

    pub(super) fn tick_widths(&mut self, now: f64, tx: &mut Tx) {
        if self.dash.keeper.is_none() || self.widths.save() == self.dash.settings.widths {
            self.dash.moved = None;
            return;
        }
        let since = *self.dash.moved.get_or_insert(now);
        if now - since >= 1.0 {
            self.dash.moved = None;
            self.keep_settings();
        } else {
            tx.wake_after(Duration::from_secs_f64(1.0 - (now - since)));
        }
    }

    pub(super) fn keep_settings(&mut self) {
        self.dash.settings.widths = self.widths.save();
        self.keep(Keep::Settings(self.dash.settings.clone()));
    }
}

fn clock_at(millis: i64) -> String {
    super::clock_of(millis)
}
