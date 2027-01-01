use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rune::{TextEdit, Tx};
use xtstack_core::connectors::provider::Provider;
use xtstack_core::data::read_dispatch::{Reply, Request};
use xtstack_core::data::write_errors::WriteError;
use xtstack_core::dates::Day;
use xtstack_core::model::{Account, Fault, ItemDetail, ItemForm, ItemRef, Person, PrDetail, PullRequest, Snapshot, Thread, Vote, WorkItem};
use xtstack_core::storage::saved_settings::FontPrefs;
use xtstack_kit::base::diff::DiffState;
use xtstack_kit::base::{ComboboxState, FileNode, FileTree, TableState, TreeModel};

use crate::demo;
use crate::demo::components_state::Showcase;
use crate::demo::demo_home;
use crate::shell::project_scope_state::project_choices;
use crate::work_items::work_list_state::haystack;

use crate::accounts::accounts_state::Keyring;
pub use crate::accounts::accounts_state::{Goal, Sender, Step};
pub use crate::data::live_pulse_state::Live;
use crate::data::pictures_state::Shots;
use crate::data::read_queue_state::Library;
pub use crate::data::read_queue_state::at;
use crate::data::saved_drafts_state::Shelved;
pub use crate::data::write_queue_state::Act;
use crate::data::write_queue_state::{Outbox, Plan};
use crate::home::home_state::Dash;
pub use crate::home::home_state::{Keep, Notifier, Stored, group_name, keep, row_id};
pub use crate::pull_requests::pr_filter_state::{Tab, is_open, pr_has_status};
use crate::pull_requests::pr_page_state::Pulls;
pub use crate::pull_requests::pr_page_state::{Merge, PrPage};
use crate::pull_requests::pr_review_state::{Compose, DraftComment, FileMark, ParkedReview};
pub use crate::pull_requests::pr_review_state::{Submit, Target};
use crate::query::query_state::Queries;
pub use crate::query::query_state::Saver;
use crate::runs::runs_state::Runs;
pub use crate::settings::app_update_state::{InstallState, UpdateState};
use crate::settings::app_update_state::{UpdateDownloader, UpdateLoader, UpdateRestarter};
use crate::settings::settings_state::SettingsForm;
pub use crate::settings::settings_state::TableTab;
pub use crate::shell::command_palette_state::{Command, Palette};
use crate::shell::gui_commands::Agent;
pub use crate::shell::notifications_state::BELL;
pub use crate::shell::project_scope_state::ALL_PROJECTS;
use crate::shell::project_scope_state::ProjectChoice;
use crate::shell::project_tabs_state::ProjectTabs;
pub use crate::shell::read_errors_state::Known;
pub use crate::shell::split_panes_state::Pane;
use crate::shell::split_panes_state::Widths;
pub use crate::shell::urls::{item_url, parse_target, pr_url};
use crate::sprint::sprint_state::Board;
use crate::work_items::bulk_edit_state::Many;
pub use crate::work_items::bulk_edit_state::Split;
pub use crate::work_items::create_item_state::CREATE_TITLE;
use crate::work_items::create_item_state::NewItem;
pub use crate::work_items::field_picker_state::Slot;
pub use crate::work_items::item_comments_state::Talk;
pub use crate::work_items::item_draft_state::{Change, Draft, put};
use crate::work_items::item_links_state::Linker;
pub use crate::work_items::item_open_state::Pad;
use crate::work_items::item_save_state::{DeleteDialog, WriteReview};
use crate::work_items::work_filter_state::WorkFilter;
pub use crate::work_items::work_list_state::{Facet, Row};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Demo,
    Live,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Home,
    Work,
    Item,
    Sprint,
    Query,
    PrList,
    PrReview,
    Accounts,
    Board,
    Repos,
    Runs,
    /// Every component of the UI package. Only the demo has it.
    Components,
}

pub type DetailLoader = Arc<dyn Fn(PullRequest) + Send + Sync>;
pub type ItemLoader = Arc<dyn Fn(ItemRef) + Send + Sync>;
pub type Refresher = Arc<dyn Fn() + Send + Sync>;
pub type Freshen = Arc<dyn Fn() + Send + Sync>;
pub type Asker = Arc<dyn Fn(u32, Request) + Send + Sync>;

pub struct App {
    pub mode: Mode,
    pub theme: Option<bool>,
    pub was_dark: bool,
    pub(crate) font_applied: Option<FontPrefs>,
    pub font_picks: [ComboboxState; 2],
    pub screen: Screen,
    pub loading: bool,
    pub accounts: Vec<Account>,
    pub projects: Vec<ProjectChoice>,
    pub project: Option<usize>,
    pub switcher: ComboboxState,
    pub items: Vec<WorkItem>,
    pub(crate) places: HashMap<String, usize>,
    pub today: Day,
    pub listed: usize,
    pub in_scope: usize,
    pub errors: Vec<String>,
    pub faults: Vec<Fault>,
    pub health: Known,
    pub show_errors: bool,
    pub(crate) haystack: Vec<String>,
    pub visible: Vec<usize>,
    pub table: TableState,
    pub sort: Option<(String, bool)>,
    pub search: TextEdit,
    pub filters: BTreeMap<Facet, BTreeSet<String>>,
    pub missing_plan: bool,
    pub in_plan_gap: usize,
    pub open_menu: Option<&'static str>,
    pub home: Screen,
    pub selected: Option<String>,
    pub draft: Option<Draft>,
    pub parked: HashMap<String, Draft>,
    pub origin: Option<(String, usize)>,
    pub trail: Vec<String>,
    pub(crate) item_open: bool,
    pub details: HashMap<String, ItemDetail>,
    pub item_loading: BTreeSet<String>,
    pub item_errors: HashMap<String, String>,
    pub item_loader: Option<ItemLoader>,
    pub server: HashMap<String, WorkItem>,
    pub deleted: BTreeSet<String>,
    pub widths: Widths,
    pub window: f32,
    pub board: Board,
    pub queries: Queries,
    pub work_filter: WorkFilter,
    pub asker: Option<Asker>,
    pub(crate) ticket: u32,
    pub review: Option<WriteReview>,
    pub delete: Option<DeleteDialog>,
    pub create: Option<NewItem>,
    pub creations: HashMap<String, NewItem>,
    pub notice: Option<String>,
    pub skew: Duration,
    pub prs: Vec<PullRequest>,
    pub tab: Tab,
    pub pr_repos: BTreeSet<String>,
    pub pr_creators: BTreeSet<String>,
    pub pr_contributors: BTreeSet<String>,
    pub pr_statuses: BTreeSet<String>,
    pub pr_repo_pick: ComboboxState,
    pub pr_creator_pick: ComboboxState,
    pub pr_contributor_pick: ComboboxState,
    pub pr_visible: Vec<usize>,
    pub pr_table: TableState,
    pub pr_sort: Option<(String, bool)>,
    pub open_pr: Option<PullRequest>,
    pub pr_loading: bool,
    pub pr_error: Option<String>,
    pub detail: Option<PrDetail>,
    pub diff: DiffState,
    pub tree: TreeModel<FileNode<FileMark>>,
    pub threads: Vec<Thread>,
    pub compose: Option<Compose>,
    pub drafts: Vec<DraftComment>,
    pub(crate) next_draft: u32,
    pub vote: Vote,
    pub reviewed: BTreeSet<usize>,
    pub submit: Option<Submit>,
    pub pushed: Vec<usize>,
    pub since: Vec<usize>,
    pub read_upto: u32,
    pub loader: Option<DetailLoader>,
    pub reviews: HashMap<String, ParkedReview>,
    pub(crate) compose_path: Option<String>,
    pub(crate) waiting_read: BTreeSet<String>,
    pub(crate) waiting_pushed: BTreeSet<String>,
    pub unread_only: bool,
    pub open_thread: Option<u32>,
    pub status_for: Option<u32>,
    pub(crate) thread_at: Option<u32>,
    pub submitted: Option<String>,
    pub queue: Vec<String>,
    pub pr_search: TextEdit,
    pub pr_missing: Vec<String>,
    pub(crate) contributors_failed: BTreeSet<String>,
    pub only_edited: bool,
    pub show_keys: bool,
    pub leaving: bool,
    pub recent: Vec<String>,
    pub refresher: Option<Refresher>,
    /// Drops what the connection kept. A manual sync calls it before it reads.
    pub freshen: Option<Freshen>,
    /// Drops replies that are kept, before a read that the user asks for.
    pub fresh: Option<Refresher>,
    pub refreshing: bool,
    pub live: Live,
    /// Pull requests that were open in this session, to show at once when they open again.
    pub(crate) kept_details: Vec<(String, PrDetail)>,
    pub synced: Option<String>,
    notice_shown: Option<(String, f64)>,
    pub(crate) writing_in: Option<&'static str>,
    pub keyring: Keyring,
    pub out: Outbox,
    pub plan: Option<Plan>,
    pub library: Library,
    pub forms: HashMap<String, ItemForm>,
    pub focus_due: bool,
    pub linking: Option<(Pad, TextEdit)>,
    pub pulls: Pulls,
    pub(crate) tried: HashMap<u32, (String, WriteError)>,
    pub(crate) submit_opened: Instant,
    pub dash: Dash,
    pub palette: Option<Palette>,
    pub settings: Option<SettingsForm>,
    pub update: UpdateState,
    pub update_loader: Option<UpdateLoader>,
    pub update_downloader: Option<UpdateDownloader>,
    pub update_restarter: Option<UpdateRestarter>,
    pub install: InstallState,
    pub update_open_error: Option<String>,
    pub update_restart_error: Option<String>,
    pub shelved: Shelved,
    pub comments: HashMap<String, Talk>,
    pub guests: Vec<PullRequest>,
    pub stale_at: Option<String>,
    pub from_home: bool,
    /// Where Back goes from an item or a pull request that Home or the board opened.
    pub base: Screen,
    /// The view of the board canvas.
    pub zoom: xtstack_kit::base::ZoomPan,
    /// The pull request that gets an approval when its changes are here.
    pub(crate) approve_due: Option<String>,
    pub choosers: BTreeMap<Slot, ComboboxState>,
    pub(crate) choosing: Option<Slot>,
    pub marked: BTreeSet<String>,
    /// The pull requests with a checked box.
    pub pr_marked: BTreeSet<String>,
    pub many: Option<Many>,
    pub split: Option<Split>,
    pub splits: HashMap<String, Split>,
    pub linker: Option<Linker>,
    pub shots: Shots,
    pub agent: Agent,
    pub runs: Runs,
    pub tabs: ProjectTabs,
    /// What the Components screen of the demo keeps.
    pub showcase: Showcase,
}

pub fn key_of(org: &str, id: u32) -> String {
    format!("{}/{id}", org.to_lowercase())
}

fn local_today() -> Day {
    xtstack_core::dates::day_at(xtstack_core::dates::now())
}

pub(crate) fn clock_of(at: i64) -> String {
    let local = rune::LocalTime::at(at as _);
    format!("{:02}:{:02}", local.hour, local.minute)
}

pub(crate) fn local_clock() -> String {
    clock_of(xtstack_core::dates::now())
}

pub fn plan_gaps(item: &WorkItem) -> Vec<&'static str> {
    // A service without these fields has no gap in them.
    if !Provider::of(&item.org).abilities().plan {
        return Vec::new();
    }
    [
        ("Remaining", item.remaining_work.is_none()),
        ("Estimate", item.original_estimate.is_none()),
        ("Start", item.start_date.is_none()),
        ("Finish", item.finish_date.is_none()),
    ]
    .into_iter()
    .filter_map(|(name, gap)| gap.then_some(name))
    .collect()
}

pub fn missing_plan(item: &WorkItem) -> bool {
    !plan_gaps(item).is_empty()
}

pub fn vote_label(vote: Vote) -> &'static str {
    match vote {
        Vote::Approved => "Approve",
        Vote::ApprovedWithSuggestions => "Approve with suggestions",
        Vote::NoVote => "No vote",
        Vote::Waiting => "Waiting for author",
        Vote::Rejected => "Reject",
    }
}

pub fn short_time(iso: &str) -> String {
    let months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let Some(time) = xtstack_core::dates::local(iso) else {
        return iso.to_owned();
    };
    let Some(month) = months.get(time.month.saturating_sub(1) as usize) else {
        return iso.to_owned();
    };
    match iso.get(11..) {
        Some(_) => format!("{:02} {month} {:02}:{:02}", time.day, time.hour, time.minute),
        None => format!("{:02} {month}", time.day),
    }
}

impl App {
    pub fn empty(mode: Mode) -> App {
        App {
            mode,
            theme: None,
            was_dark: true,
            font_applied: None,
            font_picks: Default::default(),
            screen: if mode == Mode::Live { Screen::Home } else { Screen::Work },
            loading: mode == Mode::Live,
            accounts: Vec::new(),
            projects: Vec::new(),
            project: None,
            switcher: ComboboxState::default(),
            items: Vec::new(),
            places: HashMap::new(),
            today: if mode == Mode::Demo { demo::today() } else { local_today() },
            listed: 0,
            in_scope: 0,
            errors: Vec::new(),
            faults: Vec::new(),
            health: Known::default(),
            show_errors: false,
            haystack: Vec::new(),
            visible: Vec::new(),
            table: TableState::new(),
            sort: None,
            search: TextEdit::new(""),
            filters: BTreeMap::new(),
            missing_plan: false,
            in_plan_gap: 0,
            open_menu: None,
            home: Screen::Work,
            selected: None,
            draft: None,
            parked: HashMap::new(),
            origin: None,
            trail: Vec::new(),
            item_open: false,
            details: HashMap::new(),
            item_loading: BTreeSet::new(),
            item_errors: HashMap::new(),
            item_loader: None,
            server: HashMap::new(),
            deleted: BTreeSet::new(),
            widths: Widths::default(),
            window: 1440.0,
            board: Board::default(),
            queries: Queries::default(),
            work_filter: WorkFilter::default(),
            asker: None,
            ticket: 0,
            review: None,
            delete: None,
            create: None,
            creations: HashMap::new(),
            notice: None,
            skew: Duration::ZERO,
            prs: Vec::new(),
            tab: Tab::Mine,
            pr_repos: BTreeSet::new(),
            pr_creators: BTreeSet::new(),
            pr_contributors: BTreeSet::new(),
            pr_statuses: BTreeSet::new(),
            pr_repo_pick: ComboboxState::default(),
            pr_creator_pick: ComboboxState::default(),
            pr_contributor_pick: ComboboxState::default(),
            pr_visible: Vec::new(),
            pr_table: TableState::new(),
            pr_sort: None,
            open_pr: None,
            pr_loading: false,
            pr_error: None,
            detail: None,
            diff: DiffState::new(Vec::new()),
            tree: FileTree::new().build(Vec::<(String, FileMark)>::new()),
            threads: Vec::new(),
            compose: None,
            drafts: Vec::new(),
            next_draft: 1,
            vote: Vote::NoVote,
            reviewed: BTreeSet::new(),
            submit: None,
            pushed: Vec::new(),
            since: Vec::new(),
            read_upto: 0,
            loader: None,
            reviews: HashMap::new(),
            compose_path: None,
            waiting_read: BTreeSet::new(),
            waiting_pushed: BTreeSet::new(),
            unread_only: false,
            open_thread: None,
            status_for: None,
            thread_at: None,
            submitted: None,
            queue: Vec::new(),
            pr_search: TextEdit::new(""),
            pr_missing: Vec::new(),
            contributors_failed: BTreeSet::new(),
            only_edited: false,
            show_keys: false,
            leaving: false,
            recent: Vec::new(),
            refresher: None,
            freshen: None,
            fresh: None,
            refreshing: false,
            live: Live::default(),
            kept_details: Vec::new(),
            synced: None,
            notice_shown: None,
            writing_in: None,
            keyring: Keyring::default(),
            out: Outbox::default(),
            plan: None,
            library: Library::default(),
            forms: HashMap::new(),
            focus_due: false,
            linking: None,
            pulls: Pulls::default(),
            tried: HashMap::new(),
            submit_opened: Instant::now(),
            dash: Dash::default(),
            palette: None,
            settings: None,
            update: UpdateState::Idle,
            update_loader: None,
            update_downloader: None,
            update_restarter: None,
            install: InstallState::Idle,
            update_open_error: None,
            update_restart_error: None,
            shelved: Shelved::default(),
            comments: HashMap::new(),
            guests: Vec::new(),
            stale_at: None,
            from_home: false,
            base: Screen::Home,
            zoom: xtstack_kit::base::ZoomPan::new(),
            approve_due: None,
            choosers: BTreeMap::new(),
            choosing: None,
            marked: BTreeSet::new(),
            pr_marked: BTreeSet::new(),
            many: None,
            split: None,
            splits: HashMap::new(),
            linker: None,
            shots: Shots::default(),
            agent: Agent::default(),
            runs: Runs::default(),
            tabs: ProjectTabs::default(),
            showcase: Showcase::default(),
        }
    }

    pub fn demo() -> App {
        let mut app = App::empty(Mode::Demo);
        app.receive(demo::snapshot());
        app.keyring.book = demo::book();
        app.keyring.loaded = true;
        app
    }

    pub fn refresh(&mut self) {
        if self.refreshing || self.loading {
            return;
        }
        self.want_fresh();
        match self.screen {
            Screen::Sprint => self.reload_board(),
            Screen::Query if self.queries.ran.is_some() => self.run_query(),
            Screen::Home => self.read_home(),
            _ => {}
        }
        match &self.refresher {
            Some(read) => {
                self.refreshing = true;
                read();
            }
            None => self.notice = Some("DEMO: the data is invented, so there is nothing new to read.".into()),
        }
    }

    /// The sync the user asks for: the lists, Home and the open item or pull request, all from the server.
    pub fn sync_now(&mut self) {
        if self.refreshing || self.loading {
            return;
        }
        if let Some(freshen) = &self.freshen {
            freshen();
        }
        match self.screen {
            Screen::Item => {
                if let Some(key) = self.selected.clone() {
                    self.reload_open_item(&key);
                }
            }
            Screen::PrReview if !self.pr_loading => {
                // The same comparison, up to the newest push. Drafts and read marks stay.
                match self.detail.as_ref().map(|d| d.from) {
                    Some(from) => self.compare(from, u32::MAX),
                    None => self.retry_pr(),
                }
                self.need_overview();
            }
            _ => {}
        }
        // `refresh` reads Home only when Home is on the screen.
        if self.screen != Screen::Home && self.dash.loader.is_some() {
            self.read_home();
        }
        self.refresh();
    }

    pub(crate) fn want_fresh(&self) {
        if let Some(forget) = &self.fresh {
            forget();
        }
    }

    /// The lists, before the threads of the pull requests are read. The rest comes with [`App::receive`],
    /// so the refresh still runs and nothing is saved yet.
    pub fn receive_early(&mut self, mut snapshot: Snapshot) {
        let known: HashMap<String, &PullRequest> = self.prs.iter().map(|pr| (format!("{}/{}/{}", pr.org, pr.repo, pr.id), pr)).collect();
        for pr in snapshot.pull_requests.iter_mut().filter(|pr| !pr.threads_loaded) {
            let Some(old) = known.get(&format!("{}/{}/{}", pr.org, pr.repo, pr.id)).filter(|old| old.threads_loaded) else { continue };
            (pr.open_threads, pr.threads_loaded) = (old.open_threads, true);
            if xtstack_core::dates::millis(&old.updated) > xtstack_core::dates::millis(&pr.updated) {
                pr.updated.clone_from(&old.updated);
            }
        }
        let keeper = self.dash.keeper.take();
        self.receive(snapshot);
        self.dash.keeper = keeper;
        self.refreshing = true;
    }

    pub fn receive(&mut self, snapshot: Snapshot) {
        self.refreshing = false;
        self.work_filter.reset_results();
        self.tabs.drop_results();
        self.learn_health(&snapshot);
        if snapshot.work_items.is_empty()
            && snapshot.pull_requests.is_empty()
            && !snapshot.errors.is_empty()
            && self.items.iter().any(|i| self.has_account_on(&i.org, &i.account))
        {
            self.errors = snapshot.errors;
            self.notice = Some("The refresh failed. The old list is still here.".into());
            self.reread_if_changed();
            return;
        }
        let at = if self.mode == Mode::Demo { clock_of(demo_home::now()) } else { local_clock() };
        if self.dash.keeper.is_some() {
            self.keep(Keep::Snapshot(Box::new(snapshot.clone()), at.clone()));
        }
        self.stamp_reads(&snapshot, &at);
        self.synced = Some(at);
        self.stale_at = None;
        let edited = self.edited_keys();
        let waited = self.waits_for_project();
        self.loading = false;
        self.accounts = snapshot.accounts;
        self.take_items(snapshot.work_items, &edited);
        self.errors = snapshot.errors;
        let old_contributors: HashMap<String, (String, u32, String)> = self
            .prs
            .iter()
            .filter(|pr| pr.contributors_loaded)
            .map(|pr| {
                (
                    format!("{}/{}/{}", pr.org, pr.repo, pr.id),
                    (pr.main_contributor.clone(), pr.main_contributor_commits, pr.updated.clone()),
                )
            })
            .collect();
        self.contributors_failed.clear();
        self.prs = snapshot.pull_requests;
        for pr in &mut self.prs {
            if pr.contributors_loaded {
                continue;
            }
            if let Some((name, count, updated)) = old_contributors.get(&format!("{}/{}/{}", pr.org, pr.repo, pr.id))
                && (updated.is_empty() || *updated == pr.updated)
            {
                pr.main_contributor.clone_from(name);
                pr.main_contributor_commits = *count;
                pr.contributors_loaded = true;
            }
        }
        let listed = &self.prs;
        self.guests.retain(|g| !listed.iter().any(|p| p.id == g.id && p.org.eq_ignore_ascii_case(&g.org)));
        self.prs.extend(self.guests.iter().cloned());
        self.keep_pr_filters();
        if let Some(open) = &mut self.open_pr
            && let Some(fresh) = self.prs.iter().find(|p| p.id == open.id && p.org == open.org && p.repo == open.repo)
        {
            if self.vote == open.my_vote.unwrap_or(Vote::NoVote) {
                self.vote = fresh.my_vote.unwrap_or(Vote::NoVote);
            }
            *open = fresh.clone();
        }
        self.sync_contributors();
        let me = self
            .accounts
            .iter()
            .map(|a| Person { id: String::new(), name: a.display_name.clone(), unique: a.sign_in_name.clone() })
            .collect::<Vec<_>>();
        self.library.learn(me);
        self.projects = project_choices(&snapshot.projects, &self.items, &self.prs);
        self.project = self.project_at(self.tabs.active());
        self.show_taken_items();
        self.refilter_prs();
        self.place_kept();
        self.relook();
        self.reread_if_changed();
        if waited && self.project.is_some() {
            self.enter_project();
        }
        if self.screen != Screen::Home {
            self.need_avatars();
        }
    }

    /// Puts new work item lists in place of the old ones. An item that an edit or a screen needs stays.
    pub(crate) fn take_items(&mut self, items: Vec<WorkItem>, edited: &BTreeSet<String>) {
        let old = std::mem::replace(&mut self.items, items);
        self.listed = self.items.len();
        self.places = self.items.iter().enumerate().map(|(i, item)| (key_of(&item.org, item.id), i)).collect();
        for item in old {
            let key = key_of(&item.org, item.id);
            match self.places.get(&key) {
                None if !edited.contains(&key) && !self.has_account_on(&item.org, &item.account) => {
                    self.details.remove(&key);
                }
                None => {
                    self.places.insert(key, self.items.len());
                    self.items.push(item);
                }
                Some(&at) if edited.contains(&key) && self.items[at].rev != item.rev => {
                    let read = std::mem::replace(&mut self.items[at], item);
                    self.keep_server(key, read);
                }
                // This list was read before a change that already shows.
                Some(&at) if self.items[at].rev < item.rev => self.items[at] = item,
                Some(_) => {}
            }
        }
        if let Some(index) = self.selected_index()
            && self.selected.as_ref().is_some_and(|key| !edited.contains(key))
        {
            self.draft = Some(Draft::new(&self.items[index]));
        }
    }

    pub(crate) fn show_taken_items(&mut self) {
        self.haystack = self.items.iter().map(haystack).collect();
        self.refilter();
        self.rebuild_board();
        self.rebuild_results();
        if self.selected.is_some() && self.selected_index().is_none() {
            self.draft = None;
            self.deselect();
        }
    }

    /// The version of the server beside an edit that is not saved. An older one never takes its place.
    fn keep_server(&mut self, key: String, item: WorkItem) {
        let base = self.index_of(&key).map_or(0, |at| self.items[at].rev);
        if item.rev > base && self.server.get(&key).is_none_or(|old| old.rev <= item.rev) {
            self.server.insert(key, item);
        }
    }

    pub fn adopt(&mut self, item: WorkItem) -> String {
        let key = key_of(&item.org, item.id);
        match self.places.get(&key).copied() {
            Some(at) if self.is_edited(&key) => {
                if self.items[at].rev != item.rev {
                    self.keep_server(key.clone(), item);
                }
            }
            // A reply from before a change that already shows.
            Some(at) if item.rev < self.items[at].rev => {}
            Some(at) => {
                self.haystack[at] = haystack(&item);
                if self.selected.as_ref() == Some(&key) {
                    self.draft = Some(Draft::new(&item));
                }
                self.items[at] = item;
            }
            None => {
                self.places.insert(key.clone(), self.items.len());
                self.haystack.push(haystack(&item));
                self.items.push(item);
            }
        }
        key
    }

    pub(crate) fn ask(&mut self, request: Request) -> u32 {
        self.ticket += 1;
        let ticket = self.ticket;
        if let Some(ask) = &self.asker {
            ask(ticket, request);
        }
        ticket
    }

    pub fn answer(&mut self, ticket: u32, reply: Result<Reply, String>) {
        if self.board.waits_for(ticket) {
            self.receive_board(reply);
        } else if self.work_filter.wait == Some(ticket) {
            self.receive_work_filter(reply);
        } else {
            self.receive_query(ticket, reply);
        }
    }

    pub fn index_of(&self, key: &str) -> Option<usize> {
        self.places.get(key).copied()
    }

    pub fn selected_index(&self) -> Option<usize> {
        self.index_of(self.selected.as_ref()?)
    }

    pub fn is_edited(&self, key: &str) -> bool {
        if self.selected.as_deref() == Some(key) { !self.pending().is_empty() } else { self.parked.contains_key(key) }
    }

    pub fn edited_keys(&self) -> BTreeSet<String> {
        let mut keys: BTreeSet<String> = self.parked.keys().cloned().collect();
        if let Some(key) = &self.selected
            && !self.pending().is_empty()
        {
            keys.insert(key.clone());
        }
        keys
    }

    pub fn draft_of(&self, key: &str) -> Option<&Draft> {
        if self.selected.as_deref() == Some(key) { self.draft.as_ref() } else { self.parked.get(key) }
    }

    pub fn shown_state(&self, index: usize) -> &str {
        self.draft_of(&self.item_key(index)).map_or(self.items[index].state.as_str(), |d| d.state.as_str())
    }

    pub fn is_me(&self, name: &str) -> bool {
        !name.is_empty() && self.accounts.iter().any(|a| a.display_name == name || a.sign_in_name.eq_ignore_ascii_case(name))
    }

    pub fn can_write(&self) -> bool {
        self.mode == Mode::Demo || self.sends()
    }

    /// True when the selected item is open on the item screen but its detail read
    /// has not succeeded (loading or an error): its list row must not act like a
    /// readable, editable item.
    pub fn current_item_unready(&self) -> bool {
        self.screen == Screen::Item
            && self.selected.as_ref().is_some_and(|key| !self.details.contains_key(key) || self.item_errors.contains_key(key))
    }

    pub fn item_key(&self, index: usize) -> String {
        let item = &self.items[index];
        key_of(&item.org, item.id)
    }

    pub fn known_pr(&self, org: &str, id: u32) -> Option<usize> {
        self.prs.iter().position(|p| p.id == id && p.org.eq_ignore_ascii_case(org))
    }

    pub fn tick(&mut self, now: f64, tx: &mut Tx) -> bool {
        self.sync_runtime_font(tx);
        self.tick_choosers();
        self.tick_pr_contributors();
        self.tick_work_people();
        self.tick_shots(tx);
        self.tick_tabs(tx);
        self.tick_home(tx);
        self.tick_live(tx);
        self.tick_agent(tx);
        self.tick_runs(tx);
        self.tick_drafts(now, tx);
        self.tick_widths(now, tx);
        self.tick_notice(now, tx)
    }

    fn tick_notice(&mut self, now: f64, tx: &mut Tx) -> bool {
        let stay = if self.notice_act().is_some() { 20.0 } else { 8.0 };
        let Some(notice) = &self.notice else {
            self.notice_shown = None;
            return false;
        };
        let since = match &self.notice_shown {
            Some((shown, since)) if shown == notice => *since,
            _ => {
                self.notice_shown = Some((notice.clone(), now));
                now
            }
        };
        let left = stay - (now - since);
        if left <= 0.0 {
            self.notice = None;
            return true;
        }
        tx.wake_after(Duration::from_secs_f64(left));
        false
    }
}
