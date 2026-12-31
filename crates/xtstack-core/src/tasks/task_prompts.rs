//! The tasks that an agent can do, and their prompts. Any screen can use them.
//!
//! To change a prompt, edit its file in `prompts/`. `{items}` becomes the list of links, and
//! `rules.md` follows each prompt.

use serde::{Deserialize, Serialize};

use crate::connectors::provider::{Provider, item_name, item_page, pull_page};

const RULES: &str = include_str!("prompts/rules.md");

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TaskKind {
    #[default]
    BuildFeature,
    FixBug,
    Refactor,
    /// Pull requests only.
    Resolve,
}

impl TaskKind {
    /// The kinds that a work item can have.
    pub const FOR_ITEMS: [TaskKind; 3] = [TaskKind::BuildFeature, TaskKind::FixBug, TaskKind::Refactor];

    /// The first choice for these subjects.
    pub fn fit(subjects: &[Subject]) -> TaskKind {
        if subjects.iter().any(|s| s.repo.is_some()) {
            TaskKind::Resolve
        } else if !subjects.is_empty() && subjects.iter().all(|s| s.kind.eq_ignore_ascii_case("bug")) {
            TaskKind::FixBug
        } else {
            TaskKind::BuildFeature
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            TaskKind::BuildFeature => "Build feature",
            TaskKind::FixBug => "Fix bug",
            TaskKind::Refactor => "Refactor",
            TaskKind::Resolve => "Resolve",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            TaskKind::BuildFeature => "build-feature",
            TaskKind::FixBug => "fix-bug",
            TaskKind::Refactor => "refactor",
            TaskKind::Resolve => "resolve",
        }
    }

    fn template(self) -> &'static str {
        match self {
            TaskKind::BuildFeature => include_str!("prompts/build-feature.md"),
            TaskKind::FixBug => include_str!("prompts/fix-bug.md"),
            TaskKind::Refactor => include_str!("prompts/refactor.md"),
            TaskKind::Resolve => include_str!("prompts/resolve.md"),
        }
    }

    /// The whole prompt. It names the subjects by link only, because other people write their
    /// titles. `extra` is what the user adds in the dialog.
    pub fn prompt(self, subjects: &[Subject], extra: &str) -> String {
        let links: Vec<String> = subjects.iter().map(|s| format!("- {} {}: {}", s.noun(), s.name(), s.url())).collect();
        let mut out = format!("{}\n{}", self.template().replace("{items}", &links.join("\n")), RULES);
        if !extra.trim().is_empty() {
            out.push_str("\nMore from me\n");
            out.push_str(extra.trim());
            out.push('\n');
        }
        out
    }
}

/// A work item or a pull request that a task is about.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Subject {
    pub org: String,
    pub project: String,
    /// The repository of a pull request. `None`: a work item.
    pub repo: Option<String>,
    pub id: u32,
    /// The type of the work item. Empty for a pull request.
    pub kind: String,
    pub title: String,
}

impl Subject {
    pub fn noun(&self) -> &'static str {
        let provider = Provider::of(&self.org);
        if self.repo.is_some() { provider.pull_name() } else { provider.item_name() }
    }

    /// `KEY-12` in Jira, the number elsewhere.
    pub fn name(&self) -> String {
        if self.repo.is_some() { self.id.to_string() } else { item_name(&self.org, self.id) }
    }

    pub fn is(&self, other: &Subject) -> bool {
        self.id == other.id && self.org.eq_ignore_ascii_case(&other.org) && self.repo == other.repo
    }

    pub fn url(&self) -> String {
        match &self.repo {
            Some(repo) => pull_page(&self.org, &self.project, repo, self.id),
            None => item_page(&self.org, &self.project, self.id),
        }
    }
}
