use serde::{Deserialize, Serialize};

use crate::dates::{Day, millis};
use crate::home::home_data::{CurrentSprint, HomeData, ItemWatch, Switches, at};
use crate::home::home_events::{Marks, mark_key};
use crate::model::{ItemRef, PrKey, PrStatus, Project};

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

pub(crate) fn plural(count: usize, word: &str) -> String {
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
    pub(crate) stamp: String,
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

pub fn view(data: &HomeData, marks: &Marks, lens: &Lens) -> HomeView {
    let here = |org: &str, project: &str| {
        lens.project.as_ref().is_none_or(|(o, p)| o.eq_ignore_ascii_case(org) && p.eq_ignore_ascii_case(project))
    };
    let mut out = HomeView::default();
    let mut groups: Vec<(GroupKind, Vec<HomeRow>)> =
        [GroupKind::MyPrs, GroupKind::ToReview, GroupKind::StillOpen, GroupKind::PlanGaps, GroupKind::News, GroupKind::DoneToday]
            .map(|k| (k, Vec::new()))
            .into();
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
        let newest = |key: &PrKey| {
            data.prs.iter().find(|watch| watch.pr.key() == *key).and_then(|watch| millis(watch.pr.last_updated())).unwrap_or_default()
        };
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

/// A mention can show up in Azure DevOps a little later than it was written.
pub(crate) const LATE: i64 = 15 * 60_000;
