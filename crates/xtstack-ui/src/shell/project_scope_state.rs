use std::collections::{BTreeMap, HashMap};

use xtstack_core::model::{Project, PullRequest, Vote, WorkItem};

use crate::app::{App, Screen};
use crate::work_items::work_list_state::Facet;

pub const PROJECT_KEY: &str = "project";
pub const ALL_PROJECTS: &str = "all";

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

    pub(crate) fn holds(&self, org: &str, project: &str) -> bool {
        self.org.eq_ignore_ascii_case(org) && self.project.eq_ignore_ascii_case(project)
    }
}

pub(crate) fn project_choices(known: &[Project], items: &[WorkItem], prs: &[PullRequest]) -> Vec<ProjectChoice> {
    let mut found: BTreeMap<(String, String), ProjectChoice> = BTreeMap::new();
    let all = known
        .iter()
        .map(|p| (&p.org, &p.project, &p.account))
        .chain(items.iter().map(|i| (&i.org, &i.project, &i.account)))
        .chain(prs.iter().map(|p| (&p.org, &p.project, &p.account)));
    for (org, project, account) in all.filter(|(_, project, _)| !project.is_empty()) {
        let choice = found.entry((org.to_lowercase(), project.to_lowercase())).or_insert_with(|| ProjectChoice {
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

impl App {
    pub fn place(&self) -> Option<Project> {
        self.place_at(self.project?)
    }

    pub fn place_at(&self, at: usize) -> Option<Project> {
        let choice = self.projects.get(at)?;
        let routed = self.keyring.book.place(&choice.org, &choice.project).and_then(|p| p.work.clone());
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for item in self.items[..self.listed].iter().filter(|i| choice.holds(&i.org, &i.project)) {
            *counts.entry(item.account.as_str()).or_default() += 1;
        }
        let busiest = counts.into_iter().max_by_key(|(_, n)| *n).map(|(account, _)| account.to_owned());
        let account = routed.or(busiest).or_else(|| choice.accounts.first().cloned()).unwrap_or_default();
        Some(Project { org: choice.org.clone(), project: choice.project.clone(), account })
    }

    pub fn current_project(&self) -> Option<&ProjectChoice> {
        self.projects.get(self.project?)
    }

    pub(crate) fn in_project(&self, org: &str, project: &str) -> bool {
        self.current_project().is_none_or(|p| p.holds(org, project))
    }

    pub(crate) fn item_in_scope(&self, index: usize) -> bool {
        (self.deleted.is_empty() || !self.deleted.contains(&self.item_key(index)))
            && self.in_project(&self.items[index].org, &self.items[index].project)
    }

    pub fn project_counts(&self) -> Vec<(usize, usize)> {
        let at: HashMap<(String, String), usize> =
            self.projects.iter().enumerate().map(|(i, p)| ((p.org.to_lowercase(), p.project.to_lowercase()), i)).collect();
        let mut counts = vec![(0, 0); self.projects.len()];
        for item in &self.items[..self.listed] {
            if let Some(&i) = at.get(&(item.org.to_lowercase(), item.project.to_lowercase())) {
                counts[i].0 += 1;
            }
        }
        for pr in self.prs.iter().filter(|p| !self.holds_mine(p) && p.my_vote == Some(Vote::NoVote)) {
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
        let known: Vec<(Facet, Vec<String>)> = self.filters.keys().map(|f| (*f, self.choices(*f))).collect();
        for (facet, values) in known {
            if let Some(want) = self.filters.get_mut(&facet) {
                want.retain(|v| values.contains(v));
            }
        }
        self.filters.retain(|_, want| !want.is_empty());
        if self.selected_index().is_some_and(|i| !self.item_in_scope(i)) {
            self.deselect();
        }
        if self.screen == Screen::PrReview && self.open_pr.as_ref().is_some_and(|p| !self.in_project(&p.org, &p.project)) {
            self.go(Screen::PrList);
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
}
