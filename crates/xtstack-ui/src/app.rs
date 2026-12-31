use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use rune::{ColorScheme, Key, KeyEvent, TextEdit, Tx};
use rune_kit::diff::{DiffState, LineRange};
use rune_kit::{ComboboxState, FileNode, FileTree, SortDir, TableState, TreeModel};
use xtstack_core::dates::Day;
use xtstack_core::live::{Reply, Request};
use xtstack_core::model::{
    Account, Fault, Hours, ItemDetail, ItemForm, ItemRef, Person, PrDetail, Project, PullRequest,
    Snapshot, Thread, Vote, WorkItem,
};
use xtstack_core::store::{FontPrefs, ThemeChoice};
use xtstack_core::write::WriteError;

use crate::demo;

mod accounts;
mod agent;
mod board;
mod create;
mod dash;
mod edits;
mod filter;
mod links;
mod many;
mod palette;
mod panes;
mod pick;
mod pulls;
mod pulse;
mod query;
mod reads;
mod reviews;
mod settings;
mod shelf;
mod shots;
mod talk;
mod told;
mod troubles;
mod updates;
mod writes;

pub use accounts::{
    ADD_PLACE, Flow, Goal, Keyring, Sender, Step, WARN_DAYS, Wait, days_left, left_text,
};
pub use agent::Agent;
pub use told::BELL;
pub use board::{Board, Totals, is_done};
pub use create::{CREATE_TITLE, KINDS, NewItem, template};
pub use dash::{
    Dash, HomeLoader, Keep, Keeper, Notifier, Stored, act_name, group_name, keep, row_id,
};
use edits::plain_hours;
pub use edits::{
    BODIES, Body, Change, Draft, Field, Line, Pick, RELS, differences, is_long, link_name,
    person_edit, put, rel_name, tags_of,
};
pub use filter::WorkFilter;
pub use links::{Linker, size_text};
pub use many::{Many, Split, SplitRow, side_tag};
pub use palette::{Command, Hit, PALETTE_KEY, Palette};
pub use panes::{Pane, Widths};
pub use pick::{Choice, Extra, Slot};
pub use pulls::{Merge, NewPull, PrPage, Pulls, check_name, strategy_name, thread_name};
pub use pulse::{Lister, Live, PulseLoader};
pub use query::{ClauseRow, Queries, QueryNode, Saver};
pub use reads::{Library, Reader, Want, at};
pub use reviews::{
    PR_STATUS_OPTIONS, ParkedReview, is_open, pr_has_status, pr_status_allowed, pr_status_choices,
};
pub use settings::{Auditor, FontSlot, SCALES, SettingsForm, TableColumnChoice, TableTab};
pub use shelf::Shelved;
pub use shots::{Shots, is_picture};
pub use talk::Talk;
pub use troubles::{Known, OrgTrouble};
pub use updates::{InstallState, UpdateDownloader, UpdateLoader, UpdateRestarter, UpdateState};
pub use writes::{Act, Job, Outbox, Pen, Plan, Snag, Then, Writer};

pub const REVIEW_LIMIT: Duration = Duration::from_secs(15 * 60);
pub const SEARCH_KEY: &str = "search";
pub const PR_SEARCH_KEY: &str = "pr-search";
pub const COMPOSE_KEY: &str = "compose-body";
pub const DELETE_KEY: &str = "delete-typed";
pub const PROJECT_KEY: &str = "project";
pub const ALL_PROJECTS: &str = "all";
const EDIT_KEYS: [&str; 7] = [
    "edit-remaining",
    "edit-estimate",
    "edit-start",
    "edit-finish",
    "edit-title",
    "description-edit",
    "criteria-edit",
];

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
    Inbox,
    Review,
    Accounts,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Mine,
    Active,
    Completed,
}

pub const TABS: [Tab; 3] = [Tab::Mine, Tab::Active, Tab::Completed];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Facet {
    Account,
    Org,
    Kind,
    State,
    Sprint,
    Person,
    Tag,
}

pub const FACETS: [Facet; 7] = [
    Facet::Account,
    Facet::Org,
    Facet::Kind,
    Facet::State,
    Facet::Sprint,
    Facet::Person,
    Facet::Tag,
];

impl Facet {
    pub fn label(self) -> &'static str {
        match self {
            Facet::Account => "Account",
            Facet::Org => "Org",
            Facet::Kind => "Work item type",
            Facet::State => "State",
            Facet::Sprint => "Iteration",
            Facet::Person => "Assigned to",
            Facet::Tag => "Tags",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Facet::Account => "filter-account",
            Facet::Org => "filter-org",
            Facet::Kind => "filter-type",
            Facet::State => "filter-state",
            Facet::Sprint => "filter-sprint",
            Facet::Person => "filter-assignee",
            Facet::Tag => "filter-tag",
        }
    }

    pub fn of(self, item: &WorkItem) -> Vec<&str> {
        let one = match self {
            Facet::Account => &item.account,
            Facet::Org => &item.org,
            Facet::Kind => &item.kind,
            Facet::State => &item.state,
            Facet::Sprint => item.iteration.rsplit('\\').next().unwrap_or_default(),
            Facet::Person if item.assigned_to.is_empty() => "Nobody",
            Facet::Person => &item.assigned_to,
            Facet::Tag => {
                return item
                    .tags
                    .split(';')
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .collect();
            }
        };
        vec![one]
    }

    fn fits(self, item: &WorkItem, want: &BTreeSet<String>) -> bool {
        self.of(item).into_iter().any(|value| want.contains(value))
    }
}

pub struct WriteReview {
    pub item: String,
    pub changes: Vec<Change>,
    pub opened: Instant,
    pub conflict: Option<u32>,
    pub by: Option<String>,
}

pub struct DeleteDialog {
    pub item: String,
    pub typed: TextEdit,
    pub opened: Instant,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Pr,
    Lines(LineRange),
    Reply(u32),
}

pub struct Compose {
    pub target: Target,
    pub body: TextEdit,
    pub editing: Option<DraftComment>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DraftComment {
    pub id: u32,
    pub target: Target,
    pub path: String,
    pub line: Option<u32>,
    pub body: String,
    pub quote: String,
    pub lost: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Submit {
    Confirm,
    NewPush(Vec<usize>),
    Behind { seen: u32, latest: u32 },
}

#[derive(Clone, Copy, Debug)]
pub struct FileMark {
    pub index: usize,
    pub added: usize,
    pub removed: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Pad {
    Body(Body, usize),
    NewDescription,
    NewCriteria,
    Comment,
    OldComment,
}

impl Pad {
    pub fn tag(self) -> String {
        match self {
            Pad::Body(body, piece) => format!("{}-{piece}", body.key()),
            Pad::NewDescription => "create-description".into(),
            Pad::NewCriteria => "create-criteria".into(),
            Pad::Comment => "comment-new".into(),
            Pad::OldComment => "comment-edit".into(),
        }
    }
}

pub type DetailLoader = Arc<dyn Fn(PullRequest) + Send + Sync>;
pub type ItemLoader = Arc<dyn Fn(ItemRef) + Send + Sync>;
pub type Refresher = Arc<dyn Fn() + Send + Sync>;
pub type Freshen = Arc<dyn Fn() + Send + Sync>;
pub type Asker = Arc<dyn Fn(u32, Request) + Send + Sync>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub index: usize,
    pub depth: u32,
    pub open: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectChoice {
    pub org: String,
    pub project: String,
    pub accounts: Vec<String>,
}

impl ProjectChoice {
    pub fn id(&self) -> String {
        format!("{}/{}", self.org, self.project)
    }

    fn holds(&self, org: &str, project: &str) -> bool {
        self.org.eq_ignore_ascii_case(org) && self.project.eq_ignore_ascii_case(project)
    }
}

pub struct App {
    pub mode: Mode,
    pub theme: Option<bool>,
    pub was_dark: bool,
    font_applied: Option<FontPrefs>,
    pub font_picks: [ComboboxState; 2],
    pub screen: Screen,
    pub loading: bool,
    pub accounts: Vec<Account>,
    pub projects: Vec<ProjectChoice>,
    pub project: Option<usize>,
    pub switcher: ComboboxState,
    pub items: Vec<WorkItem>,
    places: HashMap<String, usize>,
    pub today: Day,
    pub listed: usize,
    pub in_scope: usize,
    pub errors: Vec<String>,
    pub faults: Vec<Fault>,
    pub health: Known,
    pub show_errors: bool,
    haystack: Vec<String>,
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
    item_open: bool,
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
    ticket: u32,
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
    next_draft: u32,
    pub vote: Vote,
    pub reviewed: BTreeSet<usize>,
    pub submit: Option<Submit>,
    pub pushed: Vec<usize>,
    pub since: Vec<usize>,
    pub read_upto: u32,
    pub loader: Option<DetailLoader>,
    pub reviews: HashMap<String, ParkedReview>,
    compose_path: Option<String>,
    waiting_read: BTreeSet<String>,
    waiting_pushed: BTreeSet<String>,
    pub unread_only: bool,
    pub open_thread: Option<u32>,
    pub status_for: Option<u32>,
    thread_at: Option<u32>,
    pub submitted: Option<String>,
    pub queue: Vec<String>,
    pub pr_search: TextEdit,
    pub pr_missing: Vec<String>,
    contributors_failed: BTreeSet<String>,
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
    kept_details: Vec<(String, PrDetail)>,
    pub synced: Option<String>,
    notice_shown: Option<(String, f64)>,
    writing_in: Option<&'static str>,
    pub keyring: Keyring,
    pub out: Outbox,
    pub plan: Option<Plan>,
    pub library: Library,
    pub forms: HashMap<String, ItemForm>,
    pub focus_due: bool,
    pub linking: Option<(Pad, TextEdit)>,
    pub pulls: Pulls,
    tried: HashMap<u32, (String, WriteError)>,
    submit_opened: Instant,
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
    pub choosers: BTreeMap<Slot, ComboboxState>,
    choosing: Option<Slot>,
    pub marked: BTreeSet<String>,
    pub many: Option<Many>,
    pub split: Option<Split>,
    pub splits: HashMap<String, Split>,
    pub linker: Option<Linker>,
    pub shots: Shots,
    pub agent: Agent,
}

impl App {
    pub fn empty(mode: Mode) -> App {
        App {
            mode,
            theme: None,
            was_dark: true,
            font_applied: None,
            font_picks: Default::default(),
            screen: if mode == Mode::Live {
                Screen::Home
            } else {
                Screen::Work
            },
            loading: mode == Mode::Live,
            accounts: Vec::new(),
            projects: Vec::new(),
            project: None,
            switcher: ComboboxState::default(),
            items: Vec::new(),
            places: HashMap::new(),
            today: if mode == Mode::Demo {
                demo::today()
            } else {
                local_today()
            },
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
            choosers: BTreeMap::new(),
            choosing: None,
            marked: BTreeSet::new(),
            many: None,
            split: None,
            splits: HashMap::new(),
            linker: None,
            shots: Shots::default(),
            agent: Agent::default(),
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
            None => {
                self.notice =
                    Some("DEMO: the data is invented, so there is nothing new to read.".into())
            }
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
            Screen::Review if !self.pr_loading => {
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
        self.learn_health(&snapshot);
        if snapshot.work_items.is_empty()
            && snapshot.pull_requests.is_empty()
            && !snapshot.errors.is_empty()
            && self
                .items
                .iter()
                .any(|i| self.has_account_on(&i.org, &i.account))
        {
            self.errors = snapshot.errors;
            self.notice = Some("The refresh failed. The old list is still here.".into());
            self.reread_if_changed();
            return;
        }
        let at = if self.mode == Mode::Demo {
            clock_of(demo::now())
        } else {
            local_clock()
        };
        if self.dash.keeper.is_some() {
            self.keep(Keep::Snapshot(Box::new(snapshot.clone()), at.clone()));
        }
        self.stamp_reads(&snapshot, &at);
        self.synced = Some(at);
        self.stale_at = None;
        let edited = self.edited_keys();
        let project = self.current_project().map(ProjectChoice::id);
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
                    (
                        pr.main_contributor.clone(),
                        pr.main_contributor_commits,
                        pr.updated.clone(),
                    ),
                )
            })
            .collect();
        self.contributors_failed.clear();
        self.prs = snapshot.pull_requests;
        for pr in &mut self.prs {
            if pr.contributors_loaded {
                continue;
            }
            if let Some((name, count, updated)) =
                old_contributors.get(&format!("{}/{}/{}", pr.org, pr.repo, pr.id))
                && (updated.is_empty() || *updated == pr.updated)
            {
                pr.main_contributor.clone_from(name);
                pr.main_contributor_commits = *count;
                pr.contributors_loaded = true;
            }
        }
        let listed = &self.prs;
        self.guests.retain(|g| {
            !listed
                .iter()
                .any(|p| p.id == g.id && p.org.eq_ignore_ascii_case(&g.org))
        });
        self.prs.extend(self.guests.iter().cloned());
        self.keep_pr_filters();
        if let Some(open) = &mut self.open_pr
            && let Some(fresh) = self
                .prs
                .iter()
                .find(|p| p.id == open.id && p.org == open.org && p.repo == open.repo)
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
            .map(|a| Person {
                id: String::new(),
                name: a.display_name.clone(),
                unique: a.sign_in_name.clone(),
            })
            .collect::<Vec<_>>();
        self.library.learn(me);
        self.projects = project_choices(&snapshot.projects, &self.items, &self.prs);
        self.project = project.and_then(|id| self.projects.iter().position(|p| p.id() == id));
        self.show_taken_items();
        self.refilter_prs();
        self.place_kept();
        self.relook();
        self.reread_if_changed();
        if self.screen != Screen::Home {
            self.need_avatars();
        }
    }

    /// Puts new work item lists in place of the old ones. An item that an edit or a screen needs stays.
    fn take_items(&mut self, items: Vec<WorkItem>, edited: &BTreeSet<String>) {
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

    fn show_taken_items(&mut self) {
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

    fn ask(&mut self, request: Request) -> u32 {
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
        if self.selected.as_deref() == Some(key) {
            !self.pending().is_empty()
        } else {
            self.parked.contains_key(key)
        }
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
        if self.selected.as_deref() == Some(key) {
            self.draft.as_ref()
        } else {
            self.parked.get(key)
        }
    }

    pub fn shown_state(&self, index: usize) -> &str {
        self.draft_of(&self.item_key(index))
            .map_or(self.items[index].state.as_str(), |d| d.state.as_str())
    }

    pub fn is_me(&self, name: &str) -> bool {
        !name.is_empty()
            && self
                .accounts
                .iter()
                .any(|a| a.display_name == name || a.sign_in_name.eq_ignore_ascii_case(name))
    }

    pub fn place(&self) -> Option<Project> {
        self.place_at(self.project?)
    }

    pub fn place_at(&self, at: usize) -> Option<Project> {
        let choice = self.projects.get(at)?;
        let routed = self
            .keyring
            .book
            .place(&choice.org, &choice.project)
            .and_then(|p| p.work.clone());
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for item in self.items[..self.listed]
            .iter()
            .filter(|i| choice.holds(&i.org, &i.project))
        {
            *counts.entry(item.account.as_str()).or_default() += 1;
        }
        let busiest = counts
            .into_iter()
            .max_by_key(|(_, n)| *n)
            .map(|(account, _)| account.to_owned());
        let account = routed
            .or(busiest)
            .or_else(|| choice.accounts.first().cloned())
            .unwrap_or_default();
        Some(Project {
            org: choice.org.clone(),
            project: choice.project.clone(),
            account,
        })
    }

    pub fn can_write(&self) -> bool {
        self.mode == Mode::Demo || self.sends()
    }

    /// True when the selected item is open on the item screen but its detail read
    /// has not succeeded (loading or an error): its list row must not act like a
    /// readable, editable item.
    pub fn current_item_unready(&self) -> bool {
        self.screen == Screen::Item
            && self.selected.as_ref().is_some_and(|key| {
                !self.details.contains_key(key) || self.item_errors.contains_key(key)
            })
    }

    pub fn item_read_failed(&self, key: &str) -> bool {
        self.item_errors.contains_key(key) && !self.details.contains_key(key)
    }

    pub fn item_key(&self, index: usize) -> String {
        let item = &self.items[index];
        key_of(&item.org, item.id)
    }

    pub fn current_project(&self) -> Option<&ProjectChoice> {
        self.projects.get(self.project?)
    }

    fn in_project(&self, org: &str, project: &str) -> bool {
        self.current_project().is_none_or(|p| p.holds(org, project))
    }

    fn item_in_scope(&self, index: usize) -> bool {
        (self.deleted.is_empty() || !self.deleted.contains(&self.item_key(index)))
            && self.in_project(&self.items[index].org, &self.items[index].project)
    }

    pub fn project_counts(&self) -> Vec<(usize, usize)> {
        let at: HashMap<(String, String), usize> = self
            .projects
            .iter()
            .enumerate()
            .map(|(i, p)| ((p.org.to_lowercase(), p.project.to_lowercase()), i))
            .collect();
        let mut counts = vec![(0, 0); self.projects.len()];
        for item in &self.items[..self.listed] {
            if let Some(&i) = at.get(&(item.org.to_lowercase(), item.project.to_lowercase())) {
                counts[i].0 += 1;
            }
        }
        for pr in self
            .prs
            .iter()
            .filter(|p| !self.holds_mine(p) && p.my_vote == Some(Vote::NoVote))
        {
            if let Some(&i) = at.get(&(pr.org.to_lowercase(), pr.project.to_lowercase())) {
                counts[i].1 += 1;
            }
        }
        counts
    }

    pub fn choose_project(&mut self, id: &str) {
        self.project = self.projects.iter().position(|p| p.id() == id);
        if self.project.is_some() {
            self.recent.retain(|r| r != id);
            self.recent.insert(0, id.to_owned());
        }
        self.switcher.close();
        self.open_menu = None;
        let known: Vec<(Facet, Vec<String>)> = self
            .filters
            .keys()
            .map(|f| (*f, self.choices(*f)))
            .collect();
        for (facet, values) in known {
            if let Some(want) = self.filters.get_mut(&facet) {
                want.retain(|v| values.contains(v));
            }
        }
        self.filters.retain(|_, want| !want.is_empty());
        if self
            .selected_index()
            .is_some_and(|i| !self.item_in_scope(i))
        {
            self.deselect();
        }
        if self.screen == Screen::Review
            && self
                .open_pr
                .as_ref()
                .is_some_and(|p| !self.in_project(&p.org, &p.project))
        {
            self.go(Screen::Inbox);
        }
        self.pr_repos.clear();
        self.pr_creators.clear();
        self.pr_contributors.clear();
        self.pr_statuses.clear();
        self.pr_repo_pick.close();
        self.pr_creator_pick.close();
        self.pr_contributor_pick.close();
        self.refilter();
        self.refilter_prs();
        self.reset_board();
        self.reset_queries();
        self.relook();
    }

    fn deselect(&mut self) {
        self.park();
        self.selected = None;
        self.origin = None;
        self.trail.clear();
        self.item_open = false;
        let home = self.home;
        self.grid_mut(home).reset_selection();
        if self.screen == Screen::Item {
            self.screen = self.home;
        }
    }

    pub fn refilter(&mut self) {
        let query = self.search.text.trim().to_lowercase();
        let target = parse_target(&query);
        let old = std::mem::take(&mut self.visible);
        let scope: Vec<usize> = if let Some(keys) = &self.work_filter.keys {
            (0..self.items.len())
                .filter(|&i| {
                    !self.deleted.contains(&self.item_key(i))
                        && keys.contains(&self.item_key(i))
                        && self.in_project(&self.items[i].org, &self.items[i].project)
                })
                .collect()
        } else {
            (0..self.listed)
                .filter(|&i| self.item_in_scope(i))
                .collect()
        };
        self.in_scope = scope.len();
        let edited = if self.only_edited {
            self.edited_keys()
        } else {
            BTreeSet::new()
        };
        self.only_edited &= !edited.is_empty();
        let pool = if target.is_some() || self.only_edited {
            (0..self.items.len())
                .filter(|&i| !self.deleted.contains(&self.item_key(i)))
                .collect()
        } else {
            scope
        };
        let mut gaps = 0;
        self.visible = pool
            .into_iter()
            .filter(|&i| {
                let item = &self.items[i];
                if self.only_edited {
                    return edited.contains(&self.item_key(i));
                }
                if let Some((org, id)) = &target {
                    return item.id == *id
                        && org
                            .as_ref()
                            .is_none_or(|o| item.org.eq_ignore_ascii_case(o));
                }
                if !self
                    .filters
                    .iter()
                    .all(|(facet, want)| facet.fits(item, want))
                    || !query.is_empty() && !self.haystack[i].contains(&query)
                {
                    return false;
                }
                let gap = missing_plan(item);
                gaps += usize::from(gap);
                gap || !self.missing_plan
            })
            .collect();
        self.in_plan_gap = gaps;
        self.resort();
        self.keep_near(&old);
    }

    fn keep_near(&mut self, old: &[usize]) {
        let Some(index) = self.selected_index() else {
            return;
        };
        if self.home != Screen::Work
            || self.screen == Screen::Item
            || self.visible.contains(&index)
            || self.is_edited(&self.item_key(index))
        {
            return;
        }
        let kept: BTreeSet<usize> = self.visible.iter().copied().collect();
        let before = old
            .iter()
            .take_while(|&&i| i != index)
            .filter(|i| kept.contains(i))
            .count();
        match self.visible.get(before).or(self.visible.last()).copied() {
            Some(near) => self.select_item(near),
            None => {
                self.selected = None;
                self.draft = None;
                self.table.reset_selection();
            }
        }
    }

    pub fn is_outside(&self) -> bool {
        self.home == Screen::Work
            && self
                .selected_index()
                .is_some_and(|index| !self.visible.contains(&index))
    }

    pub fn is_lookup(&self) -> bool {
        parse_target(&self.search.text.trim().to_lowercase()).is_some()
    }

    pub fn ignores_filters(&self) -> bool {
        self.is_lookup()
            && (!self.filters.is_empty() || self.missing_plan || self.project.is_some())
    }

    pub fn show_edited(&mut self) {
        self.only_edited = !self.only_edited;
        if self.screen == Screen::Work {
            self.refilter();
        } else {
            self.go(Screen::Work);
            self.only_edited = true;
            self.refilter();
        }
    }

    pub fn search_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        match ev.key {
            Key::Down | Key::Enter if !ev.mods.cmd => {
                if let ([only], Key::Enter) = (self.visible.as_slice(), &ev.key) {
                    self.open_item(*only);
                }
                if self
                    .selected_index()
                    .is_none_or(|i| !self.visible.contains(&i))
                    && let Some(&first) = self.visible.first()
                {
                    self.select_item(first);
                }
                self.focus_screen(tx);
            }
            Key::Escape if !self.search.text.is_empty() => {
                self.search.amend_text("");
                self.refilter();
            }
            Key::Escape => self.focus_screen(tx),
            _ => return false,
        }
        true
    }

    fn resort(&mut self) {
        // Default to the latest update first until the user picks another column sort.
        let (column, down) = self
            .sort
            .clone()
            .unwrap_or_else(|| ("changed".to_owned(), true));
        let items = &self.items;
        self.visible.sort_by(|&a, &b| {
            let (a, b) = (&items[a], &items[b]);
            let order = match column.as_str() {
                "org" => a.org.cmp(&b.org),
                "id" => a.id.cmp(&b.id),
                "type" => a.kind.cmp(&b.kind),
                "title" => a.title.cmp(&b.title),
                "state" => a.state.cmp(&b.state),
                "assignee" => a.assigned_to.cmp(&b.assigned_to),
                "missing" => plan_gaps(a).len().cmp(&plan_gaps(b).len()),
                _ => xtstack_core::dates::millis(&a.changed)
                    .cmp(&xtstack_core::dates::millis(&b.changed))
                    .then_with(|| a.id.cmp(&b.id))
                    .then_with(|| a.org.cmp(&b.org)),
            };
            if down { order.reverse() } else { order }
        });
    }

    /// Sorts one list by a column, as a click on its header does.
    pub fn sort_list(&mut self, home: Screen, column: &str, down: bool) {
        let dir = if down { SortDir::Descending } else { SortDir::Ascending };
        self.grid_mut(home).set_sort(column, dir);
        match home {
            Screen::Sprint => self.sort_board(column, down),
            Screen::Query => self.sort_results(column, down),
            Screen::Inbox => self.sort_prs(column, down),
            _ => self.sort_by(column, down),
        }
    }

    pub fn sort_by(&mut self, column: &str, down: bool) {
        self.sort = Some((column.to_owned(), down));
        self.resort();
    }

    pub fn choices(&self, facet: Facet) -> Vec<String> {
        self.items
            .iter()
            .filter(|i| self.in_project(&i.org, &i.project))
            .flat_map(|i| facet.of(i))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .map(str::to_owned)
            .collect()
    }

    pub fn set_filter(&mut self, facet: Facet, value: Option<String>) {
        match value {
            Some(value) => self.filters.insert(facet, BTreeSet::from([value])),
            None => self.filters.remove(&facet),
        };
        self.open_menu = None;
        self.refilter();
    }

    pub fn toggle_filter(&mut self, facet: Facet, value: &str) {
        let want = self.filters.entry(facet).or_default();
        if !want.remove(value) {
            want.insert(value.to_owned());
        }
        if want.is_empty() {
            self.filters.remove(&facet);
        }
        self.refilter();
    }

    pub fn clear_filters(&mut self) {
        self.filters.clear();
        self.missing_plan = false;
        self.only_edited = false;
        self.search = TextEdit::new("");
        self.work_filter.reset_results();
        self.clear_work_filter_inputs();
        self.refilter();
    }

    pub fn is_filtered(&self) -> bool {
        !self.filters.is_empty()
            || self.missing_plan
            || self.only_edited
            || !self.search.text.is_empty()
            || self.work_filter.active.is_some()
    }

    pub fn grid(&self, home: Screen) -> &TableState {
        match home {
            Screen::Sprint => &self.board.table,
            Screen::Query => &self.queries.table,
            Screen::Inbox => &self.pr_table,
            _ => &self.table,
        }
    }

    pub fn grid_mut(&mut self, home: Screen) -> &mut TableState {
        match home {
            Screen::Sprint => &mut self.board.table,
            Screen::Query => &mut self.queries.table,
            Screen::Inbox => &mut self.pr_table,
            _ => &mut self.table,
        }
    }

    pub fn listed_len(&self) -> usize {
        self.rows_in(self.home)
    }

    pub fn rows_in(&self, home: Screen) -> usize {
        match home {
            Screen::Sprint => self.board.rows.len(),
            Screen::Query => self.queries.rows.len(),
            _ => self.visible.len(),
        }
    }

    pub fn list_scope(&self) -> String {
        match self.home {
            Screen::Sprint => self
                .board
                .current()
                .map_or_else(|| "Sprint".to_owned(), |s| s.name.clone()),
            Screen::Query => {
                let name = self.queries.name.text.trim();
                if name.is_empty() {
                    "Query results".to_owned()
                } else {
                    format!("query \u{201C}{name}\u{201D}")
                }
            }
            _ => {
                let search = self.search.text.trim();
                if !search.is_empty() {
                    format!("search \u{2018}{search}\u{2019}")
                } else if let Some(project) = self.current_project() {
                    format!("{} / {}", project.org, project.project)
                } else if self.is_filtered() {
                    "filtered work items".to_owned()
                } else {
                    "All projects".to_owned()
                }
            }
        }
    }

    pub fn nested_row(&self, home: Screen, at: usize) -> Row {
        match home {
            Screen::Sprint => self.board.rows[at],
            Screen::Query => self.queries.rows[at],
            _ => Row {
                index: self.visible[at],
                depth: 0,
                open: None,
            },
        }
    }

    pub fn row_in(&self, home: Screen, at: usize) -> usize {
        self.nested_row(home, at).index
    }

    fn listed_at(&self, at: usize) -> Option<usize> {
        (at < self.listed_len()).then(|| self.row_in(self.home, at))
    }

    fn listed_position(&self, index: usize) -> Option<usize> {
        (0..self.listed_len()).find(|&at| self.listed_at(at) == Some(index))
    }

    pub fn select_item(&mut self, index: usize) {
        let key = self.item_key(index);
        if self.selected.as_ref() == Some(&key) {
            return;
        }
        self.park();
        self.draft = Some(
            self.parked
                .remove(&key)
                .unwrap_or_else(|| Draft::new(&self.items[index])),
        );
        self.open_menu = None;
        self.notice = None;
        let home = self.home;
        self.grid_mut(home).select(&key);
        self.selected = Some(key);
        if self.can_write() {
            self.need_item_choices(index);
        }
        self.need_avatars();
    }

    fn park(&mut self) {
        let today = self.today;
        if let (Some(index), Some(mut draft)) = (self.selected_index(), self.draft.take()) {
            draft.settle_dates(today);
            if !draft.changes(&self.items[index]).is_empty() {
                self.parked.insert(self.item_key(index), draft);
            }
        }
    }

    pub fn open_item(&mut self, index: usize) {
        self.select_item(index);
        self.open_menu = None;
        self.trail.clear();
        self.origin = Some((
            self.item_key(index),
            self.listed_position(index).unwrap_or(0),
        ));
        self.screen = Screen::Item;
        self.item_open = true;
        self.from_home = false;
        self.load_item(index);
        self.saw_item(index);
    }

    pub fn open_item_key(&mut self, key: &str) {
        if let Some(index) = self.index_of(key) {
            self.open_item(index);
        }
    }

    pub fn item_position(&self) -> Option<usize> {
        let (key, at) = self.origin.as_ref()?;
        let index = self.index_of(key)?;
        if self.listed_at(*at) == Some(index) {
            Some(*at)
        } else {
            self.listed_position(index)
        }
    }

    fn neighbour(&self, forward: bool) -> Option<usize> {
        let last = self.origin.as_ref()?.1;
        let at = match (self.item_position(), forward) {
            (Some(at), true) => at + 1,
            (Some(at), false) => at.checked_sub(1)?,
            (None, true) => last,
            (None, false) => last.checked_sub(1)?,
        };
        self.listed_at(at)
    }

    pub fn can_step(&self, forward: bool) -> bool {
        self.neighbour(forward).is_some()
    }

    pub fn step_item(&mut self, forward: bool) {
        if let Some(index) = self.neighbour(forward) {
            self.open_item(index);
        }
    }

    pub fn follow(&mut self, target: &ItemRef) {
        let key = key_of(&target.org, target.id);
        if self.deleted.contains(&key) || self.selected.as_ref() == Some(&key) {
            return;
        }
        if self.index_of(&key).is_none() {
            self.adopt(stub(target));
        }
        let Some(index) = self.index_of(&key) else {
            return;
        };
        self.trail.extend(self.selected.clone());
        self.select_item(index);
        self.load_item(index);
    }

    pub fn follow_back(&mut self) {
        if let Some(index) = self.trail.pop().and_then(|key| self.index_of(&key)) {
            self.select_item(index);
            self.load_item(index);
        }
    }

    pub fn load_item(&mut self, index: usize) {
        let key = self.item_key(index);
        self.item_errors.remove(&key);
        match (&self.item_loader, self.mode) {
            (Some(load), _) => {
                if self.item_loading.insert(key) {
                    load(self.items[index].reference());
                }
                self.need_form(index);
                self.need_item_choices(index);
            }
            (None, Mode::Demo) => {
                let detail = demo::item_detail(&self.items[..self.listed], &self.items[index]);
                self.details.insert(key, detail);
                self.need_form(index);
                self.need_item_choices(index);
            }
            (None, Mode::Live) => {
                self.item_errors
                    .insert(key, "No loader for work items.".into());
            }
        }
    }

    pub fn receive_item(&mut self, org: &str, id: u32, result: Result<ItemDetail, String>) {
        let key = key_of(org, id);
        self.item_loading.remove(&key);
        if self.index_of(&key).is_none() {
            return;
        }
        match result {
            Ok(detail) => {
                // Read before a change that already shows: read it once more.
                let old = self.index_of(&key).is_some_and(|at| detail.item.rev < self.items[at].rev);
                if old && self.live.again.insert(key.clone()) {
                    return self.reload_open_item(&key);
                }
                self.live.again.remove(&key);
                self.adopt(detail.item.clone());
                self.details.insert(key.clone(), detail);
                self.need_detail_pictures(&key);
                self.need_avatars();
            }
            Err(error) => {
                self.item_errors.insert(key, error);
            }
        }
    }

    pub fn child_count(&self, index: usize) -> Option<usize> {
        match (self.details.get(&self.item_key(index)), self.mode) {
            (Some(detail), _) => Some(detail.children.len()),
            (None, Mode::Demo) => Some(demo::child_count(&self.items[index])),
            (None, Mode::Live) => None,
        }
    }

    pub fn known_pr(&self, org: &str, id: u32) -> Option<usize> {
        self.prs
            .iter()
            .position(|p| p.id == id && p.org.eq_ignore_ascii_case(org))
    }

    pub fn select_key(&mut self, key: &str) {
        if let Some(index) = self.index_of(key) {
            self.select_item(index);
        }
    }

    pub fn copy_link(&mut self, tx: &mut Tx) {
        let link = match (self.screen, &self.open_pr) {
            (Screen::Home, _) => self.chosen_row().map(|r| r.url.clone()),
            (Screen::Review, Some(pr)) => Some(pr_url(pr)),
            (Screen::Review, None) => None,
            (Screen::Inbox, _) => {
                let key = self.pr_table.selected().next().map(str::to_owned);
                key.and_then(|key| (0..self.prs.len()).find(|&i| self.pr_key(i) == key))
                    .map(|i| pr_url(&self.prs[i]))
            }
            _ => self.selected_index().map(|i| item_url(&self.items[i])),
        };
        if let Some(link) = link {
            tx.copy(link.clone());
            self.notice = Some(format!("Copied {link}"));
        }
    }

    pub fn copy_id(&mut self, tx: &mut Tx) {
        if let Some(index) = self.selected_index() {
            let id = self.items[index].id.to_string();
            tx.copy(id.clone());
            self.notice = Some(format!("Copied {id}"));
        }
    }

    pub fn suggested_remaining(&self) -> Option<String> {
        let draft = self.draft.as_ref()?;
        if !draft.remaining.text.trim().is_empty() {
            return None;
        }
        Hours::parse(&draft.estimate.text).map(|h| h.to_string())
    }

    pub fn take_estimate(&mut self) {
        if let (Some(hours), Some(draft)) = (self.suggested_remaining(), &mut self.draft) {
            draft.remaining.replace_text_recorded(hours);
        }
    }

    pub fn settle_field(&mut self, field: Field) {
        let today = self.today;
        let Some(draft) = &mut self.draft else { return };
        if let Field::Remaining | Field::Estimate = field {
            let edit = draft.field_mut(field);
            let plain = plain_hours(&edit.text);
            if plain != edit.text {
                edit.replace_text_recorded(plain);
            }
        } else {
            draft.settle_dates(today);
        }
    }

    pub fn pad_mut(&mut self, pad: Pad) -> Option<&mut TextEdit> {
        match pad {
            Pad::Body(body, piece) => self.draft.as_mut()?.body_mut(body)?.edit(piece),
            Pad::NewDescription => self.create.as_mut().map(|c| &mut c.description),
            Pad::NewCriteria => self.create.as_mut().map(|c| &mut c.criteria),
            Pad::Comment => self.talk_mut().map(|t| &mut t.text),
            Pad::OldComment => self.talk_mut()?.edit.as_mut().map(|e| &mut e.2),
        }
    }

    pub fn pad_key(&self, pad: Pad) -> String {
        let Pad::Body(body, piece) = pad else {
            return pad.tag();
        };
        let first = self
            .draft
            .as_ref()
            .and_then(|d| d.body(body))
            .and_then(|r| r.pieces.iter().position(|p| p.edit.is_some()));
        if first == Some(piece) {
            format!("{}-edit", body.key())
        } else {
            format!("{}-edit-{piece}", body.key())
        }
    }

    pub fn set_link(&mut self, focus: &str, tx: &mut Tx) {
        let Some((pad, url)) = self.linking.take() else {
            return;
        };
        let mut address = url.text.trim().to_owned();
        if address.is_empty() {
            if let Some(edit) = self.pad_mut(pad) {
                edit.set_link(None);
            }
            tx.focus(focus.to_owned(), false);
            return;
        }
        if !address.contains("://") && !address.starts_with("mailto:") {
            address = format!("https://{address}");
        }
        if let Some(edit) = self.pad_mut(pad) {
            if edit.selected().is_empty() {
                edit.insert_user(&address);
                let end = edit.focus;
                edit.set_selection(end.saturating_sub(address.len()), end);
            }
            edit.set_link(Some(&address));
        }
        tx.focus(focus.to_owned(), false);
    }

    pub fn pending(&self) -> Vec<Change> {
        match (self.selected_index(), &self.draft) {
            (Some(i), Some(draft)) => draft.changes(&self.items[i]),
            _ => Vec::new(),
        }
    }

    pub fn can_review(&self) -> bool {
        self.can_write()
            && !self.current_item_unready()
            && self
                .draft
                .as_ref()
                .is_some_and(|d| d.problem(self.today).is_none())
            && !self.pending().is_empty()
    }

    pub fn open_review(&mut self) {
        if let (true, Some(item)) = (self.can_review(), self.selected.clone()) {
            if let Some(draft) = &mut self.draft {
                draft.settle_dates(self.today);
            }
            if self.pending().is_empty() {
                return;
            }
            self.notice = None;
            self.review = Some(WriteReview {
                item,
                changes: self.pending(),
                opened: Instant::now(),
                conflict: None,
                by: None,
            });
            self.out.snag = None;
            self.out.unsure = None;
            self.skew = Duration::ZERO;
        }
    }

    pub fn review_expired(&self) -> bool {
        self.review
            .as_ref()
            .is_some_and(|r| r.opened.elapsed() + self.skew > REVIEW_LIMIT)
    }

    pub fn confirm_review(&mut self) {
        if !self.can_write() || self.review_expired() || self.is_sending() {
            return;
        }
        let Some(index) = self
            .review
            .as_ref()
            .filter(|r| r.conflict.is_none())
            .and_then(|r| self.index_of(&r.item))
        else {
            return;
        };
        if self.show_conflict(index) {
            return;
        }
        if self.sends() {
            self.send_update(index);
            return;
        }
        let Some(draft) = &self.draft else { return };
        let mut item = self.items[index].clone();
        let patch = draft.patch(&item, "");
        put(&mut item, &patch);
        item.rev += 1;
        self.review = None;
        let line = format!(
            "DEMO: nothing was sent. {} {} changed in this window only.",
            item.org, item.id
        );
        self.settle_item(index, item, line);
    }

    fn settle_item(&mut self, index: usize, item: WorkItem, line: String) {
        let next = self.after_write(index);
        let key = self.item_key(index);
        self.parked.remove(&key);
        self.server.remove(&key);
        if self.selected.as_ref() == Some(&key) {
            self.draft = Some(Draft::new(&item));
        }
        self.haystack[index] = haystack(&item);
        self.items[index] = item;
        self.relist();
        if let Some(next) = next
            .and_then(|key| self.index_of(&key))
            .filter(|&i| self.listed_position(i).is_some())
        {
            self.select_item(next);
        }
        self.notice = Some(line);
    }

    fn after_write(&self, index: usize) -> Option<String> {
        let table =
            self.screen == self.home && !(self.screen == Screen::Sprint && self.board.taskboard);
        let at = self.listed_position(index).filter(|_| table)?;
        self.listed_at(at + 1).map(|next| self.item_key(next))
    }

    pub fn send_review(&mut self, tx: &mut Tx) {
        self.confirm_review();
        if self.review.is_none() {
            self.after_send(tx);
        }
    }

    fn after_send(&mut self, tx: &mut Tx) {
        match self.writing_in.take() {
            Some(key) => tx.focus(key, true),
            None => self.focus_screen(tx),
        }
    }

    pub fn close_review(&mut self) {
        if !self.is_sending() {
            self.review = None;
            self.out.snag = None;
            self.out.unsure = None;
        }
    }

    pub fn drop_change(&mut self, field: &str) {
        let Some(index) = self.selected_index() else {
            return;
        };
        if self.is_sending() {
            return;
        }
        let Some(draft) = &mut self.draft else { return };
        draft.reset(field, &self.items[index]);
        self.out.unsure = None;
        self.out.snag = None;
        let left = self.pending();
        match &mut self.review {
            Some(review) if !left.is_empty() => review.changes = left,
            _ => self.review = None,
        }
    }

    pub fn rebase_review(&mut self) {
        let Some(key) = self.review.as_ref().map(|r| r.item.clone()) else {
            return;
        };
        let (Some(server), Some(index), Some(draft)) = (
            self.server.get(&key).cloned(),
            self.index_of(&key),
            &self.draft,
        ) else {
            return;
        };
        match draft.rebase(&self.items[index], &server) {
            Ok(next) => {
                self.server.remove(&key);
                self.review = None;
                self.items[index] = server;
                self.draft = Some(next);
                self.open_review();
                if self.review.is_none() {
                    self.notice = Some(
                        "The server already has your changes, so there is nothing to send.".into(),
                    );
                }
            }
            Err(error) => {
                self.out.snag = Some(Snag {
                    text: error,
                    unsure: false,
                })
            }
        }
    }

    pub fn open_delete(&mut self) {
        if let (true, Some(item)) = (
            self.can_write() && !self.current_item_unready(),
            self.selected.clone(),
        ) {
            self.out.snag = None;
            self.delete = Some(DeleteDialog {
                item,
                typed: TextEdit::new(""),
                opened: Instant::now(),
            });
        }
    }

    pub fn can_delete(&self) -> bool {
        self.can_write()
            && self
                .delete
                .as_ref()
                .is_some_and(|d| d.item.rsplit('/').next() == Some(d.typed.text.trim()))
    }

    pub fn confirm_delete(&mut self) {
        if !self.can_delete() || self.is_sending() {
            return;
        }
        let Some(key) = self.delete.as_ref().map(|d| d.item.clone()) else {
            return;
        };
        if self.sends() {
            self.send_delete(&key);
            return;
        }
        self.delete = None;
        self.hide_item(&key);
        self.notice = Some(format!(
            "DEMO: nothing was sent. {} hidden in this window only.",
            key.replace('/', " ")
        ));
    }

    pub fn close_delete(&mut self) {
        if !self.is_sending() {
            self.delete = None;
            self.out.snag = None;
        }
    }

    fn hide_item(&mut self, key: &str) {
        self.deleted.insert(key.to_owned());
        self.parked.remove(key);
        if self.selected.as_deref() == Some(key) {
            self.draft = None;
            self.deselect();
        }
        self.relist();
    }

    fn unhide_item(&mut self, key: &str) {
        self.deleted.remove(key);
        self.relist();
    }

    pub fn go(&mut self, screen: Screen) {
        self.open_menu = None;
        self.switcher.close();
        self.notice = None;
        let from_item = self.screen == Screen::Item;
        if self.screen == Screen::Home && screen != Screen::Home {
            self.leave_home();
        }
        if std::mem::take(&mut self.from_home) && from_item {
            self.item_open = false;
            self.trail.clear();
        }
        if screen == Screen::Home {
            self.visit_home();
        }
        let screen = if screen == Screen::Review && self.open_pr.is_none() {
            Screen::Inbox
        } else {
            screen
        };
        if !matches!(screen, Screen::Work | Screen::Sprint | Screen::Query) {
            self.screen = screen;
            return;
        }
        if screen != self.home {
            self.enter_home(screen);
        } else if from_item {
            self.item_open = false;
            self.trail.clear();
            if let Some(index) = self.origin.as_ref().and_then(|(key, _)| self.index_of(key))
                && self.item_in_scope(index)
            {
                self.select_item(index);
            }
        } else if self.item_open && self.screen != screen {
            self.screen = Screen::Item;
            return;
        }
        self.screen = screen;
        match screen {
            Screen::Sprint => self.open_board(),
            Screen::Query => self.open_queries(),
            _ => {}
        }
    }

    fn enter_home(&mut self, home: Screen) {
        self.park();
        self.selected = None;
        self.origin = None;
        self.trail.clear();
        self.item_open = false;
        self.home = home;
        let key = self.grid(home).selected().next().map(str::to_owned);
        if let Some(index) = key.and_then(|key| self.index_of(&key))
            && self.item_in_scope(index)
        {
            self.select_item(index);
        }
    }

    pub fn show(&mut self, screen: Screen, tx: &mut Tx) {
        self.go(screen);
        if matches!(
            self.screen,
            Screen::Work | Screen::Query | Screen::Sprint | Screen::Inbox
        ) {
            self.need_avatars();
        }
        self.focus_screen(tx);
    }

    pub fn focus_screen(&mut self, tx: &mut Tx) {
        // Opening a screen moves keyboard focus there so arrows and Enter work at once. In
        // handlers reachable from both pointer and keyboard, `tx.by_keys()` keeps a pointer
        // click on the rail, a row, a Home chip or a choice from painting Rune's focus ring
        // around the whole table, list or first row, while keyboard opens (Cmd+1..6, Enter,
        // `/`, Esc) still show it. Programmatic and background opens pass `false` and stay
        // ringless.
        let ring = tx.by_keys();
        if matches!(self.screen, Screen::Sprint | Screen::Query) && self.project.is_none() {
            if self.projects.is_empty() {
                tx.focus(PROJECT_KEY, ring);
            } else {
                tx.focus("choose-project-0", ring);
            }
            return;
        }
        match self.screen {
            Screen::Work | Screen::Sprint | Screen::Query => {
                if self.selected.is_none()
                    && let Some(index) = self.listed_at(0)
                {
                    self.select_item(index);
                }
                let Some(index) = self.selected_index() else {
                    match self.screen {
                        Screen::Query => tx.focus("query-run", ring),
                        Screen::Sprint => tx.focus("sprint-picker", ring),
                        _ => {}
                    }
                    return;
                };
                let key = self.item_key(index);
                if self.screen == Screen::Sprint && self.board.taskboard {
                    tx.focus(format!("card-{key}"), ring);
                    return;
                }
                let home = self.home;
                if self.listed_position(index).is_some() {
                    self.grid_mut(home).reveal(key, tx);
                }
                tx.focus("table", ring);
            }
            Screen::Inbox => {
                let key = self
                    .pr_table
                    .selected()
                    .next()
                    .map(str::to_owned)
                    .filter(|key| self.pr_visible.iter().any(|&i| self.pr_key(i) == *key))
                    .or_else(|| self.pr_visible.first().map(|&i| self.pr_key(i)));
                if let Some(key) = key {
                    self.pr_table.reveal(key, tx);
                    tx.focus("table", ring);
                }
            }
            Screen::Home => self.focus_home(tx),
            // The review targets are scrollable documents (`pr-overview`, `diff`, `pr-activity`):
            // a ring around one would frame the whole pane, so focus never shows one there.
            Screen::Review => tx.focus(
                match self.pulls.page {
                    PrPage::Overview => "pr-overview",
                    PrPage::Files => "diff",
                    PrPage::Activity => "pr-activity",
                },
                false,
            ),
            Screen::Accounts => self.focus_accounts(tx),
            // Without this, the focus goes to the last control of the top row, and Enter presses it.
            Screen::Item => tx.blur(),
        }
    }

    pub fn go_back(&mut self, tx: &mut Tx) {
        let back = match self.screen {
            _ if self.from_home => Screen::Home,
            Screen::Review => Screen::Inbox,
            _ => self.home,
        };
        self.show(back, tx);
    }

    pub fn flip_theme(&mut self, tx: &mut Tx) {
        let dark = self.theme.unwrap_or(self.was_dark);
        self.set_theme(!dark, tx);
    }

    pub fn open_switcher(&mut self, tx: &mut Tx) {
        self.open_menu = None;
        let current = self
            .current_project()
            .map_or(ALL_PROJECTS.to_owned(), ProjectChoice::id);
        rune_kit::headless::toggle_combobox(&mut self.switcher, Some(&current), PROJECT_KEY, tx);
    }

    pub fn has_dialog(&self) -> bool {
        self.review.is_some()
            || self.many.is_some()
            || self.split.is_some()
            || self.palette.is_some()
            || self.settings.is_some()
            || self.plan.is_some()
            || self.has_pull_dialog()
            || self.delete.is_some()
            || self.submit.is_some()
            || self.create.is_some()
            || self.show_errors
            || self.show_keys
            || self.leaving
            || self.keyring.removing.is_some()
    }

    pub fn toggle_theme(&mut self, was_dark: bool, tx: &mut Tx) {
        self.set_theme(!was_dark, tx);
    }

    pub fn set_theme(&mut self, dark: bool, tx: &mut Tx) {
        self.theme = Some(dark);
        self.was_dark = dark;
        self.dash.settings.dark = Some(dark);
        tx.set_color_scheme(if dark {
            ColorScheme::Dark
        } else {
            ColorScheme::Light
        });
        self.keep_settings();
    }

    /// Switch the colour family while keeping the current dark/light mode (including the
    /// system-following default until a mode is chosen).
    pub fn set_palette(&mut self, theme: ThemeChoice) {
        if self.dash.settings.theme != theme {
            self.dash.settings.theme = theme;
            self.keep_settings();
        }
    }

    /// Pick a family for one use of type; `None` goes back to the XTStack default. The next view
    /// build draws it; no restart is needed.
    pub fn set_font(&mut self, slot: FontSlot, name: Option<String>, tx: &mut Tx) {
        let fonts = &mut self.dash.settings.fonts;
        let kept = match slot {
            FontSlot::Text => &mut fonts.text,
            FontSlot::Data => &mut fonts.data,
        };
        if *kept != name {
            *kept = name;
            self.sync_runtime_font(tx);
            self.keep_settings();
        }
    }

    /// Keep Rune Kit's default sans/mono slots in step with the chosen fonts. The check makes
    /// the poll path free when nothing changed; `set_font_families` also drops shaped layouts and
    /// rebuilds memoised subtrees, which is what live font switching needs.
    fn sync_runtime_font(&mut self, tx: &mut Tx) {
        let fonts = &self.dash.settings.fonts;
        if self.font_applied.as_ref() != Some(fonts) {
            let (sans, mono) = crate::theme::runtime_font_families(fonts);
            tx.set_font_families(sans, mono);
            self.font_applied = Some(fonts.clone());
        }
    }

    pub fn on_confirm_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        ev.key == Key::Enter && ev.mods.cmd && self.on_key(ev, tx)
    }

    pub fn on_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if self.show_errors
            || self.show_keys
            || self.leaving
            || self.keyring.removing.is_some()
            || self.is_choosing()
        {
            return false;
        }
        if ev.key == Key::Enter && ev.mods.cmd {
            if let Some(form) = &self.create {
                if form.review.is_some() {
                    self.confirm_create()
                } else {
                    self.review_create()
                }
            } else if self.plan.is_some() {
                self.confirm_plan();
            } else if self.many.is_some() {
                self.plan_many();
            } else if self.split.is_some() {
                self.plan_split();
            } else if self.pulls.merge.is_some() {
                self.plan_merge();
            } else if self.has_pull_dialog() {
                self.plan_pull();
            } else if self.review.is_some() {
                self.send_review(tx);
            } else if self.submit.is_some() {
                self.confirm_submit();
            } else if self.delete.is_some() {
                self.confirm_delete();
            } else if self.screen == Screen::Accounts && self.keyring.flow.is_some() {
                self.flow_next(tx);
            } else if self.screen == Screen::Review && self.compose.is_some() {
                self.add_to_draft();
                tx.focus("diff", false);
            } else if self.screen == Screen::Review {
                self.open_submit();
            } else if self.screen == Screen::Query && !tx.focus_within("detail") {
                self.run_query();
            } else if matches!(
                self.screen,
                Screen::Work | Screen::Item | Screen::Sprint | Screen::Query
            ) {
                if tx.focus_within("comment-new") {
                    self.plan_comment();
                    return true;
                }
                if tx.focus_within("comment-edit") {
                    self.plan_edit_comment();
                    return true;
                }
                self.writing_in = EDIT_KEYS.into_iter().find(|key| tx.focus_within(key));
                self.open_review();
            } else {
                return false;
            }
            return true;
        }
        if ev.is_command('k') && !ev.mods.shift {
            if self.palette.is_some() {
                self.close_palette(tx);
            } else if !self.has_dialog() {
                self.open_palette(tx);
            }
            return true;
        }
        if self.has_dialog() {
            return false;
        }
        if self.work_filter.open
            && ev.key == Key::Escape
            && self.open_menu.is_none()
            && !self.work_filter.assignee_pick.is_open()
            && !self.work_filter.tag_pick.is_open()
        {
            self.close_work_filter();
            return true;
        }
        if ev.is_command('p') && !ev.mods.shift {
            self.open_switcher(tx);
            return true;
        }
        if self.switcher.is_open() {
            return false;
        }
        if ev.is_command('0') {
            self.choose_project(ALL_PROJECTS);
            self.focus_screen(tx);
            return true;
        }
        let reload = ev.key == Key::Function(5)
            && !(ev.mods.cmd || ev.mods.alt || ev.mods.ctrl || ev.mods.shift);
        if reload || ev.is_command('r') && !ev.mods.shift {
            self.sync_now();
            return true;
        }
        if self.open_menu == Some(BELL) && ev.key == Key::Escape {
            self.open_menu = None;
            tx.focus(BELL, true);
            return true;
        }
        if ev.is_command('n') && ev.mods.shift {
            self.flip_bell(tx);
            return true;
        }
        if ev.is_command('c') && ev.mods.shift {
            self.copy_link(tx);
            return true;
        }
        for (digit, screen) in [
            ('1', Screen::Home),
            ('2', Screen::Work),
            ('3', Screen::Inbox),
            ('4', Screen::Sprint),
            ('5', Screen::Query),
        ] {
            if ev.is_command(digit) {
                self.show(screen, tx);
                return true;
            }
        }
        let plain = !ev.mods.cmd && !ev.mods.alt && !ev.mods.ctrl && !tx.text_focused();
        if plain && ev.key == Key::Text("?".into()) {
            self.open_menu = None;
            self.show_keys = true;
            return true;
        }
        if plain
            && ev.key == Key::Text("x".into())
            && self.can_write()
            && matches!(self.screen, Screen::Work | Screen::Sprint | Screen::Query)
        {
            if let Some(key) = self.selected.clone() {
                self.flip_mark(&key);
            }
            return true;
        }
        if self.screen == Screen::Accounts {
            return self.on_accounts_key(ev, tx);
        }
        if self.screen == Screen::Home {
            return self.on_home_key(ev, tx);
        }
        if self.screen == Screen::Sprint && self.on_board_key(ev, tx) {
            return true;
        }
        if self.screen == Screen::Item && self.on_item_key(ev, tx) {
            return true;
        }
        if plain && ev.key == Key::Text("/".into()) {
            match self.screen {
                Screen::Work => tx.focus(SEARCH_KEY, true),
                Screen::Inbox => tx.focus(PR_SEARCH_KEY, true),
                Screen::Query => tx.focus("query-search", true),
                _ => return false,
            }
            return true;
        }
        if self.screen != Screen::Review {
            return false;
        }
        if ev.key == Key::Escape && self.compose.is_some() {
            self.keep_compose();
            tx.focus("diff", false);
            return true;
        }
        if self.on_review_key(ev, tx) || self.diff.key(ev, tx) {
            return true;
        }
        if ev.key == Key::Escape && self.open_menu.is_none() {
            self.go_back(tx);
            return true;
        }
        false
    }

    pub fn unsent(&self) -> Vec<String> {
        let count = |n: usize, one: &str, many: &str| {
            (n > 0).then(|| format!("{n} {}", if n == 1 { one } else { many }))
        };
        [
            count(
                self.edited_keys().len(),
                "work item with unsent changes",
                "work items with unsent changes",
            ),
            count(
                self.unsent_reviews(),
                "review with unsent comments or a vote",
                "reviews with unsent comments or a vote",
            ),
            count(
                self.creations.len() + usize::from(self.create.is_some()),
                "new item that is not created",
                "new items that are not created",
            ),
            count(
                self.splits.len() + usize::from(self.split.is_some()),
                "breakdown that is not created",
                "breakdowns that are not created",
            ),
            count(
                self.comments
                    .values()
                    .filter(|c| !c.text.text.trim().is_empty() || c.edit.is_some())
                    .count(),
                "comment that is not sent",
                "comments that are not sent",
            ),
            count(
                usize::from(self.kept_pull().is_some()),
                "pull request that is not created",
                "pull requests that are not created",
            ),
            count(
                usize::from(self.is_sending()),
                "write that is being sent",
                "writes that are being sent",
            ),
            count(
                usize::from(
                    self.keyring
                        .flow
                        .as_ref()
                        .is_some_and(|f| !f.token.is_empty()),
                ),
                "account that is not saved",
                "accounts that are not saved",
            ),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    pub fn may_leave(&mut self) -> bool {
        self.save_drafts();
        if let Some(flush) = &self.dash.flusher {
            flush();
        }
        self.leaving = !self.unsent().is_empty();
        !self.leaving
    }

    pub fn tick(&mut self, now: f64, tx: &mut Tx) -> bool {
        self.sync_runtime_font(tx);
        self.tick_choosers();
        self.tick_pr_contributors();
        self.tick_work_people();
        self.tick_shots(tx);
        self.tick_home(tx);
        self.tick_live(tx);
        self.tick_agent(tx);
        self.tick_drafts(now, tx);
        self.tick_widths(now, tx);
        self.tick_notice(now, tx)
    }

    fn tick_notice(&mut self, now: f64, tx: &mut Tx) -> bool {
        let stay = if self.notice_act().is_some() {
            20.0
        } else {
            8.0
        };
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

    fn on_item_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if ev.is_command('[') {
            self.follow_back();
            return true;
        }
        if ev.mods.cmd || ev.mods.alt || ev.mods.ctrl {
            return false;
        }
        let main = format!("item-main-{}", self.selected.as_deref().unwrap_or_default());
        match &ev.key {
            Key::Escape if !self.trail.is_empty() => self.follow_back(),
            Key::Escape => self.go_back(tx),
            Key::Text(t) if t == "j" => self.step_item(true),
            Key::Text(t) if t == "k" => self.step_item(false),
            Key::PageDown => tx.scroll_page(main, 1),
            Key::PageUp => tx.scroll_page(main, -1),
            _ => return false,
        }
        true
    }
}

fn haystack(item: &WorkItem) -> String {
    format!("{} {} {}", item.title, item.assigned_to, item.kind).to_lowercase()
}

fn stub(target: &ItemRef) -> WorkItem {
    WorkItem {
        org: target.org.clone(),
        project: target.project.clone(),
        account: target.account.clone(),
        id: target.id,
        rev: 0,
        kind: target.kind.clone(),
        title: target.title.clone(),
        state: target.state.clone(),
        assigned_to: target.assigned_to.clone(),
        iteration: String::new(),
        area: String::new(),
        tags: String::new(),
        priority: None,
        created: String::new(),
        changed: String::new(),
        description_html: String::new(),
        acceptance_html: String::new(),
        remaining_work: target.remaining,
        original_estimate: None,
        start_date: None,
        finish_date: None,
    }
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

fn local_clock() -> String {
    clock_of(xtstack_core::dates::now())
}

fn project_choices(
    known: &[Project],
    items: &[WorkItem],
    prs: &[PullRequest],
) -> Vec<ProjectChoice> {
    let mut found: BTreeMap<(String, String), ProjectChoice> = BTreeMap::new();
    let all = known
        .iter()
        .map(|p| (&p.org, &p.project, &p.account))
        .chain(items.iter().map(|i| (&i.org, &i.project, &i.account)))
        .chain(prs.iter().map(|p| (&p.org, &p.project, &p.account)));
    for (org, project, account) in all.filter(|(_, project, _)| !project.is_empty()) {
        let choice = found
            .entry((org.to_lowercase(), project.to_lowercase()))
            .or_insert_with(|| ProjectChoice {
                org: org.clone(),
                project: project.clone(),
                accounts: Vec::new(),
            });
        if !choice.accounts.contains(account) {
            choice.accounts.push(account.clone());
        }
    }
    found.into_values().collect()
}

pub fn plan_gaps(item: &WorkItem) -> Vec<&'static str> {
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

pub fn parse_target(query: &str) -> Option<(Option<String>, u32)> {
    if let Ok(id) = query.trim_start_matches('#').parse() {
        return Some((None, id));
    }
    let rest = query.strip_prefix("https://dev.azure.com/")?;
    let mut parts = rest.split(['/', '?', '#']);
    let org = parts.next()?.to_owned();
    let mut parts = parts.skip_while(|p| *p != "_workitems").skip(1);
    let id = parts.find_map(|p| p.parse().ok())?;
    Some((Some(org), id))
}

fn encode(part: &str) -> String {
    part.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

pub fn item_url(item: &WorkItem) -> String {
    format!(
        "https://dev.azure.com/{}/{}/_workitems/edit/{}",
        encode(&item.org),
        encode(&item.project),
        item.id
    )
}

pub fn repo_url(org: &str, project: &str, repo: &str, rest: &str) -> String {
    format!(
        "https://dev.azure.com/{}/{}/_git/{}/{rest}",
        encode(org),
        encode(project),
        encode(repo)
    )
}

pub fn pr_url(pr: &PullRequest) -> String {
    format!(
        "https://dev.azure.com/{}/{}/_git/{}/pullrequest/{}",
        encode(&pr.org),
        encode(&pr.project),
        encode(&pr.repo),
        pr.id
    )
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
    let months = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let Some(time) = xtstack_core::dates::local(iso) else {
        return iso.to_owned();
    };
    let Some(month) = months.get(time.month.saturating_sub(1) as usize) else {
        return iso.to_owned();
    };
    match iso.get(11..) {
        Some(_) => format!(
            "{:02} {month} {:02}:{:02}",
            time.day, time.hour, time.minute
        ),
        None => format!("{:02} {month}", time.day),
    }
}
