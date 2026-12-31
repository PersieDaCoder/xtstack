use serde::{Deserialize, Serialize};

use crate::dates::millis;
use crate::home::home_events::{ItemMark, PrMark, mark_key};
use crate::home::home_view_model::{Gap, GroupKind, Reason};
use crate::model::{Check, PrStatus, PrThread, Project, PullRequest, Reviewer, Sprint, Vote, WorkItem};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Me {
    pub org: String,
    pub account: String,
    pub id: String,
    pub emails: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrWatch {
    pub pr: PullRequest,
    pub status: PrStatus,
    pub creator: String,
    pub repo_id: String,
    pub project_id: String,
    pub head: String,
    pub mine: bool,
    pub auto_complete: bool,
    pub reviewers: Vec<Reviewer>,
    pub checks: Option<Vec<Check>>,
    pub threads: Option<Vec<PrThread>>,
    pub my_last: Option<String>,
    pub pushed: Option<String>,
    pub closed: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Said {
    pub when: String,
    pub mentions_me: bool,
    #[serde(default)]
    pub by: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkedPr {
    pub org: String,
    pub id: u32,
    pub status: Option<PrStatus>,
    pub closed: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemWatch {
    pub item: WorkItem,
    pub category: String,
    pub comments: u32,
    pub others: Option<Vec<Said>>,
    pub prs: Option<Vec<LinkedPr>>,
    pub screenshot: Option<bool>,
    pub done: Option<String>,
    /// Who made the last change. `None` when it was you, or when it is not known.
    #[serde(default)]
    pub changed_by: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurrentSprint {
    pub place: Project,
    pub sprint: Sprint,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SourceState {
    Ok,
    NoCode,
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    pub org: String,
    pub accounts: Vec<String>,
    pub state: SourceState,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HomeData {
    pub me: Vec<Me>,
    pub prs: Vec<PrWatch>,
    pub items: Vec<ItemWatch>,
    /// Items of other people where somebody mentioned you. Only for notifications.
    #[serde(default)]
    pub mentions: Vec<ItemWatch>,
    pub sprints: Vec<CurrentSprint>,
    pub sources: Vec<Source>,
    pub problems: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct PrFacts {
    pub(crate) comments_at: i64,
    pub(crate) shut: Vec<u32>,
    pub(crate) failed: Vec<String>,
    pub(crate) conflict: bool,
    pub(crate) merged: bool,
    pub(crate) asked: bool,
    pub(crate) answered: i64,
    /// The votes of other people. `None` in marks from before votes were kept.
    pub(crate) votes: Option<Vec<(String, Vote)>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Switches {
    pub comments: bool,
    pub checks: bool,
    pub merged: bool,
    pub review: bool,
    pub answered: bool,
    pub votes: bool,
    pub mentions: bool,
    pub assigned: bool,
    pub items: bool,
}

impl Default for Switches {
    fn default() -> Self {
        Switches {
            comments: true,
            checks: true,
            merged: true,
            review: true,
            answered: true,
            votes: true,
            mentions: true,
            assigned: true,
            items: true,
        }
    }
}

pub(crate) fn at(when: &Option<String>) -> i64 {
    when.as_deref().and_then(millis).unwrap_or_default()
}

pub(crate) fn is_testing(state: &str) -> bool {
    let state = state.to_lowercase();
    state.contains("test") || state.contains("deploy")
}

pub(crate) fn is_closed(category: &str) -> bool {
    ["completed", "resolved", "removed"].contains(&category.to_lowercase().as_str())
}

impl PrWatch {
    pub(crate) fn key(&self) -> String {
        mark_key(&self.pr.org, self.pr.id)
    }

    pub(crate) fn name(&self) -> String {
        format!("{} {}", self.pr.repo, self.pr.id)
    }

    pub(crate) fn url(&self) -> String {
        crate::pull_requests::read_pr::web(&self.pr)
    }

    pub(crate) fn failed(&self) -> impl Iterator<Item = &Check> {
        self.checks.iter().flatten().filter(|c| c.blocking && c.failed())
    }

    fn asks_me(&self) -> Option<bool> {
        let mine: Vec<&Reviewer> = self.reviewers.iter().filter(|r| r.me && !r.declined).collect();
        let open = self.status == PrStatus::Active
            && !self.mine
            && !self.pr.draft
            && !mine.is_empty()
            && mine.iter().all(|r| r.vote == Vote::NoVote);
        open.then(|| mine.iter().any(|r| r.required))
    }

    pub(crate) fn news(&self, since: &PrFacts) -> (usize, Option<u32>) {
        let (mut count, mut first) = (0, None);
        for thread in self.threads.iter().flatten() {
            let new = thread.comments.iter().filter(|c| !c.mine && millis(&c.when).unwrap_or_default() > since.comments_at).count();
            let mine_last = thread.comments.last().is_some_and(|c| c.mine && millis(&c.when).unwrap_or_default() > since.comments_at);
            let again = usize::from(new == 0 && !mine_last && thread.is_open() && since.shut.contains(&thread.id));
            if new + again > 0 {
                count += new + again;
                first = first.or(Some(thread.id));
            }
        }
        (count, first)
    }

    pub(crate) fn answer(&self, acted: i64) -> (i64, Option<u32>) {
        let last = at(&self.my_last).max(acted);
        if last == 0 || self.mine || self.status != PrStatus::Active {
            return (0, None);
        }
        let mut best = (at(&self.pushed), None);
        for thread in self.threads.iter().flatten() {
            let said = thread
                .comments
                .iter()
                .filter(|c| !c.mine && c.author.id.eq_ignore_ascii_case(&self.creator))
                .filter_map(|c| millis(&c.when))
                .max();
            let moved = (thread.comments.first().is_some_and(|c| c.mine) && !thread.is_open()).then(|| millis(&thread.updated)).flatten();
            let latest = said.max(moved).unwrap_or_default();
            if latest > last && latest >= best.0 {
                best = (latest, Some(thread.id));
            }
        }
        if best.0 > last { best } else { (0, None) }
    }

    pub fn check_state(&self) -> Option<&'static str> {
        if self.failed().next().is_some() {
            return Some("Checks failed");
        }
        let waits = |c: &&Check, state: crate::model::CheckState| c.blocking && c.build.is_some() && c.state == state;
        if self.checks.iter().flatten().any(|c| waits(&c, crate::model::CheckState::Running)) {
            return Some("Checks running");
        }
        self.checks.iter().flatten().any(|c| waits(&c, crate::model::CheckState::Queued)).then_some("Checks queued")
    }

    pub fn follow_up(&self) -> Option<&'static str> {
        match self.answer(0) {
            (0, _) => None,
            (_, Some(_)) => Some("Reply"),
            (_, None) => Some("New push"),
        }
    }

    pub(crate) fn facts(&self, old: &PrFacts, acted: i64) -> PrFacts {
        let threads = self.threads.as_ref();
        let last = threads.into_iter().flatten().flat_map(|t| &t.comments).filter(|c| !c.mine).filter_map(|c| millis(&c.when)).max();
        PrFacts {
            comments_at: last.unwrap_or_default().max(old.comments_at),
            shut: threads.map_or_else(|| old.shut.clone(), |all| all.iter().filter(|t| !t.is_open()).map(|t| t.id).collect()),
            failed: if self.checks.is_some() { self.failed().map(|c| c.id.clone()).collect() } else { old.failed.clone() },
            conflict: self.pr.conflicts,
            merged: self.status == PrStatus::Completed,
            asked: self.asks_me() == Some(true),
            answered: self.answer(acted).0.max(old.answered),
            votes: Some(self.reviewers.iter().filter(|r| !r.me).map(|r| (r.person.id.clone(), r.vote)).collect()),
        }
    }

    pub(crate) fn reasons(&self, mark: Option<&PrMark>) -> Vec<(Reason, Option<String>)> {
        let mut out = Vec::new();
        if self.status != PrStatus::Active {
            return out;
        }
        if self.mine {
            if let Some(mark) = mark {
                let (count, thread) = self.news(&mark.seen);
                if count > 0 {
                    let last = self.threads.iter().flatten().flat_map(|t| &t.comments).filter(|c| !c.mine).max_by_key(|c| millis(&c.when));
                    out.push((Reason::Comments { count, thread }, last.map(|c| c.when.clone())));
                }
            }
            out.extend(self.failed().map(|c| (Reason::CheckFailed { name: c.name.clone(), url: c.url.clone() }, None)));
            if self.pr.conflicts {
                out.push((Reason::Conflict, None));
            }
            let passes = self.checks.as_ref().is_some_and(|all| all.iter().filter(|c| c.blocking).all(Check::passes));
            if passes && !self.pr.conflicts && !self.pr.draft && !self.auto_complete {
                out.push((Reason::Ready, None));
            }
            return out;
        }
        let (answered, thread) = self.answer(mark.map_or(0, |m| m.acted));
        if answered > 0 {
            out.push((Reason::AuthorAnswered { thread }, Some(crate::dates::iso(answered))));
        }
        if let Some(required) = self.asks_me() {
            out.push((if required { Reason::Required } else { Reason::Optional }, Some(self.pr.created.clone())));
        }
        out
    }

    pub(crate) fn stamp(&self, reasons: &[(Reason, Option<String>)]) -> String {
        let part = |(reason, when): &(Reason, Option<String>)| match reason {
            Reason::Comments { .. } => format!("comments:{}", when.clone().unwrap_or_default()),
            Reason::AuthorAnswered { .. } => format!("answered:{}", when.clone().unwrap_or_default()),
            Reason::CheckFailed { .. } => format!("failed:{}", self.failed().map(|c| c.id.as_str()).collect::<Vec<_>>().join(",")),
            Reason::Conflict => "conflict".into(),
            Reason::Ready => "ready".into(),
            Reason::Required => "required".into(),
            _ => "optional".into(),
        };
        let mut parts: Vec<String> = reasons.iter().map(part).collect();
        parts.dedup();
        parts.join(";")
    }
}

impl ItemWatch {
    pub(crate) fn key(&self) -> String {
        mark_key(&self.item.org, self.item.id)
    }

    pub(crate) fn merged(&self) -> Option<usize> {
        let prs = self.prs.as_ref().filter(|p| !p.is_empty())?;
        prs.iter().all(|p| p.status == Some(PrStatus::Completed)).then_some(prs.len())
    }

    pub(crate) fn news(&self, mark: &ItemMark) -> (usize, bool, Option<String>) {
        let new: Vec<&Said> = self.others.iter().flatten().filter(|s| millis(&s.when).unwrap_or_default() > mark.comments_at).collect();
        let last = new.iter().max_by_key(|s| millis(&s.when)).map(|s| s.when.clone());
        (new.len(), new.iter().any(|s| s.mentions_me), last)
    }

    pub(crate) fn reasons(&self, mark: Option<&ItemMark>, sprints: &[CurrentSprint]) -> Vec<(GroupKind, Reason, Option<String>)> {
        let item = &self.item;
        let mut out = Vec::new();
        if let Some(when) = &self.done {
            out.push((GroupKind::DoneToday, Reason::Done(item.state.clone()), Some(when.clone())));
            return out;
        }
        let open = !is_closed(&self.category);
        if open
            && !is_testing(&item.state)
            && let Some(merged) = self.merged()
        {
            let last = self.prs.iter().flatten().filter_map(|p| p.closed.clone()).max_by_key(|w| millis(w));
            out.push((GroupKind::StillOpen, Reason::StillOpen { merged, no_screenshot: self.screenshot == Some(false) }, last));
        }
        let gaps = self.gaps();
        if open && !gaps.is_empty() && self.is_now(sprints) {
            out.push((GroupKind::PlanGaps, Reason::Gaps(gaps), None));
        }
        if let Some(mark) = mark {
            let (count, mentions_me, last) = self.news(mark);
            if count > 0 {
                out.push((GroupKind::News, Reason::ItemComments { count, mentions_me }, last));
            }
            if mark.reopened {
                out.push((GroupKind::News, Reason::Reopened, Some(item.changed.clone())));
            }
            if mark.fresh {
                out.push((GroupKind::News, Reason::NewToMe, Some(item.changed.clone())));
            }
        }
        out
    }

    pub(crate) fn gaps(&self) -> Vec<Gap> {
        let item = &self.item;
        if !crate::connectors::provider::Provider::of(&item.org).abilities().plan {
            return Vec::new();
        }
        let missing = [
            (item.remaining_work.is_none(), Gap::Remaining),
            (item.original_estimate.is_none(), Gap::Estimate),
            (item.start_date.is_none(), Gap::Start),
            (item.finish_date.is_none(), Gap::Finish),
        ];
        missing.into_iter().filter(|m| m.0).map(|m| m.1).collect()
    }

    fn is_now(&self, sprints: &[CurrentSprint]) -> bool {
        let same = |s: &&CurrentSprint| {
            s.place.org.eq_ignore_ascii_case(&self.item.org) && s.place.project.eq_ignore_ascii_case(&self.item.project)
        };
        let mut here = sprints.iter().filter(same).peekable();
        if here.peek().is_none() {
            return self.category.eq_ignore_ascii_case("InProgress");
        }
        here.any(|s| s.sprint.path.eq_ignore_ascii_case(&self.item.iteration))
    }

    pub(crate) fn stamp(&self, reasons: &[(GroupKind, Reason, Option<String>)]) -> String {
        let part = |(_, reason, when): &(GroupKind, Reason, Option<String>)| match reason {
            Reason::StillOpen { merged, .. } => format!("merged:{merged}:{}", self.item.state),
            Reason::Gaps(gaps) => format!("gaps:{gaps:?}"),
            Reason::ItemComments { .. } => format!("comments:{}", when.clone().unwrap_or_default()),
            Reason::Reopened => "reopened".into(),
            Reason::NewToMe => "new".into(),
            _ => format!("done:{}", self.item.state),
        };
        reasons.iter().map(part).collect::<Vec<_>>().join(";")
    }

    pub(crate) fn url(&self) -> String {
        crate::connectors::provider::item_page(&self.item.org, &self.item.project, self.item.id)
    }
}
