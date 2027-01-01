//! The open project tabs. Each tab keeps its own screen, filters, searches, selection and open item
//! or pull request. Text that is not sent is not part of a tab: it stays in the app when a tab closes.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use rune::{TextEdit, Tx};
use xtstack_core::connectors::provider::{Abilities, Provider, place_name};
use xtstack_core::storage::saved_settings::TabSettings;
use xtstack_kit::base::tabs::apply_tab_reorder;
use xtstack_kit::base::tabs::{TabDragState, next_active_after_close};
use xtstack_kit::base::{TableState, ZoomPan};

use crate::app::{App, Screen};
use crate::pull_requests::pr_filter_state::Tab;
use crate::pull_requests::pr_page_state::PrPage;
use crate::query::query_state::Queries;
use crate::shell::project_scope_state::{ALL_PROJECTS, ProjectChoice, split_id};
use crate::sprint::sprint_state::Board;
use crate::work_items::item_draft_state::Draft;
use crate::work_items::work_filter_state::WorkFilter;
use crate::work_items::work_list_state::Facet;

pub const TABS_KEY: &str = "project-tabs";
pub const TABS_SCROLL: &str = "project-tabs-scroll";

/// The key of the tab at this place in the strip. All projects is at 0.
pub fn tab_key(at: usize) -> String {
    format!("{TABS_KEY}-tab-{at}")
}

/// The pull request that was open in a tab.
struct OpenReview {
    key: String,
    page: PrPage,
    queue: Vec<String>,
}

/// What a tab shows while another tab is in front.
struct TabView {
    screen: Screen,
    home: Screen,
    base: Screen,
    from_home: bool,
    table: TableState,
    sort: Option<(String, bool)>,
    search: TextEdit,
    filters: BTreeMap<Facet, BTreeSet<String>>,
    missing_plan: bool,
    only_edited: bool,
    work_filter: WorkFilter,
    selected: Option<String>,
    origin: Option<(String, usize)>,
    trail: Vec<String>,
    item_open: bool,
    marked: BTreeSet<String>,
    board: Board,
    queries: Queries,
    tab: Tab,
    pr_repos: BTreeSet<String>,
    pr_creators: BTreeSet<String>,
    pr_contributors: BTreeSet<String>,
    pr_statuses: BTreeSet<String>,
    pr_table: TableState,
    pr_sort: Option<(String, bool)>,
    pr_search: TextEdit,
    pr_marked: BTreeSet<String>,
    chosen: Option<String>,
    opened: BTreeSet<u8>,
    zoom: ZoomPan,
    review: Option<OpenReview>,
}

impl TabView {
    fn new(screen: Screen) -> TabView {
        TabView {
            screen,
            home: if matches!(screen, Screen::Sprint | Screen::Query) { screen } else { Screen::Work },
            base: if screen == Screen::Board { Screen::Board } else { Screen::Home },
            from_home: false,
            table: TableState::new(),
            sort: None,
            search: TextEdit::new(""),
            filters: BTreeMap::new(),
            missing_plan: false,
            only_edited: false,
            work_filter: WorkFilter::default(),
            selected: None,
            origin: None,
            trail: Vec::new(),
            item_open: false,
            marked: BTreeSet::new(),
            board: Board::default(),
            queries: Queries::default(),
            tab: Tab::Mine,
            pr_repos: BTreeSet::new(),
            pr_creators: BTreeSet::new(),
            pr_contributors: BTreeSet::new(),
            pr_statuses: BTreeSet::new(),
            pr_table: TableState::new(),
            pr_sort: None,
            pr_search: TextEdit::new(""),
            pr_marked: BTreeSet::new(),
            chosen: None,
            opened: BTreeSet::new(),
            zoom: ZoomPan::new(),
            review: None,
        }
    }
}

pub struct ProjectTabs {
    /// The project tabs in the order of the strip. All projects is always before them and is not here.
    open: Vec<String>,
    active: String,
    views: HashMap<String, TabView>,
    pub drag: TabDragState,
    /// The active tab must come into view.
    reveal: bool,
    width: f32,
}

impl Default for ProjectTabs {
    fn default() -> Self {
        ProjectTabs {
            open: Vec::new(),
            active: ALL_PROJECTS.to_owned(),
            views: HashMap::new(),
            drag: TabDragState::new(),
            reveal: false,
            width: 0.0,
        }
    }
}

impl ProjectTabs {
    pub fn open(&self) -> &[String] {
        &self.open
    }

    pub fn active(&self) -> &str {
        &self.active
    }

    /// The tabs of the strip, with All projects first.
    pub fn strip(&self) -> Vec<&str> {
        std::iter::once(ALL_PROJECTS).chain(self.open.iter().map(String::as_str)).collect()
    }

    pub fn active_at(&self) -> usize {
        self.strip().iter().position(|id| *id == self.active).unwrap_or(0)
    }

    pub(crate) fn load(&mut self, saved: &TabSettings) {
        self.open.clear();
        for id in saved.open.iter().filter(|id| split_id(id).is_some()) {
            if !self.open.iter().any(|have| have.eq_ignore_ascii_case(id)) {
                self.open.push(id.clone());
            }
        }
        let active = saved.active.as_ref().and_then(|id| self.open.iter().find(|have| have.eq_ignore_ascii_case(id)));
        self.active = active.map_or(ALL_PROJECTS, String::as_str).to_owned();
        self.reveal = true;
    }

    /// A new list of work items replaces the results of a filter, also in the tabs behind.
    pub(crate) fn drop_results(&mut self) {
        self.views.values_mut().for_each(|view| view.work_filter.reset_results());
    }
}

/// The name of a tab, and the short name for a tab with little room.
pub fn tab_names(id: &str) -> (String, String) {
    split_id(id).map_or_else(
        || ("All projects".to_owned(), "All projects".to_owned()),
        |(org, project)| (place_name(org, project), project.to_owned()),
    )
}

/// What a screen needs from the service of a project. `None` when the service has it.
pub fn screen_gap(able: Abilities, screen: Screen) -> Option<&'static str> {
    match screen {
        Screen::Sprint if !able.sprints => Some("sprints"),
        Screen::Query if !able.queries => Some("saved queries that XTStack can run"),
        Screen::PrList | Screen::PrReview | Screen::Repos | Screen::Board if !able.code => Some("pull requests or repositories"),
        _ => None,
    }
}

impl App {
    /// The organization and the project of the active tab, also when the project is not loaded yet.
    pub fn scope(&self) -> Option<(&str, &str)> {
        match self.current_project() {
            Some(choice) => Some((&choice.org, &choice.project)),
            None => split_id(self.tabs.active()),
        }
    }

    /// The active tab is a project that no loaded list has.
    pub fn waits_for_project(&self) -> bool {
        self.project.is_none() && self.tabs.active() != ALL_PROJECTS
    }

    /// The service of the active tab. All projects can hold several.
    pub fn provider(&self) -> Option<Provider> {
        self.scope().map(|(org, _)| Provider::of(org))
    }

    /// The service that answers the lists of this tab, for a sentence.
    pub fn service(&self) -> &'static str {
        let mut found = self.projects.iter().map(|p| Provider::of(&p.org));
        let only = found.next().filter(|first| found.all(|other| other == *first));
        self.provider().or(only).map_or("the service", Provider::name)
    }

    /// All the projects of this tab are on Azure DevOps.
    pub(crate) fn only_azure(&self) -> bool {
        let azure = |org: &str| Provider::of(org) == Provider::AzureDevOps;
        self.scope().map_or_else(|| self.projects.iter().all(|p| azure(&p.org)), |(org, _)| azure(org))
    }

    /// The items of this tab can have hours and dates.
    pub(crate) fn has_plan(&self) -> bool {
        self.provider().is_none_or(|p| p.abilities().plan)
    }

    /// The room for the longest Jira key of this tab, with four digits.
    pub(crate) fn id_width(&self) -> f32 {
        let key = |org: &str, project: &str| if Provider::of(org) == Provider::Jira { project.chars().count() } else { 0 };
        let longest = match self.scope() {
            Some((org, project)) => key(org, project),
            None => self.projects.iter().map(|p| key(&p.org, &p.project)).max().unwrap_or(0),
        };
        if longest == 0 { 0.0 } else { ((longest + 5) as f32 * 7.4 + 18.0).min(128.0) }
    }

    pub fn gap_on(&self, screen: Screen) -> Option<&'static str> {
        screen_gap(self.provider()?.abilities(), screen)
    }

    /// The projects on a service that has what this screen needs.
    pub fn projects_for(&self, screen: Screen) -> Vec<&ProjectChoice> {
        self.projects.iter().filter(|p| screen_gap(Provider::of(&p.org).abilities(), screen).is_none()).collect()
    }

    /// Goes to the tab of a project, or opens one. The view of the old tab stays as it is.
    pub fn choose_project(&mut self, id: &str) {
        self.switcher.close();
        self.open_menu = None;
        let tab = self.tabs.open.iter().find(|have| have.eq_ignore_ascii_case(id)).cloned();
        let id = tab.or_else(|| self.project_at(id).map(|at| self.projects[at].id())).unwrap_or_else(|| ALL_PROJECTS.to_owned());
        if id != ALL_PROJECTS {
            self.recent.retain(|r| *r != id);
            self.recent.insert(0, id.clone());
        }
        self.tabs.reveal = true;
        if id == self.tabs.active {
            return;
        }
        if id != ALL_PROJECTS && !self.tabs.open.contains(&id) {
            self.tabs.open.push(id.clone());
        }
        self.enter_tab(id);
        self.keep_tabs();
    }

    fn keep_tabs(&mut self) {
        let active = (self.tabs.active != ALL_PROJECTS).then(|| self.tabs.active.clone());
        self.dash.settings.tabs = TabSettings { open: self.tabs.open.clone(), active };
        self.keep_settings();
    }

    /// The screen of a new tab: the one in front, or Work when the service does not have it.
    fn first_screen(&self, id: &str) -> Screen {
        let screen = match self.screen {
            Screen::Item | Screen::PrReview if self.from_home => self.base,
            Screen::Item => self.home,
            Screen::PrReview => Screen::PrList,
            Screen::Accounts => Screen::Home,
            screen => screen,
        };
        let able = split_id(id).map(|(org, _)| Provider::of(org).abilities());
        if able.is_some_and(|able| screen_gap(able, screen).is_some()) { Screen::Work } else { screen }
    }

    fn enter_tab(&mut self, id: String) {
        let mut next = self.tabs.views.remove(&id).unwrap_or_else(|| {
            let mut fresh = TabView::new(self.first_screen(&id));
            fresh.board.taskboard = self.board.taskboard;
            fresh
        });
        if self.screen == Screen::Home && next.screen != Screen::Home {
            self.leave_home();
        }
        self.park();
        self.draft = None;
        (self.linking, self.linker) = (None, None);
        let review = self.shut_review();
        self.trade(&mut next);
        let back = std::mem::replace(&mut next.review, review);
        let old = std::mem::replace(&mut self.tabs.active, id);
        self.tabs.views.insert(old, next);
        self.project = self.project_at(&self.tabs.active);
        self.wake_view(back);
    }

    /// Puts a view on the screen and takes the present one. Row numbers are not part of a view,
    /// because the lists can change while it waits.
    fn trade(&mut self, view: &mut TabView) {
        use std::mem::swap;
        swap(&mut self.screen, &mut view.screen);
        swap(&mut self.home, &mut view.home);
        swap(&mut self.base, &mut view.base);
        swap(&mut self.from_home, &mut view.from_home);
        swap(&mut self.table, &mut view.table);
        swap(&mut self.sort, &mut view.sort);
        swap(&mut self.search, &mut view.search);
        swap(&mut self.filters, &mut view.filters);
        swap(&mut self.missing_plan, &mut view.missing_plan);
        swap(&mut self.only_edited, &mut view.only_edited);
        swap(&mut self.work_filter, &mut view.work_filter);
        swap(&mut self.selected, &mut view.selected);
        swap(&mut self.origin, &mut view.origin);
        swap(&mut self.trail, &mut view.trail);
        swap(&mut self.item_open, &mut view.item_open);
        swap(&mut self.marked, &mut view.marked);
        swap(&mut self.board, &mut view.board);
        swap(&mut self.queries, &mut view.queries);
        // The queries on this computer belong to the app, not to a tab.
        swap(&mut self.queries.locals, &mut view.queries.locals);
        swap(&mut self.queries.saver, &mut view.queries.saver);
        swap(&mut self.tab, &mut view.tab);
        swap(&mut self.pr_repos, &mut view.pr_repos);
        swap(&mut self.pr_creators, &mut view.pr_creators);
        swap(&mut self.pr_contributors, &mut view.pr_contributors);
        swap(&mut self.pr_statuses, &mut view.pr_statuses);
        swap(&mut self.pr_table, &mut view.pr_table);
        swap(&mut self.pr_sort, &mut view.pr_sort);
        swap(&mut self.pr_search, &mut view.pr_search);
        swap(&mut self.pr_marked, &mut view.pr_marked);
        swap(&mut self.dash.chosen, &mut view.chosen);
        swap(&mut self.dash.opened, &mut view.opened);
        swap(&mut self.zoom, &mut view.zoom);
    }

    /// Closes the open pull request. Its comments, vote and text that are not sent stay in `reviews`.
    fn shut_review(&mut self) -> Option<OpenReview> {
        let key = self.open_key()?;
        let shown = self.screen == Screen::PrReview;
        let review = OpenReview { key, page: self.pulls.page, queue: std::mem::take(&mut self.queue) };
        self.forget_review();
        shown.then_some(review)
    }

    /// Builds what the view of this tab needs from the lists as they are now.
    fn wake_view(&mut self, review: Option<OpenReview>) {
        for pick in [&mut self.pr_repo_pick, &mut self.pr_creator_pick, &mut self.pr_contributor_pick] {
            pick.close();
        }
        self.visible.clear();
        self.pr_visible.clear();
        self.apply_all_table_prefs();
        match self.selected_index() {
            Some(index) => {
                let key = self.item_key(index);
                self.draft = Some(self.parked.remove(&key).unwrap_or_else(|| Draft::new(&self.items[index])));
                if self.screen == Screen::Item && !self.details.contains_key(&key) {
                    self.load_item(index);
                }
            }
            None if self.selected.is_some() => self.deselect(),
            None => {}
        }
        self.refilter();
        self.keep_pr_filters();
        self.refilter_prs();
        self.rebuild_board();
        self.queries.fill_tree();
        self.rebuild_results();
        self.resume_board();
        self.resume_queries();
        if self.work_filter.running {
            self.apply_work_filter();
        }
        self.enter_project();
        if let Some(OpenReview { key, page, queue }) = review {
            self.screen = Screen::PrList;
            let from_home = self.from_home;
            self.open_pr_key(&key);
            if self.screen == Screen::PrReview {
                (self.from_home, self.queue) = (from_home, queue);
                self.show_page(page);
            }
        }
        if matches!(self.screen, Screen::Home | Screen::Board | Screen::Repos) {
            self.visit_home()
        } else {
            self.relook()
        }
        self.need_avatars();
    }

    /// Reads the sprint or the queries when this tab shows them and has none.
    pub(crate) fn enter_project(&mut self) {
        match self.home {
            Screen::Sprint => self.open_board(),
            Screen::Query => self.open_queries(),
            _ => {}
        }
    }

    /// Closes a tab. The active tab gives its place to the next one, or to the one before it.
    pub fn close_tab(&mut self, id: &str) {
        let strip = self.tabs.strip();
        let (Some(at), len) = (strip.iter().position(|have| *have == id), strip.len()) else { return };
        if at == 0 {
            return;
        }
        if self.tabs.active == id {
            // The next tab has the number of the closed one after it is gone.
            let next = next_active_after_close(len, at, Some(at)).unwrap_or(0);
            let next = strip[if next >= at { next + 1 } else { next }].to_owned();
            self.enter_tab(next);
        }
        self.tabs.open.remove(at - 1);
        self.tabs.views.remove(id);
        self.tabs.reveal = true;
        self.keep_tabs();
    }

    pub fn close_active_tab(&mut self) {
        let id = self.tabs.active.clone();
        self.close_tab(&id);
    }

    /// The next or the previous tab of the strip. After the last one comes the first.
    pub fn step_tab(&mut self, forward: bool) {
        let strip = self.tabs.strip();
        let step = if forward { 1 } else { strip.len() - 1 };
        let next = strip[(self.tabs.active_at() + step) % strip.len()].to_owned();
        self.choose_project(&next);
    }

    /// Moves a project tab. Both numbers are places in the strip, where All projects is 0.
    pub fn move_tab(&mut self, from: usize, to: usize) {
        if let (Some(from), Some(to)) = (from.checked_sub(1), to.checked_sub(1))
            && apply_tab_reorder(&mut self.tabs.open, from, to)
        {
            self.tabs.reveal = true;
            self.keep_tabs();
        }
    }

    /// Moves the active tab one place.
    pub fn nudge_tab(&mut self, right: bool) {
        let at = self.tabs.active_at();
        self.move_tab(at, if right { at + 1 } else { at.saturating_sub(1) });
    }

    /// Shows a screen for all projects.
    pub fn show_everywhere(&mut self, screen: Screen, tx: &mut Tx) {
        self.choose_project(ALL_PROJECTS);
        if self.screen == screen { self.focus_screen(tx) } else { self.show(screen, tx) }
    }

    /// Looks for the words of this tab in all projects.
    pub fn search_everywhere(&mut self) {
        let (words, filters, missing) = (self.search.text.clone(), self.filters.clone(), self.missing_plan);
        self.choose_project(ALL_PROJECTS);
        self.go(Screen::Work);
        self.item_open = false;
        self.screen = Screen::Work;
        self.clear_filters();
        (self.search, self.filters, self.missing_plan) = (TextEdit::new(words), filters, missing);
        self.refilter();
    }

    pub(crate) fn tick_tabs(&mut self, tx: &mut Tx) {
        let resized = self.tabs.width != self.window;
        self.tabs.width = self.window;
        if std::mem::take(&mut self.tabs.reveal) || resized {
            tx.scroll_into_view_in(TABS_SCROLL, tab_key(self.tabs.active_at()));
        }
    }
}
