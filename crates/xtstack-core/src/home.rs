use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::accounts::Book;
use crate::dates::{Day, millis};
use crate::model::{Check, ItemRef, PrKey, PrStatus, PrThread, Project, PullRequest, Reviewer, Sprint, Vote, WorkItem};

const QUIET: i64 = 10 * 60_000;
const FORGET: i64 = 60 * 86_400_000;
const LISTS_EVERY: i64 = 2 * 60_000;
const DEEP_EVERY: i64 = 5 * 60_000;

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
struct PrFacts {
    comments_at: i64,
    shut: Vec<u32>,
    failed: Vec<String>,
    conflict: bool,
    merged: bool,
    asked: bool,
    answered: i64,
    /// The votes of other people. `None` in marks from before votes were kept.
    votes: Option<Vec<(String, Vote)>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct PrMark {
    seen: PrFacts,
    told: PrFacts,
    sent: Option<i64>,
    acted: i64,
    mine: bool,
    active: bool,
    viewed: String,
    hidden: Option<String>,
    last: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct ItemMark {
    comments: u32,
    comments_at: i64,
    state: String,
    reopened: bool,
    fresh: bool,
    viewed: String,
    hidden: Option<String>,
    last: i64,
    /// The newest comment that notifications know. `comments_at` is for what you opened.
    told_at: Option<i64>,
    /// The item was not yours at the last look.
    away: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Marks {
    looked: Option<i64>,
    orgs: BTreeSet<String>,
    prs: BTreeMap<String, PrMark>,
    items: BTreeMap<String, ItemMark>,
    pub visited: Option<String>,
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
        Switches { comments: true, checks: true, merged: true, review: true, answered: true, votes: true, mentions: true, assigned: true, items: true }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lens {
    pub now: i64,
    pub day_start: i64,
    pub today: Day,
    pub project: Option<(String, String)>,
    pub focus: Option<PrKey>,
    pub switches: Switches,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupKind {
    MyPrs,
    ToReview,
    StillOpen,
    PlanGaps,
    News,
    DoneToday,
}

impl GroupKind {
    pub fn limit(self) -> usize {
        match self {
            GroupKind::MyPrs | GroupKind::DoneToday => 8,
            GroupKind::ToReview => 6,
            _ => 5,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gap {
    Remaining,
    Estimate,
    Start,
    Finish,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Alert,
    Info,
    Quiet,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reason {
    Comments { count: usize, thread: Option<u32> },
    CheckFailed { name: String, url: Option<String> },
    Conflict,
    Ready,
    AuthorAnswered { thread: Option<u32> },
    Required,
    Optional,
    StillOpen { merged: usize, no_screenshot: bool },
    Gaps(Vec<Gap>),
    ItemComments { count: usize, mentions_me: bool },
    Reopened,
    NewToMe,
    Done(String),
}

impl Reason {
    pub fn text(&self) -> String {
        match self {
            Reason::Comments { count, .. } => plural(*count, "new comment"),
            Reason::CheckFailed { name, .. } => format!("{name} failed"),
            Reason::Conflict => "Conflict".into(),
            Reason::Ready => "Ready, no auto".into(),
            Reason::AuthorAnswered { .. } => "Author answered".into(),
            Reason::Required => "Required".into(),
            Reason::Optional => "Optional".into(),
            Reason::StillOpen { merged, .. } => format!("{} merged", plural(*merged, "PR")),
            Reason::Gaps(gaps) => {
                let hours = gaps.iter().any(|g| matches!(g, Gap::Remaining | Gap::Estimate));
                let dates = gaps.iter().any(|g| matches!(g, Gap::Start | Gap::Finish));
                match (hours, dates) {
                    (true, true) => "Hours, dates".into(),
                    (true, false) => "Hours".into(),
                    _ => "Dates".into(),
                }
            }
            Reason::ItemComments { mentions_me: true, .. } => "Mentions you".into(),
            Reason::ItemComments { count, .. } => plural(*count, "comment"),
            Reason::Reopened => "Reopened".into(),
            Reason::NewToMe => "New to you".into(),
            Reason::Done(state) => state.clone(),
        }
    }

    pub fn tone(&self) -> Tone {
        match self {
            Reason::Comments { .. } | Reason::CheckFailed { .. } | Reason::Conflict | Reason::Gaps(_) => Tone::Alert,
            Reason::Ready | Reason::AuthorAnswered { .. } => Tone::Info,
            _ => Tone::Quiet,
        }
    }

    pub fn needs_me(&self) -> bool {
        matches!(
            self,
            Reason::Comments { .. } | Reason::CheckFailed { .. } | Reason::Conflict | Reason::AuthorAnswered { .. } | Reason::Required
        )
    }
}

fn plural(count: usize, word: &str) -> String {
    format!("{count} {word}{}", if count == 1 { "" } else { "s" })
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Target {
    Pr(PrKey),
    Item(ItemRef),
}

impl Target {
    /// Organization and account that read it.
    pub fn reader(&self) -> (&str, &str) {
        match self {
            Target::Pr(key) => (&key.place.org, &key.place.account),
            Target::Item(item) => (&item.org, &item.account),
        }
    }

    pub fn is_same(&self, other: &Target) -> bool {
        let part = |t: &Target| match t {
            Target::Pr(key) => (true, key.place.org.to_lowercase(), key.id),
            Target::Item(item) => (false, item.org.to_lowercase(), item.id),
        };
        part(self) == part(other)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HomeRow {
    pub target: Target,
    pub name: String,
    pub title: String,
    pub reason: Reason,
    pub more: usize,
    pub when: Option<String>,
    /// The subject's latest change: PR `updated` or work-item `changed`. Primary sort key.
    pub updated: Option<String>,
    pub fresh: bool,
    pub url: String,
    stamp: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HomeGroup {
    pub kind: GroupKind,
    pub rows: Vec<HomeRow>,
    pub idle: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SprintNote {
    pub place: Project,
    pub name: String,
    pub work_days_left: usize,
    pub remaining: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct HomeView {
    pub groups: Vec<HomeGroup>,
    pub need_you: usize,
    pub fresh: usize,
    pub elsewhere: usize,
    pub waiting: Vec<PrKey>,
    pub sprints: Vec<SprintNote>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EventKind {
    Comments,
    CheckFailed,
    Merged,
    ReviewNeeded,
    AuthorAnswered,
    Voted,
    Mentioned,
    Assigned,
    ItemMoved,
    ItemComments,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    pub kind: EventKind,
    pub text: String,
    /// What else happened to the same subject.
    pub detail: String,
    /// The title of the pull request or work item.
    pub title: String,
    pub target: Target,
    pub thread: Option<u32>,
}

/// An event in the list of notifications.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Told {
    pub event: Event,
    pub at: i64,
    pub read: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    pub view: HomeView,
    pub events: Vec<Event>,
    pub marks: Marks,
}

fn mark_key(org: &str, id: u32) -> String {
    format!("{}/{id}", org.to_lowercase())
}

fn code_mark(org: &str) -> String {
    format!("code:{}", org.to_lowercase())
}

fn at(when: &Option<String>) -> i64 {
    when.as_deref().and_then(millis).unwrap_or_default()
}

fn is_testing(state: &str) -> bool {
    let state = state.to_lowercase();
    state.contains("test") || state.contains("deploy")
}

fn is_closed(category: &str) -> bool {
    ["completed", "resolved", "removed"].contains(&category.to_lowercase().as_str())
}

impl PrWatch {
    fn key(&self) -> String {
        mark_key(&self.pr.org, self.pr.id)
    }

    fn name(&self) -> String {
        format!("{} {}", self.pr.repo, self.pr.id)
    }

    fn url(&self) -> String {
        crate::live::web(&self.pr)
    }

    fn failed(&self) -> impl Iterator<Item = &Check> {
        self.checks.iter().flatten().filter(|c| c.blocking && c.failed())
    }

    fn asks_me(&self) -> Option<bool> {
        let mine: Vec<&Reviewer> = self.reviewers.iter().filter(|r| r.me && !r.declined).collect();
        let open = self.status == PrStatus::Active && !self.mine && !self.pr.draft && !mine.is_empty() && mine.iter().all(|r| r.vote == Vote::NoVote);
        open.then(|| mine.iter().any(|r| r.required))
    }

    fn news(&self, since: &PrFacts) -> (usize, Option<u32>) {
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

    fn answer(&self, acted: i64) -> (i64, Option<u32>) {
        let last = at(&self.my_last).max(acted);
        if last == 0 || self.mine || self.status != PrStatus::Active {
            return (0, None);
        }
        let mut best = (at(&self.pushed), None);
        for thread in self.threads.iter().flatten() {
            let said = thread.comments.iter().filter(|c| !c.mine && c.author.id.eq_ignore_ascii_case(&self.creator)).filter_map(|c| millis(&c.when)).max();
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

    fn facts(&self, old: &PrFacts, acted: i64) -> PrFacts {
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

    fn reasons(&self, mark: Option<&PrMark>) -> Vec<(Reason, Option<String>)> {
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

    fn stamp(&self, reasons: &[(Reason, Option<String>)]) -> String {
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
    fn key(&self) -> String {
        mark_key(&self.item.org, self.item.id)
    }

    fn merged(&self) -> Option<usize> {
        let prs = self.prs.as_ref().filter(|p| !p.is_empty())?;
        prs.iter().all(|p| p.status == Some(PrStatus::Completed)).then_some(prs.len())
    }

    fn news(&self, mark: &ItemMark) -> (usize, bool, Option<String>) {
        let new: Vec<&Said> = self.others.iter().flatten().filter(|s| millis(&s.when).unwrap_or_default() > mark.comments_at).collect();
        let last = new.iter().max_by_key(|s| millis(&s.when)).map(|s| s.when.clone());
        (new.len(), new.iter().any(|s| s.mentions_me), last)
    }

    fn reasons(&self, mark: Option<&ItemMark>, sprints: &[CurrentSprint]) -> Vec<(GroupKind, Reason, Option<String>)> {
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

    fn gaps(&self) -> Vec<Gap> {
        let item = &self.item;
        let missing = [
            (item.remaining_work.is_none(), Gap::Remaining),
            (item.original_estimate.is_none(), Gap::Estimate),
            (item.start_date.is_none(), Gap::Start),
            (item.finish_date.is_none(), Gap::Finish),
        ];
        missing.into_iter().filter(|m| m.0).map(|m| m.1).collect()
    }

    fn is_now(&self, sprints: &[CurrentSprint]) -> bool {
        let same = |s: &&CurrentSprint| s.place.org.eq_ignore_ascii_case(&self.item.org) && s.place.project.eq_ignore_ascii_case(&self.item.project);
        let mut here = sprints.iter().filter(same).peekable();
        if here.peek().is_none() {
            return self.category.eq_ignore_ascii_case("InProgress");
        }
        here.any(|s| s.sprint.path.eq_ignore_ascii_case(&self.item.iteration))
    }

    fn stamp(&self, reasons: &[(GroupKind, Reason, Option<String>)]) -> String {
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

    fn url(&self) -> String {
        let part = crate::client::segment;
        format!("https://dev.azure.com/{}/{}/_workitems/edit/{}", part(&self.item.org), part(&self.item.project), self.item.id)
    }
}

impl Marks {
    pub fn is_first(&self) -> bool {
        self.looked.is_none()
    }

    pub fn tracked(&self) -> Vec<(String, u32)> {
        let split = |key: &String| key.rsplit_once('/').and_then(|(org, id)| Some((org.to_string(), id.parse().ok()?)));
        self.prs.iter().filter(|(_, m)| m.active && m.mine).filter_map(|(key, _)| split(key)).collect()
    }

    /// This organization was read before, so what is new in it is news.
    pub fn knows(&self, org: &str) -> bool {
        self.orgs.contains(&org.to_lowercase())
    }

    pub fn comment_count(&self, org: &str, id: u32) -> Option<u32> {
        self.items.get(&mark_key(org, id)).map(|m| m.comments)
    }

    pub fn opened_pr(&mut self, data: &HomeData, key: &PrKey) {
        let Some(watch) = data.prs.iter().find(|p| p.key() == mark_key(&key.place.org, key.id)) else { return };
        let Some(mark) = self.prs.get_mut(&watch.key()) else { return };
        mark.seen = watch.facts(&mark.seen, mark.acted);
        mark.told = mark.seen.clone();
        mark.viewed = watch.stamp(&watch.reasons(Some(mark)));
    }

    pub fn acted_on_pr(&mut self, key: &PrKey, now: i64) {
        if let Some(mark) = self.prs.get_mut(&mark_key(&key.place.org, key.id)) {
            mark.acted = mark.acted.max(now);
        }
    }

    pub fn opened_item(&mut self, data: &HomeData, org: &str, id: u32) {
        let Some(watch) = data.items.iter().find(|i| i.key() == mark_key(org, id)) else { return };
        let Some(mark) = self.items.get_mut(&watch.key()) else { return };
        let last = watch.others.iter().flatten().filter_map(|s| millis(&s.when)).max();
        mark.comments_at = mark.comments_at.max(last.unwrap_or_default());
        mark.comments = mark.comments.max(watch.comments);
        (mark.reopened, mark.fresh) = (false, false);
        mark.viewed = watch.stamp(&watch.reasons(Some(mark), &data.sprints));
    }

    pub fn hide(&mut self, row: &HomeRow) {
        let stamp = Some(row.stamp.clone());
        match &row.target {
            Target::Pr(key) => {
                self.prs.entry(mark_key(&key.place.org, key.id)).and_modify(|m| m.hidden = stamp);
            }
            Target::Item(item) => {
                self.items.entry(mark_key(&item.org, item.id)).and_modify(|m| m.hidden = stamp);
            }
        }
    }
}

pub fn view(data: &HomeData, marks: &Marks, lens: &Lens) -> HomeView {
    let here = |org: &str, project: &str| lens.project.as_ref().is_none_or(|(o, p)| o.eq_ignore_ascii_case(org) && p.eq_ignore_ascii_case(project));
    let mut out = HomeView::default();
    let mut groups: Vec<(GroupKind, Vec<HomeRow>)> =
        [GroupKind::MyPrs, GroupKind::ToReview, GroupKind::StillOpen, GroupKind::PlanGaps, GroupKind::News, GroupKind::DoneToday].map(|k| (k, Vec::new())).into();
    let mut idle = 0;
    for watch in &data.prs {
        let mark = marks.prs.get(&watch.key());
        let mut reasons = watch.reasons(mark);
        let shown = here(&watch.pr.org, &watch.pr.project);
        let mut kind = if watch.mine { GroupKind::MyPrs } else { GroupKind::ToReview };
        if watch.mine && watch.status == PrStatus::Completed && is_today(&watch.closed, lens) {
            kind = GroupKind::DoneToday;
            reasons.push((Reason::Done("Merged".into()), watch.closed.clone()));
        }
        let stamp = if kind == GroupKind::DoneToday { "merged".to_string() } else { watch.stamp(&reasons) };
        if reasons.is_empty() {
            if shown && watch.mine && watch.status == PrStatus::Active {
                idle += 1;
                if !watch.pr.draft {
                    out.waiting.push(watch.pr.key());
                }
            }
            continue;
        }
        if mark.is_some_and(|m| m.hidden.as_ref() == Some(&stamp)) {
            continue;
        }
        let more = reasons.len() - 1;
        let (reason, when) = reasons.swap_remove(0);
        if !shown {
            out.elsewhere += usize::from(reason.needs_me());
            continue;
        }
        let row = HomeRow {
            target: Target::Pr(watch.pr.key()),
            name: watch.name(),
            title: watch.pr.title.clone(),
            fresh: kind != GroupKind::DoneToday && mark.is_none_or(|m| m.viewed != stamp),
            url: watch.url(),
            reason,
            more,
            when,
            updated: Some(watch.pr.last_updated().to_owned()),
            stamp,
        };
        put(&mut groups, kind, row);
    }
    for watch in &data.items {
        if !here(&watch.item.org, &watch.item.project) {
            continue;
        }
        let mark = marks.items.get(&watch.key());
        let mut reasons = watch.reasons(mark, &data.sprints);
        if reasons.is_empty() {
            continue;
        }
        let stamp = watch.stamp(&reasons);
        if mark.is_some_and(|m| m.hidden.as_ref() == Some(&stamp)) {
            continue;
        }
        let more = reasons.len() - 1;
        let (kind, reason, when) = reasons.swap_remove(0);
        let row = HomeRow {
            target: Target::Item(watch.item.reference()),
            name: watch.item.id.to_string(),
            title: watch.item.title.clone(),
            fresh: kind != GroupKind::DoneToday && mark.is_none_or(|m| m.viewed != stamp),
            url: watch.url(),
            reason,
            more,
            when,
            updated: Some(watch.item.changed.clone()),
            stamp,
        };
        put(&mut groups, kind, row);
    }
    for (kind, rows) in &mut groups {
        sort(*kind, rows, data);
    }
    out.waiting.sort_by(|a, b| {
        let newest = |key: &PrKey| data.prs.iter().find(|watch| watch.pr.key() == *key).and_then(|watch| millis(watch.pr.last_updated())).unwrap_or_default();
        newest(b).cmp(&newest(a)).then_with(|| a.id.cmp(&b.id))
    });
    out.need_you = groups.iter().flat_map(|g| &g.1).filter(|r| r.reason.needs_me()).count();
    out.fresh = groups.iter().flat_map(|g| &g.1).filter(|r| r.fresh).count();
    out.groups = groups
        .into_iter()
        .map(|(kind, rows)| HomeGroup { kind, rows, idle: if kind == GroupKind::MyPrs { idle } else { 0 } })
        .filter(|g| !g.rows.is_empty() || g.idle > 0)
        .collect();
    out.sprints = data.sprints.iter().filter(|s| here(&s.place.org, &s.place.project)).filter_map(|s| sprint_note(s, data, lens)).collect();
    out
}

fn is_today(when: &Option<String>, lens: &Lens) -> bool {
    at(when) >= lens.day_start
}

fn put(groups: &mut [(GroupKind, Vec<HomeRow>)], kind: GroupKind, row: HomeRow) {
    if let Some(group) = groups.iter_mut().find(|g| g.0 == kind) {
        group.1.push(row);
    }
}

/// Every Home group orders by the subject's latest update, newest first. Only when two rows
/// were updated at the same time do the old group-specific rules (reason rank, active work,
/// reason timestamp) break the tie.
fn sort(kind: GroupKind, rows: &mut [HomeRow], data: &HomeData) {
    let rank = |reason: &Reason| match reason {
        Reason::Comments { .. } | Reason::AuthorAnswered { .. } => 0,
        Reason::CheckFailed { .. } | Reason::Required => 1,
        Reason::Conflict | Reason::Optional => 2,
        _ => 3,
    };
    let active = |row: &HomeRow| {
        let Target::Item(item) = &row.target else { return false };
        data.items.iter().any(|w| w.key() == mark_key(&item.org, item.id) && w.category.eq_ignore_ascii_case("InProgress"))
    };
    rows.sort_by(|a, b| {
        let newest = |row: &HomeRow| row.updated.as_deref().and_then(millis).unwrap_or_default();
        let by_update = newest(b).cmp(&newest(a));
        if by_update != std::cmp::Ordering::Equal {
            return by_update;
        }
        match kind {
            GroupKind::MyPrs => (rank(&a.reason), -at(&a.when)).cmp(&(rank(&b.reason), -at(&b.when))),
            GroupKind::ToReview => (rank(&a.reason), at(&a.when)).cmp(&(rank(&b.reason), at(&b.when))),
            GroupKind::PlanGaps => (!active(a)).cmp(&(!active(b))),
            _ => (-at(&a.when)).cmp(&(-at(&b.when))),
        }
    });
}

fn sprint_note(current: &CurrentSprint, data: &HomeData, lens: &Lens) -> Option<SprintNote> {
    let finish = Day::from_iso(current.sprint.finish.as_deref()?)?;
    let inside = |w: &&ItemWatch| {
        w.done.is_none()
            && w.item.org.eq_ignore_ascii_case(&current.place.org)
            && w.item.project.eq_ignore_ascii_case(&current.place.project)
            && w.item.iteration.eq_ignore_ascii_case(&current.sprint.path)
    };
    Some(SprintNote {
        place: current.place.clone(),
        name: current.sprint.name.clone(),
        work_days_left: lens.today.work_days_to(finish),
        remaining: data.items.iter().filter(inside).filter_map(|w| w.item.remaining_work).map(|h| h.get()).sum(),
    })
}

struct News {
    kind: EventKind,
    text: String,
    named: bool,
    thread: Option<u32>,
}

fn merged_text(watch: &PrWatch, data: &HomeData) -> Option<String> {
    let has = |w: &&ItemWatch| w.prs.iter().flatten().any(|p| p.org.eq_ignore_ascii_case(&watch.pr.org) && p.id == watch.pr.id);
    let Some(item) = data.items.iter().find(has) else { return Some(format!("Merged: {}", watch.name())) };
    let all: Vec<&LinkedPr> = item.prs.iter().flatten().filter(|p| p.status != Some(PrStatus::Abandoned)).collect();
    if all.iter().any(|p| p.status.is_none()) {
        return Some(format!("Merged: {}", watch.name()));
    }
    let done = all.iter().filter(|p| p.status == Some(PrStatus::Completed)).count();
    (done == all.len()).then(|| format!("Merged: {done} of {} PRs of {}", all.len(), item.item.id))
}

fn news(watch: &PrWatch, mark: &PrMark, now: &PrFacts, data: &HomeData, on: &Switches) -> Vec<News> {
    let mut out = Vec::new();
    let told = &mark.told;
    let mut say = |on: bool, kind: EventKind, text: String, named: bool, thread: Option<u32>| {
        if on {
            out.push(News { kind, text, named, thread });
        }
    };
    if watch.mine && now.merged && !told.merged {
        if let Some(text) = merged_text(watch, data) {
            say(on.merged, EventKind::Merged, text, true, None);
        }
        return out;
    }
    if watch.status != PrStatus::Active {
        return out;
    }
    if watch.mine {
        let (count, thread) = watch.news(told);
        if count > 0 {
            say(on.comments, EventKind::Comments, format!("{} on {}", plural(count, "new comment"), watch.name()), true, thread);
        }
        if let Some(check) = watch.failed().find(|c| !told.failed.contains(&c.id)) {
            say(on.checks, EventKind::CheckFailed, format!("Check failed: {}", check.name), false, None);
        }
        if let Some(old) = &told.votes {
            let voted = watch.reviewers.iter().filter(|r| !r.me && !old.contains(&(r.person.id.clone(), r.vote)));
            for reviewer in voted {
                let did = match reviewer.vote {
                    Vote::Approved | Vote::ApprovedWithSuggestions => "approved",
                    Vote::Waiting => "asks for changes on",
                    Vote::Rejected => "rejected",
                    Vote::NoVote => continue,
                };
                say(on.votes, EventKind::Voted, format!("{} {did} {}", reviewer.person.name, watch.name()), true, None);
            }
        }
        if now.conflict && !told.conflict {
            say(on.checks, EventKind::CheckFailed, "Merge conflict".into(), false, None);
        }
        return out;
    }
    if now.answered > told.answered {
        let thread = watch.answer(mark.acted).1;
        say(on.answered, EventKind::AuthorAnswered, format!("Author answered: {}", watch.name()), true, thread);
    }
    if now.asked && !told.asked {
        say(on.review, EventKind::ReviewNeeded, format!("Review needed: {}", watch.name()), true, None);
    }
    out
}

/// A mention can show up in Azure DevOps a little later than it was written.
const LATE: i64 = 15 * 60_000;
/// A look is stamped when its reply arrives, by the clock of this computer.
const SLACK: i64 = 60_000;

/// What other people did to one work item since the last look, as one event.
fn item_news(watch: &ItemWatch, mark: &ItemMark, told_at: i64, assigned: bool, on: &Switches) -> Option<Event> {
    let id = watch.item.id;
    let new: Vec<&Said> = watch.others.iter().flatten().filter(|s| millis(&s.when).unwrap_or_default() > told_at).collect();
    let mut found: Vec<(EventKind, String)> = Vec::new();
    if let Some(said) = new.iter().filter(|s| s.mentions_me).max_by_key(|s| millis(&s.when)).filter(|_| on.mentions) {
        let who = if said.by.is_empty() { "Somebody" } else { &said.by };
        found.push((EventKind::Mentioned, format!("{who} mentioned you in {id}")));
    }
    if let Some(who) = watch.changed_by.as_ref().filter(|_| !mark.away) {
        if assigned && on.assigned {
            found.push((EventKind::Assigned, format!("{who} assigned {id} to you")));
        }
        if !assigned && on.items && !mark.state.is_empty() && mark.state != watch.item.state {
            found.push((EventKind::ItemMoved, format!("{who} moved {id} to {}", watch.item.state)));
        }
    }
    let plain = new.iter().filter(|s| !s.mentions_me).count();
    if plain > 0 && on.items && !mark.away {
        found.push((EventKind::ItemComments, format!("{} on {id}", plural(plain, "new comment"))));
    }
    let mut found = found.into_iter();
    let (kind, text) = found.next()?;
    let detail = found.map(|f| f.1).collect::<Vec<_>>().join(". ");
    Some(Event { kind, text, detail, title: watch.item.title.clone(), target: Target::Item(watch.item.reference()), thread: None })
}

fn last_said(watch: &ItemWatch) -> i64 {
    watch.others.iter().flatten().filter_map(|s| millis(&s.when)).max().unwrap_or_default()
}

pub fn look(data: &HomeData, marks: &Marks, lens: &Lens) -> Look {
    let mut next = marks.clone();
    let mut events: Vec<Event> = Vec::new();
    let work = data.sources.iter().filter(|s| !matches!(s.state, SourceState::Failed(_))).map(|s| s.org.to_lowercase());
    let code = data.sources.iter().filter(|s| s.state == SourceState::Ok).map(|s| code_mark(&s.org));
    let read: Vec<String> = work.chain(code).collect();
    let focus = lens.focus.as_ref().map(|k| mark_key(&k.place.org, k.id));
    for watch in &data.prs {
        let key = watch.key();
        let known = marks.orgs.contains(&code_mark(&watch.pr.org));
        let since = marks.looked.unwrap_or(lens.now);
        let mark = next.prs.entry(key.clone()).or_insert_with(|| {
            let now = watch.facts(&PrFacts::default(), 0);
            let new = known && millis(&watch.pr.created).is_some_and(|c| c > since);
            let start = PrFacts {
                comments_at: if known { since.min(now.comments_at) } else { now.comments_at },
                failed: if new { Vec::new() } else { now.failed.clone() },
                conflict: !new && now.conflict,
                asked: !known && now.asked,
                answered: if known { since.min(now.answered) } else { now.answered },
                merged: now.merged,
                shut: now.shut.clone(),
                votes: now.votes.clone(),
            };
            let mut mark = PrMark { seen: start.clone(), told: start, ..PrMark::default() };
            if !known {
                mark.viewed = watch.stamp(&watch.reasons(Some(&mark)));
            }
            mark
        });
        (mark.mine, mark.active, mark.last) = (watch.mine, watch.status == PrStatus::Active, lens.now);
        let now = watch.facts(&mark.told, mark.acted);
        if focus.as_ref() == Some(&key) {
            mark.seen = watch.facts(&mark.seen, mark.acted);
            mark.told = now;
            mark.viewed = watch.stamp(&watch.reasons(Some(mark)));
            continue;
        }
        let mut found = news(watch, mark, &now, data, &lens.switches);
        if found.is_empty() {
            mark.told = now;
            continue;
        }
        if mark.sent.is_some_and(|sent| lens.now - sent < QUIET) {
            mark.active |= now.merged && !mark.told.merged;
            continue;
        }
        let first = found.remove(0);
        let twin = |e: &Event| first.kind == EventKind::Merged && e.kind == EventKind::Merged && e.text == first.text;
        let mut detail: Vec<String> = (!first.named).then(|| watch.name()).into_iter().collect();
        detail.extend(found.into_iter().map(|n| n.text));
        if !events.iter().any(twin) {
            events.push(Event { kind: first.kind, text: first.text, detail: detail.join(". "), title: watch.pr.title.clone(), target: Target::Pr(watch.pr.key()), thread: first.thread });
        }
        mark.sent = Some(lens.now);
        mark.told = now;
    }
    for watch in &data.items {
        let known = marks.knows(&watch.item.org);
        let last = last_said(watch);
        let old = marks.items.get(&watch.key());
        let since = marks.looked.unwrap_or(lens.now);
        let mark = next.items.entry(watch.key()).or_insert_with(|| {
            let mut mark = ItemMark {
                comments: watch.comments,
                comments_at: if known { since } else { last.max(since) },
                state: watch.item.state.clone(),
                fresh: known && watch.done.is_none(),
                ..ItemMark::default()
            };
            if !known {
                mark.viewed = watch.stamp(&watch.reasons(Some(&mark), &data.sprints));
            }
            mark
        });
        // It was in the list before, then it was not, and a change since then brought it back.
        let back = old.is_some_and(|m| m.away || marks.looked.is_some_and(|at| m.last < at) && millis(&watch.item.changed).is_some_and(|at| at > m.last - SLACK));
        let assigned = (old.is_none() || back) && watch.done.is_none() && !is_closed(&watch.category);
        mark.fresh |= known && mark.away && watch.done.is_none();
        mark.away = false;
        let told_at = mark.told_at.unwrap_or(since);
        if known {
            events.extend(item_news(watch, mark, told_at, assigned, &lens.switches));
        }
        mark.told_at = Some(told_at.max(last));
        if is_testing(&mark.state) && !is_testing(&watch.item.state) && !is_closed(&watch.category) {
            mark.reopened = true;
        }
        if watch.done.is_some() {
            (mark.reopened, mark.fresh) = (false, false);
        }
        mark.state.clone_from(&watch.item.state);
        mark.last = lens.now;
    }
    for watch in &data.mentions {
        let known = marks.knows(&watch.item.org);
        let since = marks.looked.unwrap_or(lens.now);
        let last = last_said(watch);
        let mark = next.items.entry(watch.key()).or_insert_with(|| ItemMark {
            comments: watch.comments,
            comments_at: last.max(since),
            told_at: known.then_some(since - LATE),
            ..ItemMark::default()
        });
        mark.away = true;
        let told_at = mark.told_at.unwrap_or(since);
        if known {
            events.extend(item_news(watch, mark, told_at, false, &lens.switches));
        }
        mark.told_at = Some(told_at.max(last));
        mark.state.clone_from(&watch.item.state);
        mark.last = lens.now;
    }
    next.orgs.extend(read);
    next.looked = Some(lens.now);
    next.prs.retain(|_, m| lens.now - m.last < FORGET);
    next.items.retain(|_, m| lens.now - m.last < FORGET);
    Look { view: view(data, &next, lens), events, marks: next }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Due {
    Lists,
    Deep,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pace {
    lists: Option<i64>,
    deep: Option<i64>,
    hold: i64,
}

impl Pace {
    pub fn due(&self, now: i64) -> Option<Due> {
        let over = |last: Option<i64>, every: i64| last.is_none_or(|at| now - at >= every);
        if now < self.hold {
            None
        } else if over(self.deep, DEEP_EVERY) {
            Some(Due::Deep)
        } else {
            over(self.lists, LISTS_EVERY).then_some(Due::Lists)
        }
    }

    pub fn done(&mut self, what: Due, now: i64, retry_after: Option<u32>) {
        self.lists = Some(now);
        if what == Due::Deep {
            self.deep = Some(now);
        }
        self.hold = retry_after.map_or(0, |wait| now + i64::from(wait.min(3600)) * 1000);
    }

    /// The server asked to wait.
    pub fn is_held(&self, now: i64) -> bool {
        now < self.hold
    }

    pub fn next(&self) -> i64 {
        let next = |last: Option<i64>, every: i64| last.map_or(0, |at| at + every);
        next(self.lists, LISTS_EVERY).min(next(self.deep, DEEP_EVERY)).max(self.hold)
    }
}

pub fn expiring(book: &Book, today: Day) -> Vec<(String, String, i64)> {
    let left = |h: &crate::accounts::Holder| Some(Day::from_iso(h.expires.as_deref()?)?.since(today));
    book.holders.iter().filter(|h| h.enabled).filter_map(|h| Some((h.org.clone(), h.account.clone(), left(h)?))).filter(|row| row.2 <= 14).collect()
}
