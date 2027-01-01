use rune::{Key, KeyEvent, TextEdit, Tx};
use xtstack_core::connectors::provider::{Provider, item_name, org_name, place_name};
use xtstack_core::data::read_dispatch::Read;
use xtstack_core::model::{ItemSet, Project, PullRequest};
use xtstack_core::work_items::search_items::{Link, Matches};

use crate::app::{App, Mode, Screen};
use crate::data::read_queue_state::Want;
use crate::shell::urls::{any_link, repo_name};

pub const PALETTE_KEY: &str = "palette-text";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    NewPull,
    Refresh,
    Switch,
    CloseTab,
    NextTab,
    BackTab,
    TabLeft,
    TabRight,
    Review,
    Submit,
    Edited,
    MarkAll,
    ChangeMarked,
    BreakDown,
    StartTask,
    Resolve,
    CopyLink,
    Accounts,
    Settings,
    Theme,
    Keys,
}

impl Command {
    pub fn name(self) -> &'static str {
        match self {
            Command::NewPull => "New pull request",
            Command::Refresh => "Sync now",
            Command::Switch => "Open a project in a tab",
            Command::CloseTab => "Close the tab",
            Command::NextTab => "Next tab",
            Command::BackTab => "Previous tab",
            Command::TabLeft => "Move the tab left",
            Command::TabRight => "Move the tab right",
            Command::Review => "Review changes of the open item",
            Command::Submit => "Submit the open review",
            Command::Edited => "Show items with unsent changes",
            Command::MarkAll => "Select all listed rows",
            Command::ChangeMarked => "Change fields of the selected items",
            Command::BreakDown => "Break down the open item into tasks",
            Command::StartTask => "Start task",
            Command::Resolve => "Resolve the pull requests",
            Command::CopyLink => "Copy the link",
            Command::Accounts => "Accounts, tokens and projects",
            Command::Settings => "Settings",
            Command::Theme => "Change the theme",
            Command::Keys => "Show the keys",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hit {
    Go(Screen),
    Run(Command),
    Item(usize),
    Pr(usize),
    Project(String),
    Find(Link),
    Search(Project),
    FoundItem(usize),
    FoundPr(usize),
}

fn pull_line(pr: &PullRequest) -> String {
    format!("{} in {}", Provider::of(&pr.org).pull_name(), repo_name(&pr.org, &pr.repo))
}

#[derive(Default)]
pub struct Palette {
    pub text: TextEdit,
    pub at: usize,
    pub waiting: bool,
    pub found: Matches,
    pub answered: Option<String>,
    pub notes: Vec<String>,
}

const SCREENS: [(Screen, &str); 9] = [
    (Screen::Home, "Home"),
    (Screen::Work, "My work"),
    (Screen::PrList, "Pull requests"),
    (Screen::Sprint, "Sprint"),
    (Screen::Query, "Query"),
    (Screen::Board, "Board"),
    (Screen::Repos, "Repos"),
    (Screen::Runs, "Runs"),
    (Screen::Components, "Components"),
];

impl App {
    pub fn open_palette(&mut self, tx: &mut Tx) {
        self.open_menu = None;
        self.switcher.close();
        self.palette = Some(Palette::default());
        tx.focus_when_shown(PALETTE_KEY, true);
    }

    pub fn close_palette(&mut self, tx: &mut Tx) {
        self.palette = None;
        self.focus_screen(tx);
    }

    pub fn palette_hits(&self) -> Vec<(Hit, String, String)> {
        let Some(palette) = &self.palette else { return Vec::new() };
        let typed = palette.text.text.trim().to_owned();
        let words = typed.to_lowercase();
        let hit = |name: &str| words.split_whitespace().all(|w| name.to_lowercase().contains(w));
        let mut out = Vec::new();
        for (i, item) in palette.found.items.iter().enumerate() {
            out.push((
                Hit::FoundItem(i),
                format!("{} {}", item_name(&item.org, item.id), item.title),
                format!("{} in {}", item.kind, place_name(&item.org, &item.project)),
            ));
        }
        for (i, pr) in palette.found.prs.iter().enumerate() {
            out.push((Hit::FoundPr(i), format!("{} {}", pr.id, pr.title), pull_line(pr)));
        }
        let link = any_link(&typed);
        if let Some(link) = &link {
            let (org, id) = match link {
                Link::Item { org, id } | Link::Pr { org, id } => (Some(org.as_str()), *id),
                Link::Bare(id) => (None, *id),
            };
            let on = |have: &str| org.is_none_or(|o| o.eq_ignore_ascii_case(have));
            if palette.answered.as_ref() != Some(&typed) {
                let items = self.items.iter().enumerate().filter(|(_, i)| !matches!(link, Link::Pr { .. }) && i.id == id && on(&i.org));
                out.extend(items.map(|(n, i)| {
                    (
                        Hit::Item(n),
                        format!("{} {}", item_name(&i.org, i.id), i.title),
                        format!("{} in {}", i.kind, place_name(&i.org, &i.project)),
                    )
                }));
                let prs = self.prs.iter().enumerate().filter(|(_, p)| !matches!(link, Link::Item { .. }) && p.id == id && on(&p.org));
                out.extend(prs.map(|(n, p)| (Hit::Pr(n), format!("{} {}", p.id, p.title), pull_line(p))));
                let place = org.map_or("in all projects".to_owned(), |o| format!("on {}", org_name(o)));
                out.push((
                    Hit::Find(link.clone()),
                    format!("Look for {id} {place}"),
                    org.map_or("Reads your accounts".to_owned(), |o| format!("Reads {}", Provider::of(o).name())),
                ));
            }
            return out;
        }
        out.extend(
            SCREENS
                .iter()
                .filter(|(screen, _)| *screen != Screen::Components || self.mode == Mode::Demo)
                .filter(|(screen, name)| hit(name) && self.gap_on(*screen).is_none())
                .map(|(screen, name)| (Hit::Go(*screen), (*name).to_owned(), "Screen".into())),
        );
        out.extend(self.commands().into_iter().filter(|c| hit(c.name())).map(|c| (Hit::Run(c), c.name().to_owned(), "Command".into())));
        if words.chars().count() < 2 {
            return out;
        }
        out.extend(
            self.projects
                .iter()
                .filter(|p| hit(&p.id()))
                .take(4)
                .map(|p| (Hit::Project(p.id()), place_name(&p.org, &p.project), "Project".into())),
        );
        let same = |id: u32, org: &str| palette.found.items.iter().any(|i| i.id == id && i.org == org);
        let items = self.items[..self.listed]
            .iter()
            .enumerate()
            .filter(|(n, i)| {
                self.item_in_scope(*n) && words.split_whitespace().all(|w| self.haystack[*n].contains(w)) && !same(i.id, &i.org)
            })
            .take(8);
        out.extend(items.map(|(n, i)| {
            (Hit::Item(n), format!("{} {}", item_name(&i.org, i.id), i.title), format!("{} in {}", i.kind, place_name(&i.org, &i.project)))
        }));
        let prs = self
            .prs
            .iter()
            .enumerate()
            .filter(|(_, p)| self.in_project(&p.org, &p.project) && hit(&format!("{} {} {}", p.title, p.repo, p.author)))
            .take(5);
        out.extend(prs.map(|(n, p)| (Hit::Pr(n), format!("{} {}", p.id, p.title), pull_line(p))));
        if let Some(place) = self.place().filter(|_| palette.answered.as_ref() != Some(&typed)) {
            out.push((
                Hit::Search(place.clone()),
                format!("Search titles and descriptions for \u{201C}{typed}\u{201D}"),
                place_name(&place.org, &place.project),
            ));
        }
        out
    }

    fn commands(&self) -> Vec<Command> {
        let mut out = Vec::new();
        if self.can_write() && self.gap_on(Screen::PrList).is_none() {
            out.push(Command::NewPull);
        }
        if self.can_review() && matches!(self.screen, Screen::Work | Screen::Item | Screen::Sprint | Screen::Query) {
            out.push(Command::Review);
        }
        if self.screen == Screen::PrReview && self.has_review() {
            out.push(Command::Submit);
        }
        if !self.edited_keys().is_empty() {
            out.push(Command::Edited);
        }
        if matches!(self.screen, Screen::Work | Screen::Query | Screen::Sprint | Screen::PrList) {
            out.push(Command::MarkAll);
        }
        if self.can_write() && !self.marked.is_empty() {
            out.push(Command::ChangeMarked);
        }
        if self.can_write()
            && matches!(self.screen, Screen::Work | Screen::Item | Screen::Query | Screen::Sprint)
            && self.selected_index().is_some_and(|i| self.items[i].kind != "Task")
        {
            out.push(Command::BreakDown);
        }
        if let Some(first) = self.task_subjects().first() {
            out.push(if first.repo.is_some() { Command::Resolve } else { Command::StartTask });
        }
        if self.selected.is_some() || self.screen == Screen::PrReview {
            out.push(Command::CopyLink);
        }
        out.extend([Command::Refresh, Command::Switch]);
        let (at, tabs) = (self.tabs.active_at(), self.tabs.strip().len());
        for (command, fits) in [
            (Command::NextTab, tabs > 1),
            (Command::BackTab, tabs > 1),
            (Command::CloseTab, at > 0),
            (Command::TabLeft, at > 1),
            (Command::TabRight, at > 0 && at + 1 < tabs),
        ] {
            out.extend(fits.then_some(command));
        }
        out.extend([Command::Accounts, Command::Settings, Command::Theme, Command::Keys]);
        out
    }

    pub fn palette_typed(&mut self) {
        if let Some(palette) = &mut self.palette {
            palette.at = 0;
            palette.waiting = false;
            palette.found = Matches::default();
            palette.answered = None;
            palette.notes.clear();
        }
    }

    pub fn palette_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let count = self.palette_hits().len();
        let Some(palette) = &mut self.palette else { return false };
        match ev.key {
            Key::Down => palette.at = (palette.at + 1).min(count.saturating_sub(1)),
            Key::Up => palette.at = palette.at.saturating_sub(1),
            Key::Enter if !ev.mods.cmd => {
                let at = palette.at;
                self.run_hit(at, tx);
                return true;
            }
            _ => return false,
        }
        tx.scroll_into_view(format!("hit-{}", palette.at));
        true
    }

    pub fn run_hit(&mut self, at: usize, tx: &mut Tx) {
        let Some((hit, ..)) = self.palette_hits().into_iter().nth(at) else { return };
        let typed = self.palette.as_ref().map(|p| p.text.text.trim().to_owned()).unwrap_or_default();
        match hit {
            Hit::Find(link) => {
                if let Some(palette) = &mut self.palette {
                    palette.waiting = true;
                }
                self.want(Want::Open(typed), Read::Any(link));
                self.settle_palette(tx);
            }
            Hit::Search(place) => {
                if let Some(palette) = &mut self.palette {
                    palette.waiting = true;
                }
                self.want(Want::Search(typed.clone()), Read::Search { place, words: typed });
                self.settle_palette(tx);
            }
            hit => {
                let palette = self.palette.take();
                let found = palette.map(|p| p.found).unwrap_or_default();
                self.follow_hit(hit, found, tx);
            }
        }
    }

    fn follow_hit(&mut self, hit: Hit, found: Matches, tx: &mut Tx) {
        match hit {
            Hit::Go(screen) => self.show(screen, tx),
            Hit::Run(command) => self.run_command(command, tx),
            Hit::Item(index) => {
                self.open_item(index);
                self.focus_screen(tx);
            }
            Hit::Pr(index) => {
                let key = self.pr_key(index);
                self.open_pr_key(&key);
                self.focus_screen(tx);
            }
            Hit::Project(id) => {
                self.choose_project(&id);
                self.focus_screen(tx);
            }
            Hit::FoundItem(at) => {
                if let Some(item) = found.items.into_iter().nth(at) {
                    let key = self.adopt(item);
                    self.open_item_key(&key);
                    self.focus_screen(tx);
                }
            }
            Hit::FoundPr(at) => {
                if let Some(pr) = found.prs.into_iter().nth(at) {
                    let index = self.adopt_pr(pr);
                    let key = self.pr_key(index);
                    self.open_pr_key(&key);
                    self.focus_screen(tx);
                }
            }
            Hit::Find(_) | Hit::Search(_) => {}
        }
    }

    pub(crate) fn run_command(&mut self, command: Command, tx: &mut Tx) {
        match command {
            Command::NewPull => {
                self.show(Screen::PrList, tx);
                self.start_pull(tx);
            }
            Command::Refresh => self.sync_now(),
            Command::Switch => self.open_switcher(tx),
            Command::CloseTab => {
                self.close_active_tab();
                self.focus_screen(tx);
            }
            Command::NextTab | Command::BackTab => {
                self.step_tab(command == Command::NextTab);
                self.focus_screen(tx);
            }
            Command::TabLeft | Command::TabRight => self.nudge_tab(command == Command::TabRight),
            Command::Review => self.open_review(),
            Command::Submit => self.open_submit(),
            Command::Edited => {
                self.only_edited = false;
                self.show_edited();
                self.focus_screen(tx);
            }
            Command::MarkAll if !self.all_marked(self.screen) => self.flip_all_marks(self.screen),
            Command::MarkAll => {}
            Command::ChangeMarked => self.open_many(),
            Command::BreakDown => self.open_split(tx),
            Command::StartTask | Command::Resolve => self.start_task_here(),
            Command::CopyLink => self.copy_link(tx),
            Command::Accounts => self.open_accounts(tx),
            Command::Settings => self.open_settings(tx),
            Command::Theme => self.flip_theme(tx),
            Command::Keys => self.show_keys = true,
        }
    }

    pub(crate) fn found_any(&mut self, typed: &str, result: Result<Matches, String>) {
        let matches = result.unwrap_or_else(|error| Matches { notes: vec![error], ..Matches::default() });
        if let Some(palette) = self.palette.as_mut().filter(|p| p.waiting && p.text.text.trim() == typed) {
            palette.waiting = false;
            palette.at = 0;
            palette.notes.clone_from(&matches.notes);
            if matches.items.is_empty() && matches.prs.is_empty() && palette.notes.is_empty() {
                palette.notes.push("Nothing was found.".into());
            }
            palette.found = matches;
            palette.answered = Some(typed.to_owned());
        }
    }

    pub(crate) fn found_words(&mut self, typed: &str, result: Result<ItemSet, String>) {
        self.found_any(typed, result.map(|set| Matches { items: set.items, prs: Vec::new(), notes: set.notes }));
    }

    pub(crate) fn settle_palette(&mut self, tx: &mut Tx) {
        let single = self
            .palette
            .as_ref()
            .is_some_and(|p| p.answered.is_some() && any_link(&p.text.text).is_some() && p.found.items.len() + p.found.prs.len() == 1);
        if single {
            self.run_hit(0, tx);
        }
    }
}
