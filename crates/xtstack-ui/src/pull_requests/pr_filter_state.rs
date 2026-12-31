use std::collections::{BTreeMap, BTreeSet};

use rune::{Key, KeyEvent, TextEdit, Tx};
use xtstack_core::connectors::provider::{org_name, parse_page};
use xtstack_core::model::{PrStatus, PullRequest, ThreadStatus, Vote};

use crate::app::{App, Screen, vote_label};
use crate::shell::urls::encode;

pub const PR_SEARCH_KEY: &str = "pr-search";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Mine,
    Active,
    Completed,
}

pub const TABS: [Tab; 3] = [Tab::Mine, Tab::Active, Tab::Completed];

/// Newest updated PR first, everywhere a PR list is ordered. Stable ties by id then org/repo.
fn by_latest_update(prs: &[PullRequest], a: usize, b: usize) -> std::cmp::Ordering {
    let newest = |index: usize| xtstack_core::dates::millis(prs[index].last_updated()).unwrap_or_default();
    newest(b)
        .cmp(&newest(a))
        .then_with(|| prs[a].id.cmp(&prs[b].id))
        .then_with(|| prs[a].org.cmp(&prs[b].org))
        .then_with(|| prs[a].repo.cmp(&prs[b].repo))
}

/// The order of a chosen column, with the latest update first for equal values.
fn by_column(prs: &[PullRequest], a: usize, b: usize, column: &str, down: bool) -> std::cmp::Ordering {
    let (x, y) = (&prs[a], &prs[b]);
    let words = |one: &str, other: &str| one.to_lowercase().cmp(&other.to_lowercase());
    let status = |pr: &PullRequest| (crate::widgets::controls::PrPhase::of(pr.status, pr.draft, pr.auto_complete).label(), pr.conflicts);
    let threads = |pr: &PullRequest| pr.threads_loaded.then_some(pr.open_threads);
    let contributor = |pr: &PullRequest| if pr.contributors_loaded { pr.main_contributor.to_lowercase() } else { String::new() };
    let vote = |pr: &PullRequest| pr.my_vote.filter(|v| *v != Vote::NoVote).map_or("", vote_label);
    let order = match column {
        "org" => words(&x.org, &y.org),
        "id" => x.id.cmp(&y.id),
        "title" => words(&x.title, &y.title),
        "repo" => words(&x.repo, &y.repo),
        "author" => words(&x.author, &y.author),
        "contributor" => contributor(x).cmp(&contributor(y)),
        "target" => words(&x.target_branch, &y.target_branch),
        "status" => status(x).cmp(&status(y)),
        "vote" => vote(x).cmp(vote(y)),
        "threads" => threads(x).cmp(&threads(y)),
        _ => by_latest_update(prs, b, a),
    };
    (if down { order.reverse() } else { order }).then_with(|| by_latest_update(prs, a, b))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Wanted {
    pub(crate) org: Option<String>,
    pub(crate) repo: Option<String>,
    pub(crate) id: u32,
}

impl Wanted {
    pub(crate) fn parse(word: &str) -> Option<Wanted> {
        if let Ok(id) = word.trim_start_matches('!').parse() {
            return Some(Wanted { org: None, repo: None, id });
        }
        if let Some((org, id, true)) = parse_page(word) {
            return Some(Wanted { org: Some(org), repo: None, id });
        }
        let rest = word.strip_prefix("https://")?.split(['?', '#']).next()?;
        let parts: Vec<&str> = rest.split('/').collect();
        let at = parts.iter().position(|p| p.eq_ignore_ascii_case("pullrequest"))?;
        let id = parts.get(at + 1)?.parse().ok()?;
        let org = if parts[0].eq_ignore_ascii_case("dev.azure.com") {
            (*parts.get(1)?).to_owned()
        } else {
            parts[0].split('.').next()?.to_owned()
        };
        Some(Wanted { org: Some(org), repo: at.checked_sub(1).and_then(|r| parts.get(r)).map(|r| (*r).to_owned()), id })
    }

    fn is(&self, pr: &PullRequest) -> bool {
        let same = |want: &Option<String>, have: &str| {
            want.as_ref().is_none_or(|w| w.eq_ignore_ascii_case(have) || w.eq_ignore_ascii_case(&encode(have)))
        };
        pr.id == self.id && same(&self.org, &pr.org) && same(&self.repo, &pr.repo)
    }

    pub(crate) fn name(&self) -> String {
        match (&self.org, &self.repo) {
            (Some(org), Some(repo)) => format!("{org}/{repo} {}", self.id),
            (Some(org), None) => format!("{} {}", org_name(org), self.id),
            _ => self.id.to_string(),
        }
    }
}

pub(crate) fn key_for(pr: &PullRequest) -> String {
    format!("{}/{}/{}", pr.org, pr.repo, pr.id)
}

/// The pull-request status flags that can be filtered in the pull request list.
const ACTIVE_STATUS_OPTIONS: [&str; 3] = ["Draft", "Auto-complete", "Merge conflicts"];
const COMPLETED_STATUS_OPTIONS: [&str; 1] = ["Completed"];

pub fn pr_status_choices(tab: Tab) -> &'static [&'static str] {
    match tab {
        Tab::Mine | Tab::Active => &ACTIVE_STATUS_OPTIONS,
        Tab::Completed => &COMPLETED_STATUS_OPTIONS,
    }
}

pub fn pr_status_allowed(tab: Tab, status: &str) -> bool {
    pr_status_choices(tab).contains(&status)
}

fn any_value(want: &BTreeSet<String>, have: &str) -> bool {
    want.is_empty() || want.iter().any(|value| value.eq_ignore_ascii_case(have))
}

fn replace_one(set: &mut BTreeSet<String>, value: Option<String>) {
    set.clear();
    if let Some(value) = value.filter(|value| !value.trim().is_empty()) {
        set.insert(value);
    }
}

fn toggle_one(set: &mut BTreeSet<String>, value: &str, choices: &[String]) {
    let value = value.trim();
    if value.is_empty() {
        return;
    }
    if let Some(existing) = set.iter().find(|have| have.eq_ignore_ascii_case(value)).cloned() {
        set.remove(&existing);
        return;
    }
    let value = choices.iter().find(|have| have.eq_ignore_ascii_case(value)).cloned().unwrap_or_else(|| value.to_owned());
    set.insert(value);
}

pub fn pr_has_status(pr: &PullRequest, status: &str) -> bool {
    match status {
        "Draft" => pr.status == PrStatus::Active && pr.draft,
        "Auto-complete" => pr.status == PrStatus::Active && pr.auto_complete,
        "Merge conflicts" => pr.status == PrStatus::Active && pr.conflicts,
        "Completed" => pr.status == PrStatus::Completed,
        "Abandoned" => pr.status == PrStatus::Abandoned,
        _ => false,
    }
}

pub fn is_open(status: ThreadStatus) -> bool {
    matches!(status, ThreadStatus::Active | ThreadStatus::Pending)
}

impl App {
    pub fn is_mine(&self, pr: &PullRequest) -> bool {
        self.accounts.iter().any(|a| a.display_name == pr.author || a.sign_in_name == pr.author)
    }

    pub fn holds_mine(&self, pr: &PullRequest) -> bool {
        self.is_mine(pr) || self.dash.holds.contains(&key_for(pr))
    }

    pub fn in_tab(&self, pr: &PullRequest, tab: Tab) -> bool {
        if !self.in_project(&pr.org, &pr.project) || self.guests.iter().any(|g| g.id == pr.id && g.org.eq_ignore_ascii_case(&pr.org)) {
            return false;
        }
        match tab {
            Tab::Mine => pr.status == PrStatus::Active && self.holds_mine(pr),
            Tab::Active => pr.status == PrStatus::Active,
            Tab::Completed => pr.status == PrStatus::Completed,
        }
    }

    pub fn tab_count(&self, tab: Tab) -> usize {
        self.prs.iter().filter(|p| self.in_tab(p, tab)).count()
    }

    /// What the list count is out of: the open tab, or every loaded pull request while searching.
    pub fn prs_searched(&self) -> usize {
        if self.pr_search.text.trim().is_empty() {
            self.tab_count(self.tab)
        } else {
            self.prs.iter().filter(|p| self.in_project(&p.org, &p.project)).count()
        }
    }

    fn pr_matches_person_filters(&self, pr: &PullRequest) -> bool {
        any_value(&self.pr_repos, &pr.repo)
            && any_value(&self.pr_creators, &pr.author)
            && any_value(&self.pr_contributors, &pr.main_contributor)
    }

    pub(crate) fn pr_matches_without_contributor(&self, pr: &PullRequest) -> bool {
        any_value(&self.pr_repos, &pr.repo)
            && any_value(&self.pr_creators, &pr.author)
            && (self.pr_statuses.is_empty() || self.pr_statuses.iter().any(|status| pr_has_status(pr, status)))
    }

    fn pr_matches_filters(&self, pr: &PullRequest) -> bool {
        self.pr_matches_person_filters(pr)
            && (self.pr_statuses.is_empty() || self.pr_statuses.iter().any(|status| pr_has_status(pr, status)))
    }

    pub fn pr_status_choices(&self) -> &'static [&'static str] {
        pr_status_choices(self.tab)
    }

    pub fn pr_status_count(&self, status: &str) -> usize {
        self.prs
            .iter()
            .filter(|pr| {
                self.in_tab(pr, self.tab)
                    && self.in_project(&pr.org, &pr.project)
                    && self.pr_matches_person_filters(pr)
                    && pr_has_status(pr, status)
            })
            .count()
    }

    pub fn pr_repo_choices(&self) -> Vec<String> {
        let mut found = BTreeMap::new();
        for pr in &self.prs {
            if self.in_project(&pr.org, &pr.project) && !pr.repo.trim().is_empty() {
                found.entry(pr.repo.to_lowercase()).or_insert_with(|| pr.repo.clone());
            }
        }
        found.into_values().collect()
    }

    pub fn pr_creator_choices(&self) -> Vec<String> {
        let mut found = BTreeMap::new();
        for pr in &self.prs {
            if self.in_project(&pr.org, &pr.project) && !pr.author.trim().is_empty() {
                found.entry(pr.author.to_lowercase()).or_insert_with(|| pr.author.clone());
            }
        }
        found.into_values().collect()
    }

    pub fn pr_contributor_choices(&self) -> Vec<String> {
        let mut found = BTreeMap::new();
        for pr in &self.prs {
            if self.in_tab(pr, self.tab)
                && self.in_project(&pr.org, &pr.project)
                && pr.contributors_loaded
                && !pr.main_contributor.trim().is_empty()
            {
                found.entry(pr.main_contributor.to_lowercase()).or_insert_with(|| pr.main_contributor.clone());
            }
        }
        found.into_values().collect()
    }

    pub fn pr_filtered(&self) -> bool {
        !self.pr_repos.is_empty() || !self.pr_creators.is_empty() || !self.pr_contributors.is_empty() || !self.pr_statuses.is_empty()
    }

    pub fn set_pr_repo(&mut self, repo: Option<String>) {
        replace_one(&mut self.pr_repos, repo);
        self.open_menu = None;
        self.pr_repo_pick.close();
        self.refilter_prs();
    }

    pub fn set_pr_creator(&mut self, creator: Option<String>) {
        replace_one(&mut self.pr_creators, creator);
        self.open_menu = None;
        self.pr_creator_pick.close();
        self.refilter_prs();
    }

    pub fn set_pr_contributor(&mut self, contributor: Option<String>) {
        replace_one(&mut self.pr_contributors, contributor);
        self.open_menu = None;
        self.pr_contributor_pick.close();
        self.refilter_prs();
    }

    pub fn toggle_pr_repo(&mut self, repo: &str) {
        let choices = self.pr_repo_choices();
        toggle_one(&mut self.pr_repos, repo, &choices);
        self.open_menu = None;
        self.refilter_prs();
    }

    pub fn toggle_pr_creator(&mut self, creator: &str) {
        let choices = self.pr_creator_choices();
        toggle_one(&mut self.pr_creators, creator, &choices);
        self.open_menu = None;
        self.refilter_prs();
    }

    pub fn toggle_pr_contributor(&mut self, contributor: &str) {
        let choices = self.pr_contributor_choices();
        toggle_one(&mut self.pr_contributors, contributor, &choices);
        self.open_menu = None;
        self.refilter_prs();
    }

    pub fn clear_pr_repos(&mut self) {
        self.pr_repos.clear();
        self.open_menu = None;
        self.refilter_prs();
    }

    pub fn clear_pr_creators(&mut self) {
        self.pr_creators.clear();
        self.open_menu = None;
        self.refilter_prs();
    }

    pub fn clear_pr_contributors(&mut self) {
        self.pr_contributors.clear();
        self.open_menu = None;
        self.refilter_prs();
    }

    pub fn toggle_pr_status(&mut self, status: &str) {
        if !pr_status_allowed(self.tab, status) {
            return;
        }
        let status = status.to_owned();
        if !self.pr_statuses.remove(&status) {
            self.pr_statuses.insert(status);
        }
        self.refilter_prs();
    }

    pub fn set_pr_status(&mut self, status: Option<String>) {
        self.pr_statuses.clear();
        if let Some(status) = status.filter(|status| pr_status_allowed(self.tab, status)) {
            self.pr_statuses.insert(status);
        }
        self.open_menu = None;
        self.refilter_prs();
    }

    pub fn clear_pr_filters(&mut self) {
        self.pr_repos.clear();
        self.pr_creators.clear();
        self.pr_contributors.clear();
        self.pr_statuses.clear();
        self.open_menu = None;
        self.pr_repo_pick.close();
        self.pr_creator_pick.close();
        self.pr_contributor_pick.close();
        self.refilter_prs();
    }

    pub(crate) fn keep_pr_filters(&mut self) {
        let repos = self.pr_repo_choices();
        self.pr_repos.retain(|want| repos.iter().any(|have| have.eq_ignore_ascii_case(want)));
        let creators = self.pr_creator_choices();
        self.pr_creators.retain(|want| creators.iter().any(|have| have.eq_ignore_ascii_case(want)));
        let contributors = self.pr_contributor_choices();
        if !contributors.is_empty() {
            self.pr_contributors.retain(|want| contributors.iter().any(|have| have.eq_ignore_ascii_case(want)));
        }
        self.pr_statuses.retain(|status| pr_status_allowed(self.tab, status));
    }

    pub fn refilter_prs(&mut self) {
        let old: Vec<String> = self.pr_visible.iter().filter(|&&i| i < self.prs.len()).map(|&i| self.pr_key(i)).collect();
        let picked = self.picked_pr();
        let text = self.pr_search.text.trim().to_lowercase();
        let words: Vec<&str> = text.split([' ', ',', ';', '\n', '\t']).filter(|w| !w.is_empty()).collect();
        let wanted: Option<Vec<Wanted>> = words.iter().map(|w| Wanted::parse(w)).collect::<Option<Vec<_>>>().filter(|w| !w.is_empty());
        self.pr_missing.clear();
        if let Some(wanted) = wanted {
            self.pr_visible.clear();
            for want in &wanted {
                let found: Vec<usize> = (0..self.prs.len()).filter(|&i| want.is(&self.prs[i])).collect();
                if found.is_empty() {
                    self.pr_missing.push(want.name());
                }
                for index in found {
                    if !self.pr_visible.contains(&index) {
                        self.pr_visible.push(index);
                    }
                }
            }
            self.order_prs();
            return self.pr_selection(old, picked);
        } else {
            let hit = |pr: &PullRequest| {
                if text.is_empty() {
                    return self.in_tab(pr, self.tab) && self.pr_matches_filters(pr);
                }
                self.in_project(&pr.org, &pr.project)
                    && self.pr_matches_filters(pr)
                    && format!("{} {} {} {} {}", pr.title, pr.repo, pr.author, pr.main_contributor, pr.id).to_lowercase().contains(&text)
            };
            self.pr_visible = (0..self.prs.len()).filter(|&i| hit(&self.prs[i])).collect();
            self.order_prs();
        }
        self.pr_selection(old, picked);
    }

    fn order_prs(&mut self) {
        let (prs, sort) = (&self.prs, &self.pr_sort);
        self.pr_visible.sort_by(|&a, &b| match sort {
            Some((column, down)) => by_column(prs, a, b, column, *down),
            None => by_latest_update(prs, a, b),
        });
    }

    pub fn sort_prs(&mut self, column: &str, down: bool) {
        self.pr_sort = Some((column.to_owned(), down));
        self.order_prs();
    }

    pub fn set_tab(&mut self, tab: Tab) {
        self.tab = tab;
        self.pr_search = TextEdit::new("");
        if tab == Tab::Mine {
            self.pr_creators.clear();
            self.pr_creator_pick.close();
        }
        let contributors = self.pr_contributor_choices();
        let before = self.pr_contributors.len();
        self.pr_contributors.retain(|want| contributors.iter().any(|have| have.eq_ignore_ascii_case(want)));
        if self.pr_contributors.len() != before {
            self.pr_contributor_pick.close();
        }
        self.pr_statuses.retain(|status| pr_status_allowed(self.tab, status));
        self.fresh_table(Screen::PrList);
        self.refilter_prs();
    }

    pub fn search_prs_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        match ev.key {
            Key::Down | Key::Enter if !ev.mods.cmd => {
                match self.pr_visible.as_slice() {
                    [only] if ev.key == Key::Enter => {
                        let key = self.pr_key(*only);
                        self.open_pr_key(&key);
                    }
                    _ => {}
                }
                self.focus_screen(tx);
            }
            Key::Escape if !self.pr_search.text.is_empty() => {
                self.pr_search.amend_text("");
                self.refilter_prs();
            }
            Key::Escape => self.focus_screen(tx),
            _ => return false,
        }
        true
    }
}
