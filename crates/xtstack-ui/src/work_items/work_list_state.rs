use std::collections::BTreeSet;

use rune::{Key, KeyEvent, TextEdit, Tx};
use xtstack_core::connectors::provider::{Provider, item_name};
use xtstack_core::model::WorkItem;
use xtstack_kit::base::{SortDir, TableState};

use crate::app::{App, Screen, missing_plan, plan_gaps};
use crate::shell::urls::parse_target;
use crate::work_items::item_draft_state::Draft;

pub const SEARCH_KEY: &str = "search";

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

pub const FACETS: [Facet; 7] = [Facet::Account, Facet::Org, Facet::Kind, Facet::State, Facet::Sprint, Facet::Person, Facet::Tag];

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
                return item.tags.split(';').map(str::trim).filter(|t| !t.is_empty()).collect();
            }
        };
        vec![one]
    }

    pub(crate) fn fits(self, item: &WorkItem, want: &BTreeSet<String>) -> bool {
        self.of(item).into_iter().any(|value| want.contains(value))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub index: usize,
    pub depth: u32,
    pub open: Option<bool>,
}

pub(crate) fn haystack(item: &WorkItem) -> String {
    let key = if Provider::of(&item.org) == Provider::Jira { item_name(&item.org, item.id) } else { String::new() };
    format!("{} {} {} {key}", item.title, item.assigned_to, item.kind).to_lowercase()
}

impl App {
    pub(crate) fn deselect(&mut self) {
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
            (0..self.listed).filter(|&i| self.item_in_scope(i)).collect()
        };
        self.in_scope = scope.len();
        let edited = if self.only_edited { self.edited_keys() } else { BTreeSet::new() };
        self.only_edited &= !edited.is_empty();
        let pool = if target.is_some() || self.only_edited {
            (0..self.items.len()).filter(|&i| !self.deleted.contains(&self.item_key(i))).collect()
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
                    return item.id == *id && org.as_ref().is_none_or(|o| item.org.eq_ignore_ascii_case(o));
                }
                if !self.filters.iter().all(|(facet, want)| facet.fits(item, want))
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
        let before = old.iter().take_while(|&&i| i != index).filter(|i| kept.contains(i)).count();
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
        self.home == Screen::Work && self.selected_index().is_some_and(|index| !self.visible.contains(&index))
    }

    pub fn is_lookup(&self) -> bool {
        parse_target(&self.search.text.trim().to_lowercase()).is_some()
    }

    pub fn ignores_filters(&self) -> bool {
        self.is_lookup() && (!self.filters.is_empty() || self.missing_plan || self.project.is_some())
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
                if self.selected_index().is_none_or(|i| !self.visible.contains(&i))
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
        let (column, down) = self.sort.clone().unwrap_or_else(|| ("changed".to_owned(), true));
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
            Screen::PrList => self.sort_prs(column, down),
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
            Screen::PrList => &self.pr_table,
            _ => &self.table,
        }
    }

    pub fn grid_mut(&mut self, home: Screen) -> &mut TableState {
        match home {
            Screen::Sprint => &mut self.board.table,
            Screen::Query => &mut self.queries.table,
            Screen::PrList => &mut self.pr_table,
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

    pub fn nested_row(&self, home: Screen, at: usize) -> Row {
        match home {
            Screen::Sprint => self.board.rows[at],
            Screen::Query => self.queries.rows[at],
            _ => Row { index: self.visible[at], depth: 0, open: None },
        }
    }

    pub fn row_in(&self, home: Screen, at: usize) -> usize {
        self.nested_row(home, at).index
    }

    pub(crate) fn listed_at(&self, at: usize) -> Option<usize> {
        (at < self.listed_len()).then(|| self.row_in(self.home, at))
    }

    pub(crate) fn listed_position(&self, index: usize) -> Option<usize> {
        (0..self.listed_len()).find(|&at| self.listed_at(at) == Some(index))
    }

    pub fn select_item(&mut self, index: usize) {
        let key = self.item_key(index);
        if self.selected.as_ref() == Some(&key) {
            return;
        }
        self.park();
        self.draft = Some(self.parked.remove(&key).unwrap_or_else(|| Draft::new(&self.items[index])));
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
}
