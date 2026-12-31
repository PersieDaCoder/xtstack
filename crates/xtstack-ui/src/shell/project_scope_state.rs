use std::collections::{BTreeMap, HashMap};

use xtstack_core::model::{Project, PullRequest, Vote, WorkItem};

use crate::app::App;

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

/// The `org` and the project of an ID. Only the last part is the project: `github:owner/repo/repo`.
pub(crate) fn split_id(id: &str) -> Option<(&str, &str)> {
    id.rsplit_once('/').filter(|(org, project)| !org.is_empty() && !project.is_empty())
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
        self.scope().is_none_or(|(o, p)| o.eq_ignore_ascii_case(org) && p.eq_ignore_ascii_case(project))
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

    pub(crate) fn project_at(&self, id: &str) -> Option<usize> {
        self.projects.iter().position(|p| p.id().eq_ignore_ascii_case(id))
    }
}
