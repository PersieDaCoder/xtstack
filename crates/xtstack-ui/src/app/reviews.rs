use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use xtstack_core::live::{Link, Read};
use xtstack_core::model::{ChangedFile, PrDetail, PrKey, PrStatus, PullRequest, ThreadStatus, Vote};
use xtstack_core::write::{Note, NoteTarget, Receipt, Review, ReviewReport, Row as Sent, Write, WriteError};
use rune::{Key, KeyEvent, TextEdit, Tx};
use rune_kit::diff::{Annotation, DiffMode, DiffState, FileDiff, LineRef, Side};
use rune_kit::FileTree;

use super::{App, COMPOSE_KEY, PrPage, Pulls, Compose, DraftComment, FileMark, Job, Mode, Pane, Screen, Snag, Submit, Tab, Target, Want, encode, vote_label};
use std::time::Instant;
use crate::demo;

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
    let status = |pr: &PullRequest| (crate::parts::PrPhase::of(pr.status, pr.draft, pr.auto_complete).label(), pr.conflicts);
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

#[derive(Default)]
pub struct ParkedReview {
    pub drafts: Vec<DraftComment>,
    pub compose: Option<Compose>,
    pub compose_path: Option<String>,
    pub vote: Option<Vote>,
    pub read: BTreeSet<String>,
    pub pushed: BTreeSet<String>,
}

impl ParkedReview {
    fn unsent(&self) -> usize {
        self.drafts.len() + usize::from(self.compose.is_some()) + usize::from(self.vote.is_some())
    }

    fn is_empty(&self) -> bool {
        self.unsent() == 0 && self.read.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Wanted {
    org: Option<String>,
    repo: Option<String>,
    id: u32,
}

impl Wanted {
    fn parse(word: &str) -> Option<Wanted> {
        if let Ok(id) = word.trim_start_matches('!').parse() {
            return Some(Wanted { org: None, repo: None, id });
        }
        let rest = word.strip_prefix("https://")?.split(['?', '#']).next()?;
        let parts: Vec<&str> = rest.split('/').collect();
        let at = parts.iter().position(|p| p.eq_ignore_ascii_case("pullrequest"))?;
        let id = parts.get(at + 1)?.parse().ok()?;
        let org = if parts[0].eq_ignore_ascii_case("dev.azure.com") { (*parts.get(1)?).to_owned() } else { parts[0].split('.').next()?.to_owned() };
        Some(Wanted { org: Some(org), repo: at.checked_sub(1).and_then(|r| parts.get(r)).map(|r| (*r).to_owned()), id })
    }

    fn is(&self, pr: &PullRequest) -> bool {
        let same = |want: &Option<String>, have: &str| want.as_ref().is_none_or(|w| w.eq_ignore_ascii_case(have) || w.eq_ignore_ascii_case(&encode(have)));
        pr.id == self.id && same(&self.org, &pr.org) && same(&self.repo, &pr.repo)
    }

    fn name(&self) -> String {
        match (&self.org, &self.repo) {
            (Some(org), Some(repo)) => format!("{org}/{repo} {}", self.id),
            _ => self.id.to_string(),
        }
    }
}

fn key_for(pr: &PullRequest) -> String {
    format!("{}/{}/{}", pr.org, pr.repo, pr.id)
}

/// The pull-request status flags that can be filtered in the inbox.
pub const PR_STATUS_OPTIONS: [&str; 5] = ["Draft", "Auto-complete", "Merge conflicts", "Completed", "Abandoned"];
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

fn file_diff(file: &ChangedFile) -> FileDiff {
    let path = file.path.trim_start_matches('/').to_owned();
    match (file.old_text.is_empty(), file.new_text.is_empty()) {
        (true, false) => FileDiff::between(None, Some(path), "", &file.new_text),
        (false, true) => FileDiff::between(Some(path), None, &file.old_text, ""),
        _ => FileDiff::from_texts(path, &file.old_text, &file.new_text),
    }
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

    pub fn pr_news(&self, pr: &PullRequest) -> Option<&'static str> {
        self.dash.news.get(&key_for(pr)).copied()
    }

    pub fn check_state(&self, pr: &PullRequest) -> Option<&'static str> {
        self.dash.checks.get(&key_for(pr)).copied()
    }

    pub(super) fn sync_contributors(&mut self) -> bool {
        let from_home: HashMap<String, (String, u32)> = self
            .dash
            .data
            .iter()
            .flat_map(|d| &d.prs)
            .filter(|w| w.pr.contributors_loaded)
            .map(|w| (key_for(&w.pr), (w.pr.main_contributor.clone(), w.pr.main_contributor_commits)))
            .collect();
        if from_home.is_empty() {
            return false;
        }
        let mut changed = false;
        for pr in self.prs.iter_mut().chain(self.open_pr.iter_mut()) {
            let Some((name, count)) = from_home.get(&key_for(pr)) else { continue };
            if pr.contributors_loaded && pr.main_contributor == *name && pr.main_contributor_commits == *count {
                continue;
            }
            pr.main_contributor.clone_from(name);
            pr.main_contributor_commits = *count;
            pr.contributors_loaded = true;
            changed = true;
        }
        changed
    }

    pub(super) fn take_contributors(&mut self, results: Vec<(PrKey, Result<Option<(String, u32)>, String>)>) {
        for (key, result) in results {
            let name = format!("{}/{}/{}", key.place.org, key.repo, key.id);
            match result {
                Ok(found) => {
                    self.contributors_failed.remove(&name);
                    let (contributor, commits) = found.unwrap_or_default();
                    for pr in self.prs.iter_mut().chain(self.open_pr.iter_mut()) {
                        if pr.contributors_loaded || pr.id != key.id || pr.org != key.place.org || pr.repo != key.repo {
                            continue;
                        }
                        pr.main_contributor.clone_from(&contributor);
                        pr.main_contributor_commits = commits;
                        pr.contributors_loaded = true;
                    }
                }
                Err(_) => {
                    self.contributors_failed.insert(name);
                }
            }
        }
        self.keep_pr_filters();
        self.refilter_prs();
        self.need_avatars();
    }

    pub(super) fn tick_pr_contributors(&mut self) {
        if self.screen != Screen::Inbox || (self.dash.data.is_none() && self.dash.error.is_none()) {
            return;
        }
        let searching = !self.pr_search.text.trim().is_empty();
        let keys: Vec<(String, PrKey)> = self
            .prs
            .iter()
            .filter_map(|pr| {
                if pr.contributors_loaded || self.contributors_failed.contains(&key_for(pr)) {
                    return None;
                }
                let in_scope = if searching { self.in_project(&pr.org, &pr.project) } else { self.in_tab(pr, self.tab) };
                (in_scope && self.pr_matches_without_contributor(pr)).then(|| (key_for(pr), pr.key()))
            })
            .take(32)
            .collect();
        if keys.is_empty() {
            return;
        }
        let want = Want::Contributors(keys.iter().map(|(key, _)| key.clone()).collect());
        if self.library.is_reading(&want) {
            return;
        }
        let read = Read::Contributors(keys.into_iter().map(|(_, key)| key).collect());
        self.want(want, read);
    }

    pub(super) fn relook_prs(&mut self) {
        let contributors = self.sync_contributors();
        let watched = || self.dash.data.iter().flat_map(|d| &d.prs);
        let news = watched().filter_map(|w| Some((key_for(&w.pr), w.follow_up()?))).collect();
        let checks = watched().filter_map(|w| Some((key_for(&w.pr), w.check_state()?))).collect();
        let holds = watched().filter(|w| w.mine).map(|w| key_for(&w.pr)).collect();
        self.dash.checks = checks;
        if contributors || (&self.dash.news, &self.dash.holds) != (&news, &holds) {
            (self.dash.news, self.dash.holds) = (news, holds);
            self.refilter_prs();
        }
    }

    pub fn seek_prs(&mut self) {
        self.refilter_prs();
        let typed = self.pr_search.text.clone();
        let words = typed.split([' ', ',', ';', '\n', '\t']).filter_map(Wanted::parse);
        let lost: Vec<Wanted> = words.filter(|w| w.org.is_some() && self.pr_missing.contains(&w.name())).collect();
        for want in lost {
            if let Some(org) = want.org.clone() {
                self.need_queued(want.name(), Link::Pr { org, id: want.id });
            }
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

    fn pr_matches_without_contributor(&self, pr: &PullRequest) -> bool {
        any_value(&self.pr_repos, &pr.repo)
            && any_value(&self.pr_creators, &pr.author)
            && (self.pr_statuses.is_empty() || self.pr_statuses.iter().any(|status| pr_has_status(pr, status)))
    }

    fn pr_matches_filters(&self, pr: &PullRequest) -> bool {
        self.pr_matches_person_filters(pr) && (self.pr_statuses.is_empty() || self.pr_statuses.iter().any(|status| pr_has_status(pr, status)))
    }

    pub fn pr_status_choices(&self) -> &'static [&'static str] {
        pr_status_choices(self.tab)
    }

    pub fn pr_status_count(&self, status: &str) -> usize {
        self.prs
            .iter()
            .filter(|pr| self.in_tab(pr, self.tab) && self.in_project(&pr.org, &pr.project) && self.pr_matches_person_filters(pr) && pr_has_status(pr, status))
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
            if self.in_tab(pr, self.tab) && self.in_project(&pr.org, &pr.project) && pr.contributors_loaded && !pr.main_contributor.trim().is_empty() {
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

    pub fn pick_pr_contributor(&mut self, choice: usize) {
        let contributor = if choice == 0 { None } else { self.pr_contributor_choices().get(choice - 1).cloned() };
        self.set_pr_contributor(contributor);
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

    pub fn pick_pr_repo(&mut self, choice: usize) {
        let repo = if choice == 0 { None } else { self.pr_repo_choices().get(choice - 1).cloned() };
        self.set_pr_repo(repo);
    }

    pub fn pick_pr_creator(&mut self, choice: usize) {
        let creator = if choice == 0 { None } else { self.pr_creator_choices().get(choice - 1).cloned() };
        self.set_pr_creator(creator);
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

    pub(super) fn keep_pr_filters(&mut self) {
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

    fn pr_selection(&mut self, old: Vec<String>, picked: Option<String>) {
        self.pr_table.reset_selection();
        if let Some(key) = picked {
            let now: Vec<String> = self.pr_visible.iter().map(|&i| self.pr_key(i)).collect();
            let near = if now.contains(&key) {
                Some(key)
            } else {
                let kept: HashSet<&String> = now.iter().collect();
                let before = old.iter().take_while(|k| **k != key).filter(|k| kept.contains(k)).count();
                now.get(before).or(now.last()).cloned()
            };
            if let Some(key) = near {
                self.pr_table.select(&key);
            }
        }
    }

    pub fn picked_pr(&self) -> Option<String> {
        self.pr_table.selected().next().map(str::to_owned)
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
        self.fresh_table(Screen::Inbox);
        self.refilter_prs();
    }

    pub fn pr_key(&self, index: usize) -> String {
        key_for(&self.prs[index])
    }

    pub fn open_key(&self) -> Option<String> {
        self.open_pr.as_ref().map(key_for)
    }

    pub fn unsent_in(&self, key: &str) -> usize {
        if self.open_key().as_deref() == Some(key) {
            self.drafts.len() + usize::from(self.compose.as_ref().is_some_and(|c| !c.body.text.trim().is_empty())) + usize::from(self.vote != self.old_vote())
        } else {
            self.reviews.get(key).map_or(0, ParkedReview::unsent)
        }
    }

    pub fn unsent_reviews(&self) -> usize {
        let open = self.open_key().map_or(0, |key| self.unsent_in(&key));
        usize::from(open > 0) + self.reviews.values().filter(|r| r.unsent() > 0).count()
    }

    fn path_at(&self, file: usize) -> Option<String> {
        self.detail.as_ref()?.files.get(file).map(|f| f.path.clone())
    }

    fn park_review(&mut self) {
        let Some(key) = self.open_key() else { return };
        let paths = |files: &mut dyn Iterator<Item = usize>| files.filter_map(|f| self.path_at(f)).collect::<BTreeSet<_>>();
        let mut read = paths(&mut self.reviewed.iter().copied());
        let mut pushed = paths(&mut self.pushed.iter().copied());
        read.append(&mut self.waiting_read.clone());
        pushed.append(&mut self.waiting_pushed.clone());
        let vote = (self.vote != self.old_vote()).then_some(self.vote);
        let compose = self.compose.take().filter(|c| !c.body.text.trim().is_empty() || c.editing.is_some());
        let compose_path = compose.as_ref().and_then(|c| match &c.target {
            Target::Lines(range) => self.path_at(range.file).or_else(|| self.compose_path.clone()),
            Target::Reply(_) | Target::Pr => None,
        });
        let parked = ParkedReview { drafts: std::mem::take(&mut self.drafts), compose, compose_path, vote, read, pushed };
        if !parked.is_empty() {
            self.reviews.insert(key, parked);
        }
    }

    pub fn open_pr_key(&mut self, key: &str) {
        let Some(index) = (0..self.prs.len()).find(|&i| self.pr_key(i) == key) else { return };
        let pr = self.prs[index].clone();
        self.screen = Screen::Review;
        self.from_home = false;
        self.open_menu = None;
        if self.pr_visible.contains(&index) {
            self.queue = self.pr_visible.iter().map(|&i| self.pr_key(i)).collect();
            self.pr_table.select(key);
        } else if !self.queue.iter().any(|k| k == key) {
            self.queue = vec![key.to_owned()];
        }
        if self.open_key().as_deref() == Some(key) && (self.detail.is_some() || self.pr_loading) {
            return;
        }
        self.park_review();
        self.notice = None;
        self.submitted = None;
        self.open_thread = None;
        self.thread_at = None;
        self.detail = None;
        self.pr_error = None;
        self.reviewed.clear();
        self.pushed.clear();
        self.since.clear();
        self.read_upto = 0;
        self.threads.clear();
        let parked = self.reviews.remove(key).unwrap_or_default();
        self.vote = parked.vote.or(pr.my_vote).unwrap_or(Vote::NoVote);
        self.drafts = parked.drafts;
        self.compose = parked.compose;
        self.compose_path = parked.compose_path;
        self.waiting_read = parked.read;
        self.waiting_pushed = parked.pushed;
        self.open_pr = Some(pr.clone());
        self.pulls = Pulls { new: self.pulls.new.take(), page: PrPage::Overview, open: self.pulls.open, ..Pulls::default() };
        if let Some(at) = self.kept_details.iter().position(|(k, _)| k == key) {
            let (_, kept) = self.kept_details[at].clone();
            self.receive_detail(key, Ok(kept));
        }
        self.load_pr(pr);
        self.need_overview();
        self.saw_pr();
    }

    pub(super) fn load_pr(&mut self, pr: PullRequest) {
        self.pr_error = None;
        match (&self.loader, self.mode) {
            (Some(load), _) => {
                self.pr_loading = true;
                load(pr);
            }
            (None, Mode::Demo) => self.receive_detail(&key_for(&pr), Ok(demo::detail(&pr))),
            (None, Mode::Live) => self.pr_error = Some("No loader for pull requests.".into()),
        }
    }

    pub fn retry_pr(&mut self) {
        if let Some(pr) = self.open_pr.clone() {
            self.load_pr(pr);
        }
    }

    pub(super) fn restage(&mut self) {
        let paths = |app: &App, files: Vec<usize>| files.into_iter().filter_map(|f| app.path_at(f)).collect::<BTreeSet<_>>();
        let read = paths(self, self.reviewed.iter().copied().collect());
        let pushed = paths(self, self.pushed.clone());
        self.waiting_read.extend(read);
        self.waiting_pushed.extend(pushed);
        self.reviewed.clear();
        self.pushed.clear();
        self.since.clear();
    }

    pub fn receive_detail(&mut self, key: &str, detail: Result<PrDetail, String>) {
        if self.open_key().as_deref() != Some(key) {
            return;
        }
        self.pr_loading = false;
        let mut detail = match detail {
            Ok(detail) => detail,
            Err(error) => {
                self.pr_error = Some(error);
                return;
            }
        };
        self.pr_error = None;
        const KEPT: usize = 12;
        let at = self.kept_details.iter().position(|(k, _)| k == key);
        let same = at.is_some_and(|at| self.kept_details[at].1 == detail);
        if same && self.detail.is_some() {
            return;
        }
        if !same {
            at.map(|at| self.kept_details.remove(at));
            if self.kept_details.len() >= KEPT {
                self.kept_details.remove(0);
            }
            self.kept_details.push((key.to_owned(), detail.clone()));
        }
        detail.files.sort_by(|a, b| a.path.cmp(&b.path));
        let files: Vec<FileDiff> = detail.files.iter().map(file_diff).collect();
        self.tree = FileTree::new().build(files.iter().zip(&detail.files).enumerate().map(|(index, (diff, file))| {
            (file.path.trim_start_matches('/').to_owned(), FileMark { index, added: diff.additions(), removed: diff.deletions() })
        }));
        self.tree.expand_all();
        self.diff = DiffState::new(files);
        self.threads = std::mem::take(&mut detail.threads);
        self.threads.sort_by_key(|t| !is_open(t.status));
        self.detail = Some(detail);
        if let Some(fresh) = self.detail.as_ref().map(|d| d.pr.clone()) {
            for pr in self.open_pr.iter_mut().chain(self.prs.iter_mut().filter(|p| p.id == fresh.id && p.org == fresh.org && p.repo == fresh.repo)) {
                pr.open_threads = fresh.open_threads;
                pr.threads_loaded = fresh.threads_loaded;
                if !fresh.updated.is_empty() {
                    pr.updated.clone_from(&fresh.updated);
                }
            }
        }
        self.place_drafts();
        self.annotate();
        self.filter_files();
        self.need_prose_pictures();
        self.need_avatars();
    }

    fn place_drafts(&mut self) {
        let mut drafts = std::mem::take(&mut self.drafts);
        for draft in &mut drafts {
            if let (Target::Lines(range), Some(file)) = (&mut draft.target, self.file_of(&draft.path)) {
                range.file = file;
            }
        }
        for draft in &mut drafts {
            self.settle_draft(draft);
        }
        self.drafts = drafts;
        if let Some(file) = self.compose_path.take().and_then(|p| self.file_of(&p))
            && let Some(Compose { target: Target::Lines(range), .. }) = &mut self.compose
        {
            range.file = file;
        }
        let (read, away): (BTreeSet<String>, BTreeSet<String>) = std::mem::take(&mut self.waiting_read).into_iter().partition(|p| self.file_of(p).is_some());
        self.reviewed = read.iter().filter_map(|p| self.file_of(p)).collect();
        self.waiting_read = away;
        self.pushed = std::mem::take(&mut self.waiting_pushed).iter().filter_map(|p| self.file_of(p)).collect();
        let (from, seen, files) = self.detail.as_ref().map_or((0, 0, 0), |d| (d.from, d.seen, d.files.len()));
        if from > 0 {
            self.since = (0..files).collect();
            if self.read_upto > 0 && seen > self.read_upto {
                self.reviewed.clear();
            }
        }
        self.read_upto = self.read_upto.max(seen);
    }

    fn line_text(&self, file: usize, line: LineRef) -> Option<String> {
        let file = self.detail.as_ref()?.files.get(file)?;
        let text = if line.side == Side::Old { &file.old_text } else { &file.new_text };
        text.lines().nth(line.line.checked_sub(1)? as usize).map(str::to_owned)
    }

    fn settle_draft(&self, draft: &mut DraftComment) {
        let Target::Lines(range) = &mut draft.target else { return };
        let Some(file) = self.file_of(&draft.path) else {
            draft.lost = true;
            return;
        };
        range.file = file;
        if self.line_text(file, range.end).is_some_and(|text| text == draft.quote) {
            draft.lost = false;
            return;
        }
        let Some(changed) = self.detail.as_ref().and_then(|d| d.files.get(file)) else { return };
        let text = if range.end.side == Side::Old { &changed.old_text } else { &changed.new_text };
        let near = text.lines().enumerate().filter(|(_, line)| *line == draft.quote && !line.trim().is_empty()).map(|(n, _)| n as u32 + 1).min_by_key(|n| n.abs_diff(range.end.line));
        draft.lost = near.is_none();
        if let Some(line) = near {
            let height = range.end.line - range.start.line;
            range.start.line = line.saturating_sub(height).max(1);
            range.end.line = line;
            draft.line = Some(line);
        }
    }

    fn file_of(&self, path: &str) -> Option<usize> {
        self.detail.as_ref()?.files.iter().position(|f| f.path == path)
    }

    pub fn annotate(&mut self) {
        let mut marks = Vec::new();
        for thread in &self.threads {
            if let (Some(line), Some(file)) = (thread.line, thread.path.as_deref().and_then(|p| self.file_of(p))) {
                let side = if thread.side == xtstack_core::model::Side::Old { Side::Old } else { Side::New };
                marks.push(Annotation::new(file, LineRef::new(side, line), format!("t{}", thread.id)));
            }
        }
        for draft in &self.drafts {
            if let Target::Lines(range) = &draft.target
                && self.file_of(&draft.path).is_some()
            {
                marks.push(Annotation::new(range.file, range.end, format!("d{}", draft.id)));
            }
        }
        if let Some(Compose { target: Target::Lines(range), .. }) = &self.compose {
            marks.push(Annotation::new(range.file, range.end, "compose"));
        }
        self.diff.set_annotations(marks);
    }

    pub fn start_compose(&mut self, target: Target, tx: &mut Tx) {
        self.keep_compose();
        if self.pulls.page != PrPage::Overview {
            self.pulls.page = PrPage::Overview;
            if self.pulls.overview.is_none() {
                self.need_overview();
            }
        }
        self.compose = Some(Compose { target, body: TextEdit::new(""), editing: None });
        self.annotate();
        tx.focus(COMPOSE_KEY, true);
    }

    pub fn edit_draft(&mut self, id: u32, tx: &mut Tx) {
        self.keep_compose();
        let Some(at) = self.drafts.iter().position(|d| d.id == id) else { return };
        let draft = self.drafts.remove(at);
        self.compose = Some(Compose { target: draft.target.clone(), body: TextEdit::new(draft.body.clone()), editing: Some(draft) });
        self.annotate();
        tx.focus(COMPOSE_KEY, true);
    }

    pub fn keep_compose(&mut self) {
        let Some(compose) = &self.compose else { return };
        if compose.body.text.trim().is_empty() {
            self.cancel_compose();
        } else {
            self.add_to_draft();
            self.notice = Some("The comment is kept as a draft. Nothing was sent.".into());
        }
    }

    pub fn cancel_compose(&mut self) {
        if let Some(Compose { editing: Some(draft), .. }) = self.compose.take() {
            self.drafts.push(draft);
            self.drafts.sort_by_key(|d| d.id);
        }
        self.annotate();
    }

    pub fn add_to_draft(&mut self) {
        let Some(compose) = &self.compose else { return };
        let body = compose.body.text.trim().to_owned();
        if body.is_empty() {
            return;
        }
        let (path, line) = match &compose.target {
            Target::Lines(range) => (self.path_at(range.file).unwrap_or_default(), Some(range.end.line)),
            Target::Reply(id) => match self.threads.iter().find(|t| t.id == *id) {
                Some(thread) => (thread.path.clone().unwrap_or_default(), thread.line),
                None => return,
            },
            Target::Pr => (String::new(), None),
        };
        let quote = if let Target::Lines(range) = &compose.target { self.line_text(range.file, range.end).unwrap_or_default() } else { String::new() };
        let id = compose.editing.as_ref().map(|d| d.id);
        let target = compose.target.clone();
        self.drafts.push(DraftComment { id: id.unwrap_or(self.next_draft), target, path, line, body, quote, lost: false });
        self.drafts.sort_by_key(|d| d.id);
        self.next_draft += u32::from(id.is_none());
        self.compose = None;
        self.annotate();
    }

    pub fn drop_draft(&mut self, id: u32) {
        self.drafts.retain(|d| d.id != id);
        self.annotate();
    }

    pub fn old_vote(&self) -> Vote {
        self.open_pr.as_ref().and_then(|p| p.my_vote).unwrap_or(Vote::NoVote)
    }

    pub fn has_review(&self) -> bool {
        !self.drafts.is_empty() || self.vote != self.old_vote() || self.compose.as_ref().is_some_and(|c| !c.body.text.trim().is_empty())
    }

    pub fn submit_name(&self) -> String {
        let count = self.drafts.len();
        let comments = format!("{count} {}", if count == 1 { "comment" } else { "comments" });
        match (count, self.vote != self.old_vote()) {
            (0, _) => format!("Vote {}", vote_label(self.vote)),
            (_, true) => format!("Send {comments} and vote"),
            _ => format!("Send {comments}"),
        }
    }

    pub fn open_submit(&mut self) {
        if self.can_write() && self.has_review() && self.detail.is_some() {
            self.keep_compose();
            self.notice = None;
            self.submit = Some(Submit::Confirm);
            self.submit_opened = Instant::now();
            self.skew = std::time::Duration::ZERO;
            self.out.snag = None;
        }
    }

    pub fn close_submit(&mut self) {
        if !self.is_sending() {
            self.submit = None;
            self.out.snag = None;
        }
    }

    pub fn submit_expired(&self) -> bool {
        self.submit == Some(Submit::Confirm) && self.submit_opened.elapsed() + self.skew > super::REVIEW_LIMIT
    }

    pub fn renew_submit(&mut self) {
        self.submit_opened = Instant::now();
        self.skew = std::time::Duration::ZERO;
    }

    pub fn write_key(&self) -> Option<xtstack_core::model::PrKey> {
        let pr = self.open_pr.as_ref()?;
        Some(pr.key().acting_as(&self.writes_as(&pr.org, &pr.project, true)?))
    }

    pub(super) fn note_for(&self, draft: &DraftComment) -> Note {
        let target = match &draft.target {
            Target::Pr => NoteTarget::Pr,
            Target::Reply(id) => NoteTarget::Reply(*id),
            Target::Lines(range) => NoteTarget::Lines {
                path: draft.path.clone(),
                side: if range.end.side == Side::Old { xtstack_core::model::Side::Old } else { xtstack_core::model::Side::New },
                first: range.start.line.min(range.end.line),
                last: range.end.line.max(range.start.line),
                last_width: draft.quote.encode_utf16().count() as u32,
            },
        };
        Note { target, text: draft.body.clone() }
    }

    fn review_write(&self) -> Option<Write> {
        let detail = self.detail.as_ref()?;
        let old = |draft: &DraftComment| match self.tried.get(&draft.id) {
            Some((body, error)) if *body == draft.body => Sent::Unsure(error.clone()),
            _ => Sent::NotSent,
        };
        let again = self.drafts.iter().any(|d| self.tried.contains_key(&d.id));
        Some(Write::Review(Review {
            pr: self.write_key()?,
            seen: detail.seen,
            compared_from: (detail.from > 0).then_some(detail.from),
            notes: self.drafts.iter().map(|d| self.note_for(d)).collect(),
            vote: (self.vote != self.old_vote()).then_some(self.vote),
            before: again.then(|| ReviewReport { notes: self.drafts.iter().map(old).collect(), vote: None }),
        }))
    }

    pub(super) fn submitted_review(&mut self, key: &str, result: Result<Receipt, WriteError>, tx: &mut Tx) {
        if self.open_key().as_deref() != Some(key) {
            return;
        }
        let report = match result {
            Ok(Receipt::Review(report)) => report,
            Ok(_) => return,
            Err(WriteError::NewPush(push)) => {
                self.submit = Some(Submit::Behind { seen: push.seen, latest: push.latest });
                return;
            }
            Err(error) => return self.snag(error),
        };
        let drafts = std::mem::take(&mut self.drafts);
        let mut first = None;
        let mut sent = 0;
        for (at, draft) in drafts.into_iter().enumerate() {
            match report.notes.get(at) {
                Some(Sent::Done(_)) => {
                    self.tried.remove(&draft.id);
                    sent += 1;
                    continue;
                }
                Some(Sent::Unsure(error)) => {
                    self.tried.insert(draft.id, (draft.body.clone(), error.clone()));
                    first.get_or_insert(error.clone());
                }
                Some(Sent::Failed(error)) => {
                    first.get_or_insert(error.clone());
                }
                _ => {}
            }
            self.drafts.push(draft);
        }
        match &report.vote {
            Some(Sent::Done(vote)) => self.keep_vote(*vote),
            Some(Sent::Failed(error) | Sent::Unsure(error)) => {
                first.get_or_insert(error.clone());
            }
            _ => {}
        }
        self.annotate();
        if let Some(WriteError::NewPush(push)) = &first {
            self.submit = Some(Submit::Behind { seen: push.seen, latest: push.latest });
            self.reread_threads();
            return;
        }
        if let Some(error) = first {
            let left = self.drafts.len();
            let text = format!("{sent} of {} comments are sent. {error}", sent + left);
            self.out.snag = Some(Snag { text, unsure: error.unsure() });
            self.renew_submit();
            return;
        }
        let vote = report.vote.is_some().then(|| format!("Your vote is {}.", vote_label(self.vote)));
        let comments = (sent > 0).then(|| format!("{sent} {} sent.", if sent == 1 { "comment is" } else { "comments are" }));
        self.notice = Some([comments, vote].into_iter().flatten().collect::<Vec<_>>().join(" "));
        self.submit = None;
        self.out.snag = None;
        self.submitted = self.open_key();
        self.acted_on_pr();
        self.reread_threads();
        self.refilter_prs();
        self.focus_screen(tx);
    }

    fn keep_vote(&mut self, vote: Vote) {
        self.vote = vote;
        if let Some(pr) = &mut self.open_pr {
            pr.my_vote = Some(vote);
            if let Some(known) = self.prs.iter_mut().find(|p| (&p.org, &p.repo, p.id) == (&pr.org, &pr.repo, pr.id)) {
                known.my_vote = Some(vote);
            }
        }
    }

    pub fn compare_since(&mut self, choice: usize) {
        let latest = self.iterations().iter().map(|i| i.id).max().unwrap_or_default();
        let from = std::iter::once(0).chain(self.iterations().iter().map(|i| i.id).filter(|id| *id < latest)).nth(choice).unwrap_or_default();
        self.compare(from, latest);
    }

    pub fn compare_until(&mut self, choice: usize) {
        let from = self.detail.as_ref().map_or(0, |d| d.from);
        let Some(to) = self.iterations().iter().map(|i| i.id).filter(|id| *id > from).nth(choice) else { return };
        self.compare(from, to);
    }

    pub fn is_behind(&self) -> Option<(u32, u32)> {
        match self.submit {
            Some(Submit::Behind { seen, latest }) => Some((seen, latest)),
            _ => None,
        }
    }

    pub fn read_new_push(&mut self) {
        let Some((seen, latest)) = self.is_behind() else { return };
        self.submit = None;
        self.compare(seen, latest);
    }

    pub fn confirm_submit(&mut self) {
        if !self.can_write() || self.submit != Some(Submit::Confirm) {
            return;
        }
        if self.is_sending() || self.submit_expired() {
            return;
        }
        if !self.pushed.is_empty() {
            self.submit = Some(Submit::NewPush(self.pushed.clone()));
            return;
        }
        if self.sends() {
            let Some((key, pr)) = self.open_key().zip(self.open_pr.clone()) else { return };
            if self.may_send(&pr.org, &pr.project, true)
                && let Some(write) = self.review_write()
            {
                self.transmit(Job::Submit(key), write, self.submit_opened);
            }
            return;
        }
        self.notice = Some("DEMO: nothing was sent. The draft was cleared in this window.".into());
        self.keep_vote(self.vote);
        self.drafts.clear();
        self.submit = None;
        self.submitted = self.open_key();
        self.annotate();
        self.refilter_prs();
    }

    pub fn near_pr(&self, forward: bool) -> Option<usize> {
        let at = self.queue.iter().position(|k| Some(k) == self.open_key().as_ref())?;
        let ahead: Vec<&String> = if forward { self.queue[at + 1..].iter().collect() } else { self.queue[..at].iter().rev().collect() };
        ahead.into_iter().find_map(|key| (0..self.prs.len()).find(|&i| self.pr_key(i) == *key))
    }

    pub fn step_pr(&mut self, forward: bool, tx: &mut Tx) {
        match self.near_pr(forward) {
            Some(index) => {
                let (key, queue) = (self.pr_key(index), self.queue.clone());
                self.open_pr_key(&key);
                self.queue = queue;
                self.focus_screen(tx);
            }
            None => self.notice = Some(if forward { "This is the last pull request of the list." } else { "This is the first pull request of the list." }.into()),
        }
    }

    pub fn show_changed(&mut self, tx: &mut Tx) {
        self.submit = None;
        self.since = std::mem::take(&mut self.pushed);
        for file in 0..self.diff.files().len() {
            let new = self.since.contains(&file);
            if new {
                self.reviewed.remove(&file);
            }
            self.diff.set_collapsed(file, !new);
        }
        self.filter_files();
        if let Some(&first) = self.since.first() {
            self.diff.scroll_to_file(first, tx);
        }
        self.focus_screen(tx);
    }

    pub fn show_every_file(&mut self) {
        if self.detail.as_ref().is_some_and(|d| d.from > 0) {
            self.compare(0, self.iterations().iter().map(|i| i.id).max().unwrap_or_default());
            return;
        }
        self.since.clear();
        for file in 0..self.diff.files().len() {
            self.diff.set_collapsed(file, false);
        }
        self.filter_files();
    }

    pub fn toggle_reviewed(&mut self, file: usize) {
        if !self.reviewed.remove(&file) {
            self.reviewed.insert(file);
        }
        self.filter_files();
    }

    pub fn read_on(&mut self, file: usize, tx: &mut Tx) {
        self.reviewed.insert(file);
        self.filter_files();
        let count = self.diff.files().len();
        let changed = !self.since.is_empty();
        match (1..count).map(|step| (file + step) % count).find(|f| !self.reviewed.contains(f) && (!changed || self.since.contains(f))) {
            Some(next) => self.diff.scroll_to_file(next, tx),
            None => self.notice = Some(if changed { "All changed files are read." } else { "All files are read." }.into()),
        }
    }

    pub fn set_unread_only(&mut self, on: bool) {
        self.unread_only = on;
        self.filter_files();
    }

    fn filter_files(&mut self) {
        if self.unread_only || !self.since.is_empty() {
            let (read, since) = (if self.unread_only { self.reviewed.clone() } else { Default::default() }, self.since.clone());
            self.tree.filter(move |node| node.data.is_some_and(|mark| !read.contains(&mark.index) && (since.is_empty() || since.contains(&mark.index))));
        } else {
            self.tree.clear_filter();
        }
    }

    pub fn show_thread(&mut self, id: u32, tx: &mut Tx) {
        self.thread_at = Some(id);
        if !self.threads.iter().any(|t| t.id == id) {
            return;
        }
        if self.pulls.page != PrPage::Overview {
            self.pulls.page = PrPage::Overview;
        }
        if self.pulls.overview.is_none() {
            self.need_overview();
        }
        self.open_thread = Some(id);
        tx.scroll_into_view(format!("thread-{id}"));
    }

    pub fn next_thread(&mut self, tx: &mut Tx) {
        let open: Vec<u32> = self.threads.iter().filter(|t| is_open(t.status)).map(|t| t.id).collect();
        if open.is_empty() {
            self.notice = Some("No open threads.".into());
            return;
        }
        let at = self.thread_at.and_then(|id| open.iter().position(|t| *t == id)).map_or(0, |at| (at + 1) % open.len());
        self.show_thread(open[at], tx);
    }

    pub fn set_split(&mut self, split: bool) {
        self.diff.set_mode(if split { DiffMode::Split } else { DiffMode::Unified });
    }

    pub fn set_vote(&mut self, vote: Vote) {
        self.vote = vote;
        self.open_menu = None;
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

    pub(super) fn on_review_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if ev.mods.cmd || ev.mods.alt || ev.mods.ctrl || tx.text_focused() {
            return false;
        }
        let Key::Text(text) = &ev.key else { return false };
        match text.to_lowercase().as_str() {
            "v" => {
                let file = self.diff.visible_file();
                if ev.mods.shift || text == "V" {
                    self.reviewed.remove(&file);
                    self.filter_files();
                } else {
                    self.read_on(file, tx);
                }
            }
            "f" => self.toggle_pane(Pane::Files, tx),
            "t" => self.next_thread(tx),
            "n" => self.step_pr(true, tx),
            "p" => self.step_pr(false, tx),
            _ => return false,
        }
        true
    }
}
