//! The acts of `xtstack gui`. Each one takes the same path as the click or key it stands for, so
//! the window cannot tell an agent from the user. No act writes to a service.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use rune::Tx;
use xtstack_core::connectors::provider::place_name;
use xtstack_core::data::read_dispatch::Read;
use xtstack_core::home::home_view_model::{HomeRow, Target as Subject};
use xtstack_core::model::PullRequest;
use xtstack_core::shell::gui_protocol::{Act, Line, OpenPr, Page, Place, PrTab, Sorted, View};
use xtstack_core::work_items::search_items::{Link, Matches};
use xtstack_kit::base::diff::{LineRef, Side};
use xtstack_kit::base::{ComboboxState, SortDir};

use crate::app::{App, Screen};
use crate::data::read_queue_state::Want;
use crate::home::home_state::{group_name, row_id};
use crate::pull_requests::pr_filter_state::Tab;
use crate::pull_requests::pr_page_state::PrPage;
use crate::shell::project_scope_state::{ALL_PROJECTS, ProjectChoice};
use crate::shell::urls::any_link;
use crate::widgets::data_table;
use crate::work_items::work_list_state::{FACETS, Facet};
use xtstack_kit::controls::PrPhase;

const OFF: &str = "Agents cannot move this window. The user can turn this on in XTStack: Settings, Agents.";
const NO_PROJECT: &str = "This screen needs one project: xtstack gui project <org>/<project>.";
const ROWS: usize = 50;

/// What an act still waits for.
pub(crate) enum Due {
    Find {
        typed: String,
        item: bool,
    },
    Open(Box<Matches>),
    /// `frames` lets the Files page draw before it scrolls.
    File {
        path: String,
        line: Option<u32>,
        frames: u8,
    },
    Thread(u32),
}

#[derive(Default)]
pub struct Agent {
    due: Option<Due>,
    trouble: Option<String>,
}

fn same(one: &str, other: &str) -> bool {
    one.trim().eq_ignore_ascii_case(other.trim())
}

/// The known spelling of a value, or an error that lists the values.
fn known(what: &str, typed: &str, choices: &[String]) -> Result<String, String> {
    if let Some(found) = choices.iter().find(|have| same(have, typed)) {
        return Ok(found.clone());
    }
    const SHOWN: usize = 20;
    let mut list = choices.iter().take(SHOWN).cloned().collect::<Vec<_>>().join(", ");
    if choices.len() > SHOWN {
        list.push_str(&format!(" and {} more", choices.len() - SHOWN));
    }
    Err(if list.is_empty() {
        format!("There is no {what} to choose here.")
    } else {
        format!("There is no {what} \u{201C}{typed}\u{201D}. Choose from: {list}.")
    })
}

fn facet_name(facet: Facet) -> &'static str {
    match facet {
        Facet::Account => "account",
        Facet::Org => "org",
        Facet::Kind => "type",
        Facet::State => "state",
        Facet::Sprint => "iteration",
        Facet::Person => "assignee",
        Facet::Tag => "tag",
    }
}

fn facet_of(name: &str) -> Option<Facet> {
    let name = data_table::column_slug(name);
    match name.as_str() {
        "kind" => Some(Facet::Kind),
        "sprint" => Some(Facet::Sprint),
        "person" | "assigned-to" => Some(Facet::Person),
        "tags" => Some(Facet::Tag),
        name => FACETS.into_iter().find(|f| facet_name(*f) == name),
    }
}

/// Finds a column by its ID, its label or the last part of its field name.
fn column_of(home: Screen, typed: &str) -> Result<String, String> {
    let specs = data_table::column_specs(home);
    let wanted = data_table::column_slug(typed);
    let hit = |id: &str, label: &str| {
        same(id, typed) || data_table::column_slug(label) == wanted || id.rsplit('.').next().is_some_and(|last| same(last, typed))
    };
    if let Some((id, ..)) = specs.iter().find(|(id, label, _)| hit(id, label)) {
        return Ok(id.clone());
    }
    let names: Vec<String> = specs.iter().map(|(_, label, _)| data_table::column_slug(label)).collect();
    known("column", typed, &names)
}

fn screen_name(screen: Screen) -> &'static str {
    match screen {
        Screen::Home => "home",
        Screen::Work => "work",
        Screen::Item => "item",
        Screen::Sprint => "sprint",
        Screen::Query => "query",
        Screen::PrList => "prs",
        Screen::PrReview => "pr",
        Screen::Accounts => "accounts",
        Screen::Board => "board",
        Screen::Repos => "repos",
        Screen::Runs => "runs",
        Screen::Components => "components",
    }
}

fn is_active(pr: &PullRequest) -> bool {
    pr.status == xtstack_core::model::PrStatus::Active
}

impl App {
    /// False while the first load runs and the act needs what it brings.
    pub fn agent_ready(&self, act: &Act) -> bool {
        !self.loading
            || !self.dash.settings.agents
            || matches!(act, Act::State | Act::Show(_) | Act::Tab(_) | Act::Back | Act::OpenItem(_) | Act::OpenPr(_))
    }

    pub fn obey(&mut self, act: &Act, tx: &mut Tx) -> Result<(), String> {
        if !self.dash.settings.agents {
            return Err(OFF.into());
        }
        if *act == Act::State {
            return Ok(());
        }
        self.make_way()?;
        self.agent = Agent::default();
        match act {
            Act::State => {}
            Act::Show(place) => self.agent_show(*place, tx),
            Act::Tab(tab) => {
                if self.screen != Screen::PrList {
                    self.show(Screen::PrList, tx);
                }
                self.set_tab(match tab {
                    PrTab::Mine => Tab::Mine,
                    PrTab::Active => Tab::Active,
                    PrTab::Completed => Tab::Completed,
                });
                self.focus_screen(tx);
            }
            Act::OpenItem(typed) => self.agent_open(typed, true, tx)?,
            Act::OpenPr(typed) => self.agent_open(typed, false, tx)?,
            Act::Select(id) => self.agent_select(*id, tx)?,
            Act::Sort { column, down } => {
                let home = self.agent_list(tx)?;
                let column = column_of(home, column)?;
                if home == Screen::Sprint {
                    // Only the backlog has columns.
                    self.board.taskboard = false;
                }
                self.sort_list(home, &column, *down);
            }
            Act::Filter(pairs) => self.agent_filter(pairs, tx)?,
            Act::ClearFilters => match self.agent_list(tx)? {
                Screen::Work => self.clear_filters(),
                Screen::PrList => self.clear_pr_filters(),
                _ => return Err("Only Work and Pull requests have filters.".into()),
            },
            Act::Search(text) => match self.agent_list(tx)? {
                Screen::Work => {
                    self.search.amend_text(text);
                    self.refilter();
                }
                Screen::PrList => {
                    self.pr_search.amend_text(text);
                    self.seek_prs();
                }
                Screen::Query => {
                    self.queries.search.amend_text(text);
                    self.queries.filter_tree();
                }
                _ => return Err("The Sprint screen has no search. Use Work.".into()),
            },
            Act::Project(name) => {
                let id = self.agent_project(name)?;
                self.choose_project(&id);
                self.focus_screen(tx);
            }
            Act::Back => {
                if self.screen == Screen::Item && !self.trail.is_empty() {
                    self.follow_back();
                } else if matches!(self.screen, Screen::Item | Screen::PrReview | Screen::Accounts) {
                    self.go_back(tx);
                }
            }
            Act::Page(page) => {
                self.agent_review(tx)?;
                self.show_page(match page {
                    Page::Overview => PrPage::Overview,
                    Page::Files => PrPage::Files,
                    Page::Activity => PrPage::Activity,
                });
                self.focus_screen(tx);
            }
            Act::File { path, line } => {
                self.agent_review(tx)?;
                self.show_page(PrPage::Files);
                self.focus_screen(tx);
                self.agent.due = Some(Due::File { path: path.clone(), line: *line, frames: 0 });
            }
            Act::Thread(id) => {
                self.agent_review(tx)?;
                self.agent.due = Some(Due::Thread(*id));
            }
        }
        self.tick_agent(tx);
        Ok(())
    }

    /// Closes what is open over the screen, as Esc does. Refuses when that would lose text.
    fn make_way(&mut self) -> Result<(), String> {
        if self.is_sending() {
            return Err("XTStack sends a change now. Try again when it is done.".into());
        }
        if self.many.as_ref().is_some_and(|many| !many.is_empty()) {
            return Err("A dialog has changes for the selected items that are not sent. The user must finish or close it.".into());
        }
        if self.pulls.merge.as_ref().is_some_and(|merge| !merge.message.text.trim().is_empty()) {
            return Err("A dialog has a merge message that is not sent. The user must finish or close it.".into());
        }
        if self.runs.start.as_ref().is_some_and(|form| form.busy || !form.extra.text.trim().is_empty()) {
            return Err("A dialog has instructions for a task that did not start. The user must finish or close it.".into());
        }
        self.runs.start = None;
        self.close_plan();
        self.close_review();
        self.close_delete();
        self.close_submit();
        if self.create.as_ref().is_some_and(|form| form.review.is_some()) {
            self.back_to_create();
        }
        self.close_create();
        self.close_split();
        self.many = None;
        self.pulls.merge = None;
        self.hide_pull();
        self.palette = None;
        self.settings = None;
        self.keyring.removing = None;
        (self.show_errors, self.show_keys, self.leaving) = (false, false, false);
        self.switcher.close();
        self.choosers.values_mut().for_each(ComboboxState::close);
        for pick in [&mut self.pr_repo_pick, &mut self.pr_creator_pick, &mut self.pr_contributor_pick] {
            pick.close();
        }
        if self.work_filter.open {
            self.close_work_filter();
        }
        Ok(())
    }

    fn agent_show(&mut self, place: Place, tx: &mut Tx) {
        let screen = match place {
            Place::Home => Screen::Home,
            Place::Work => Screen::Work,
            Place::Sprint => Screen::Sprint,
            Place::Query => Screen::Query,
            Place::Prs => Screen::PrList,
            Place::Board => Screen::Board,
            Place::Repos => Screen::Repos,
            Place::Runs => Screen::Runs,
        };
        self.show(screen, tx);
        // A list opens on its last open item. A second click on the rail shows the list.
        if self.screen == Screen::Item {
            self.show(screen, tx);
        }
    }

    /// Goes from an open item or pull request back to its list, and names the list.
    fn agent_list(&mut self, tx: &mut Tx) -> Result<Screen, String> {
        match self.screen {
            Screen::Item => self.show(self.home, tx),
            Screen::PrReview => self.show(Screen::PrList, tx),
            Screen::Home | Screen::Accounts | Screen::Board | Screen::Repos | Screen::Runs | Screen::Components => {
                return Err("This screen has no table. Show one first: xtstack gui show work, sprint, query or prs.".into());
            }
            _ => {}
        }
        if matches!(self.screen, Screen::Sprint | Screen::Query) && self.project.is_none() {
            return Err(NO_PROJECT.into());
        }
        Ok(self.screen)
    }

    fn agent_review(&mut self, tx: &mut Tx) -> Result<(), String> {
        if self.open_pr.is_none() {
            return Err("No pull request is open. Open one first: xtstack gui open pr <id>.".into());
        }
        if self.screen != Screen::PrReview {
            self.show(Screen::PrReview, tx);
        }
        Ok(())
    }

    fn agent_project(&self, name: &str) -> Result<String, String> {
        if same(name, ALL_PROJECTS) {
            return Ok(ALL_PROJECTS.into());
        }
        let ids: Vec<String> = self.projects.iter().map(ProjectChoice::id).collect();
        // A place as it shows, such as `owner/repo`.
        let shown = |p: &&ProjectChoice| same(&place_name(&p.org, &p.project).replace(' ', ""), &name.replace(' ', ""));
        if let ([one], true) = (self.projects.iter().filter(shown).collect::<Vec<_>>().as_slice(), name.contains('/')) {
            return Ok(one.id());
        }
        if !name.contains('/') {
            let named: Vec<&ProjectChoice> = self.projects.iter().filter(|p| same(&p.project, name)).collect();
            match named.as_slice() {
                [one] => return Ok(one.id()),
                [] => {}
                _ => return Err(format!("{name} is in more than one organization. Use <org>/{name}.")),
            }
        }
        known("project", name, &ids)
    }

    fn agent_select(&mut self, id: u32, tx: &mut Tx) -> Result<(), String> {
        let missing = |open: &str| format!("{id} is not in this list. Open it: xtstack gui open {open} {id}.");
        if self.screen == Screen::Home {
            let is = |row: &HomeRow| match &row.target {
                Subject::Pr(key) => key.id == id,
                Subject::Item(item) => item.id == id,
            };
            let row = self.dash.view.groups.iter().flat_map(|g| &g.rows).find(|row| is(row)).map(row_id);
            self.jump_row(&row.ok_or_else(|| missing("item"))?, tx);
            return Ok(());
        }
        let home = self.agent_list(tx)?;
        if home == Screen::PrList {
            let found = self.pr_visible.iter().find(|&&i| self.prs[i].id == id).map(|&i| self.pr_key(i));
            self.pr_table.select(found.ok_or_else(|| missing("pr"))?);
        } else {
            let found = (0..self.rows_in(home)).map(|at| self.row_in(home, at)).find(|&i| self.items[i].id == id);
            self.select_item(found.ok_or_else(|| missing("item"))?);
        }
        self.focus_screen(tx);
        Ok(())
    }

    fn agent_filter(&mut self, pairs: &[(String, String)], tx: &mut Tx) -> Result<(), String> {
        let home = self.agent_list(tx)?;
        // Check every pair before the first change, so a mistake changes nothing.
        match home {
            Screen::Work => {
                let mut next: BTreeMap<Facet, BTreeSet<String>> = BTreeMap::new();
                for (name, value) in pairs {
                    let facet =
                        facet_of(name).ok_or_else(|| known("filter", name, &FACETS.map(|f| facet_name(f).to_owned())).unwrap_err())?;
                    let values = next.entry(facet).or_default();
                    if !value.trim().is_empty() {
                        values.insert(known(facet_name(facet), value, &self.choices(facet))?);
                    }
                }
                for (facet, values) in next {
                    if values.is_empty() {
                        self.filters.remove(&facet);
                    } else {
                        self.filters.insert(facet, values);
                    }
                }
                self.open_menu = None;
                self.refilter();
            }
            Screen::PrList => {
                let mut next: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
                for (name, value) in pairs {
                    let (slot, choices) = match data_table::column_slug(name).as_str() {
                        "repo" | "repository" => ("repo", self.pr_repo_choices()),
                        "creator" | "author" if self.tab == Tab::Mine => {
                            return Err(
                                "The Mine tab has only your pull requests. Use the Active or Completed tab to filter by creator.".into()
                            );
                        }
                        "creator" | "author" => ("creator", self.pr_creator_choices()),
                        "contributor" | "main-contributor" => ("contributor", self.pr_contributor_choices()),
                        "status" => ("status", self.pr_status_choices().iter().map(|s| (*s).to_owned()).collect()),
                        _ => {
                            return Err(
                                known("filter", name, &["repo", "creator", "contributor", "status"].map(str::to_owned)).unwrap_err()
                            );
                        }
                    };
                    let values = next.entry(slot).or_default();
                    if !value.trim().is_empty() {
                        values.insert(known(slot, value, &choices)?);
                    }
                }
                for (slot, values) in next {
                    *match slot {
                        "repo" => &mut self.pr_repos,
                        "creator" => &mut self.pr_creators,
                        "contributor" => &mut self.pr_contributors,
                        _ => &mut self.pr_statuses,
                    } = values;
                }
                self.open_menu = None;
                self.refilter_prs();
            }
            _ => return Err("Only Work and Pull requests have filters.".into()),
        }
        Ok(())
    }

    fn agent_open(&mut self, typed: &str, item: bool, tx: &mut Tx) -> Result<(), String> {
        let link = any_link(typed).ok_or_else(|| format!("{typed} is not an ID or the URL of an item or a pull request."))?;
        let (org, id) = match (&link, item) {
            (Link::Item { org, id }, true) | (Link::Pr { org, id }, false) => (Some(org.clone()), *id),
            (Link::Bare(id), _) => (None, *id),
            (Link::Pr { .. }, true) => return Err("This is the URL of a pull request. Use: xtstack gui open pr.".into()),
            (Link::Item { .. }, false) => return Err("This is the URL of a work item. Use: xtstack gui open item.".into()),
        };
        let on = |have: &str| org.as_ref().is_none_or(|o| o.eq_ignore_ascii_case(have));
        let mut hits: Vec<usize> = if item {
            (0..self.items.len())
                .filter(|&i| self.items[i].id == id && on(&self.items[i].org) && !self.deleted.contains(&self.item_key(i)))
                .collect()
        } else {
            (0..self.prs.len()).filter(|&i| self.prs[i].id == id && on(&self.prs[i].org)).collect()
        };
        if hits.len() > 1 {
            hits.retain(|&i| {
                if item {
                    self.in_project(&self.items[i].org, &self.items[i].project)
                } else {
                    self.in_project(&self.prs[i].org, &self.prs[i].project)
                }
            });
        }
        match hits.as_slice() {
            [index] => self.agent_enter(*index, item, tx),
            [] => {
                let typed = typed.trim().to_owned();
                self.agent.due = Some(Due::Find { typed: typed.clone(), item });
                self.want(Want::Agent(typed), Read::Any(link));
                Ok(())
            }
            _ => Err(format!("{id} is in more than one place. Use its URL.")),
        }
    }

    fn agent_enter(&mut self, index: usize, item: bool, tx: &mut Tx) -> Result<(), String> {
        if item {
            if self.screen == Screen::Home {
                let target = self.items[index].reference();
                self.open_home_item(&target, tx);
            } else {
                self.open_item(index);
                self.focus_screen(tx);
            }
            return Ok(());
        }
        let key = self.pr_key(index);
        if self.pulls.words.is_some() && self.open_key().as_ref() != Some(&key) {
            return Err("The open pull request has a title or description that is not sent. The user must finish it.".into());
        }
        if self.screen == Screen::Home {
            let target = self.prs[index].key();
            self.open_home_pr(&target, None, PrPage::Overview, tx);
        } else {
            self.open_pr_key(&key);
            self.focus_screen(tx);
        }
        Ok(())
    }

    pub(crate) fn agent_found(&mut self, typed: &str, result: Result<Matches, String>) {
        let Some(Due::Find { typed: wanted, item }) = &self.agent.due else { return };
        if wanted != typed {
            return;
        }
        let item = *item;
        self.agent.due = None;
        let mut found = match result {
            Ok(found) => found,
            Err(error) => {
                self.agent.trouble = Some(error);
                return;
            }
        };
        if item {
            found.prs.clear();
        } else {
            found.items.clear();
        }
        match found.items.len() + found.prs.len() {
            0 => self.agent.trouble = Some(found.notes.into_iter().next().unwrap_or_else(|| format!("{typed} was not found."))),
            1 => self.agent.due = Some(Due::Open(Box::new(found))),
            _ => self.agent.trouble = Some(format!("{typed} is in more than one place. Use its URL.")),
        }
    }

    /// Finishes an act when its data is there.
    pub fn tick_agent(&mut self, tx: &mut Tx) {
        let Some(due) = self.agent.due.take() else { return };
        let read = self.detail.is_some() && !self.pr_loading;
        let done = match due {
            due @ Due::Find { .. } => {
                self.agent.due = Some(due);
                Ok(())
            }
            Due::Open(found) => self.make_way().and_then(|()| {
                let Matches { items, prs, .. } = *found;
                if let Some(item) = items.into_iter().next() {
                    let key = self.adopt(item);
                    return self.index_of(&key).map_or(Ok(()), |index| self.agent_enter(index, true, tx));
                }
                prs.into_iter().next().map_or(Ok(()), |pr| {
                    let index = self.adopt_pr(pr);
                    self.agent_enter(index, false, tx)
                })
            }),
            // The user left the pull request, or its read failed: `agent_view` tells why.
            Due::File { .. } | Due::Thread(_) if self.screen != Screen::PrReview || self.pr_error.is_some() => Ok(()),
            due @ (Due::File { .. } | Due::Thread(_)) if !read => {
                self.agent.due = Some(due);
                Ok(())
            }
            Due::File { path, line, frames } if frames < 2 => {
                self.agent.due = Some(Due::File { path, line, frames: frames + 1 });
                tx.wake_after(Duration::from_millis(16));
                Ok(())
            }
            Due::File { path, line, .. } => self.agent_file(&path, line, tx),
            Due::Thread(id) if self.threads.iter().any(|t| t.id == id) => {
                self.show_thread(id, tx);
                Ok(())
            }
            due @ Due::Thread(_) if self.agent_reads_overview() => {
                self.agent.due = Some(due);
                Ok(())
            }
            Due::Thread(id) => Err(format!("This pull request has no thread {id}.")),
        };
        if let Err(error) = done {
            self.agent.trouble = Some(error);
        }
    }

    fn agent_file(&mut self, path: &str, line: Option<u32>, tx: &mut Tx) -> Result<(), String> {
        let Some(detail) = &self.detail else { return Ok(()) };
        let wanted = path.trim().trim_start_matches('/').to_lowercase();
        let paths: Vec<String> = detail.files.iter().map(|f| f.path.trim_start_matches('/').to_owned()).collect();
        let ends: Vec<usize> = (0..paths.len()).filter(|&i| paths[i].to_lowercase().ends_with(&format!("/{wanted}"))).collect();
        let file = match (paths.iter().position(|p| p.to_lowercase() == wanted), ends.as_slice()) {
            (Some(file), _) => file,
            (None, [file]) => *file,
            (None, []) => return known("changed file", path, &paths).map(drop),
            _ => return Err(format!("More than one changed file ends with {path}. Use the full path.")),
        };
        let gone = detail.files[file].new_text.is_empty();
        let (side, text) = if gone { (Side::Old, &detail.files[file].old_text) } else { (Side::New, &detail.files[file].new_text) };
        let last = text.lines().count();
        match line {
            Some(line) if line == 0 || line as usize > last => {
                return Err(format!("{} has no line {line}. The last line is {last}.", paths[file]));
            }
            Some(at) => {
                let hidden = self.diff.collapsed(file) || self.diff.row_of_line(file, side, at).is_none();
                self.diff.scroll_to_line(file, LineRef::new(side, at), tx);
                if hidden && self.diff.row_of_line(file, side, at).is_some() {
                    // The row opened just now. A scroll finds it only after the next draw.
                    self.agent.due = Some(Due::File { path: path.to_owned(), line, frames: 0 });
                    tx.wake_after(Duration::from_millis(16));
                }
            }
            None => {
                self.diff.set_collapsed(file, false);
                self.diff.scroll_to_file(file, tx);
            }
        }
        Ok(())
    }

    fn agent_reads_overview(&self) -> bool {
        self.open_key().is_some_and(|key| self.library.is_reading(&Want::Overview(key)))
    }

    fn agent_loading(&self) -> bool {
        self.loading
            || self.agent.due.is_some()
            || match self.screen {
                Screen::Home | Screen::Board | Screen::Repos => self.is_reading_home() && self.dash.data.is_none(),
                Screen::Work => self.work_filter.running,
                Screen::Item => self.selected.as_ref().is_some_and(|key| self.item_loading.contains(key)),
                Screen::Sprint => self.board.loading,
                Screen::Query => self.queries.loading || self.queries.running,
                Screen::PrList => self.is_reading_queue(),
                Screen::PrReview => self.pr_loading || self.agent_reads_overview(),
                Screen::Accounts | Screen::Runs | Screen::Components => false,
            }
    }

    /// The view after an act, or why the act did not finish.
    pub fn agent_reply(&self) -> Result<View, String> {
        match &self.agent.trouble {
            Some(trouble) if !self.agent_loading() => Err(trouble.clone()),
            _ => Ok(self.agent_view()),
        }
    }

    fn agent_line(&self, index: usize, depth: u32) -> Line {
        let item = &self.items[index];
        Line { org: item.org.clone(), id: item.id, title: item.title.clone(), state: item.state.clone(), depth }
    }

    pub fn agent_view(&self) -> View {
        let mut view = View {
            screen: screen_name(self.screen).into(),
            project: self.current_project().map(ProjectChoice::id),
            loading: self.agent_loading(),
            message: self.agent.trouble.clone(),
            dialog: self.has_dialog(),
            ..View::default()
        };
        let mut trouble = None;
        match self.screen {
            Screen::Home => {
                let rows = self.home_rows();
                let kind = |row: &HomeRow| {
                    self.dash
                        .view
                        .groups
                        .iter()
                        .find(|g| g.rows.iter().any(|r| row_id(r) == row_id(row)))
                        .map_or("", |g| group_name(g.kind))
                };
                let line = |row: &HomeRow| {
                    let (org, id) = match &row.target {
                        Subject::Pr(key) => (key.place.org.clone(), key.id),
                        Subject::Item(item) => (item.org.clone(), item.id),
                    };
                    Line { org, id, title: row.title.clone(), state: kind(row).into(), depth: 0 }
                };
                view.count = rows.len();
                view.rows = rows.iter().take(ROWS).map(|row| line(row)).collect();
                view.selected = self.chosen_row().map(|row| line(row).id);
                trouble.clone_from(&self.dash.error);
            }
            Screen::Work | Screen::Sprint | Screen::Query => {
                let home = self.screen;
                view.count = self.rows_in(home);
                view.rows = (0..view.count.min(ROWS))
                    .map(|at| {
                        let row = self.nested_row(home, at);
                        self.agent_line(row.index, row.depth)
                    })
                    .collect();
                view.selected = self.selected_index().map(|i| self.items[i].id);
                match home {
                    Screen::Work => {
                        view.search.clone_from(&self.search.text);
                        view.filters = self
                            .filters
                            .iter()
                            .map(|(facet, values)| (facet_name(*facet).to_owned(), values.iter().cloned().collect()))
                            .collect();
                        if let Some(active) = &self.work_filter.active {
                            view.filters.insert("azure-devops".into(), vec![active.clone()]);
                        }
                        trouble.clone_from(&self.work_filter.error);
                    }
                    _ if self.project.is_none() => trouble = Some(NO_PROJECT.into()),
                    Screen::Sprint => trouble.clone_from(&self.board.error),
                    _ => {
                        view.search.clone_from(&self.queries.search.text);
                        trouble = self.queries.error.clone().or_else(|| self.queries.run_error.clone());
                    }
                }
            }
            Screen::Item => {
                view.item = self.selected_index().map(|i| self.agent_line(i, 0));
                trouble = self.selected.as_ref().and_then(|key| self.item_errors.get(key).cloned());
            }
            Screen::PrList => {
                let line = |i: usize| {
                    let pr = &self.prs[i];
                    let phase = PrPhase::of(pr.status, pr.draft, pr.auto_complete).label();
                    let state = if pr.conflicts && is_active(pr) { format!("{phase}, Merge conflicts") } else { phase.to_owned() };
                    Line { org: pr.org.clone(), id: pr.id, title: pr.title.clone(), state, depth: 0 }
                };
                view.count = self.pr_visible.len();
                view.rows = self.pr_visible.iter().take(ROWS).map(|&i| line(i)).collect();
                view.selected =
                    self.picked_pr().and_then(|key| (0..self.prs.len()).find(|&i| self.pr_key(i) == key)).map(|i| self.prs[i].id);
                view.search.clone_from(&self.pr_search.text);
                for (name, values) in [
                    ("repo", &self.pr_repos),
                    ("creator", &self.pr_creators),
                    ("contributor", &self.pr_contributors),
                    ("status", &self.pr_statuses),
                ] {
                    if !values.is_empty() {
                        view.filters.insert(name.into(), values.iter().cloned().collect());
                    }
                }
            }
            Screen::PrReview => {
                view.pr = self.open_pr.as_ref().map(|pr| OpenPr {
                    org: pr.org.clone(),
                    repo: pr.repo.clone(),
                    id: pr.id,
                    title: pr.title.clone(),
                    page: match self.pulls.page {
                        PrPage::Overview => "overview",
                        PrPage::Files => "files",
                        PrPage::Activity => "activity",
                    }
                    .into(),
                    file: self
                        .detail
                        .as_ref()
                        .filter(|_| self.pulls.page == PrPage::Files)
                        .and_then(|d| d.files.get(self.diff.visible_file()))
                        .map(|f| f.path.trim_start_matches('/').to_owned()),
                    thread: self.open_thread.filter(|_| self.pulls.page == PrPage::Overview),
                });
                trouble = self.pr_error.clone().or_else(|| self.pulls.error.clone());
            }
            Screen::Accounts | Screen::Board | Screen::Repos | Screen::Runs | Screen::Components => {}
        }
        if matches!(self.screen, Screen::PrList | Screen::PrReview) {
            view.tab = Some(
                match self.tab {
                    Tab::Mine => "mine",
                    Tab::Active => "active",
                    Tab::Completed => "completed",
                }
                .into(),
            );
        }
        if matches!(self.screen, Screen::Work | Screen::Sprint | Screen::Query | Screen::PrList) {
            view.sort =
                self.grid(self.screen).sort().map(|(column, dir)| Sorted { column: column.to_owned(), desc: dir == SortDir::Descending });
        }
        view.message = view.message.or(trouble);
        view
    }

    /// The Agents switch in Settings. On asks first; off is at once.
    pub fn flip_agents(&mut self) {
        if self.dash.settings.agents {
            self.dash.settings.agents = false;
            self.keep_settings();
        } else if let Some(form) = &mut self.settings {
            form.ask_agents = true;
        }
    }

    pub fn answer_agents(&mut self, on: bool, tx: &mut Tx) {
        let Some(form) = &mut self.settings else { return };
        if !std::mem::take(&mut form.ask_agents) {
            return;
        }
        if on {
            self.dash.settings.agents = true;
            self.keep_settings();
        }
        let ring = tx.by_keys();
        tx.focus_when_shown("agents-switch", ring);
    }
}
