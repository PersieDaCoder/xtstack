use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::accounts::account_book::Book;
use crate::dates::{Day, millis};
use crate::home::home_data::{HomeData, ItemWatch, LinkedPr, PrFacts, PrWatch, Said, SourceState, Switches, is_closed, is_testing};
use crate::home::home_view_model::{HomeRow, HomeView, LATE, Lens, Target, plural, view};
use crate::model::{PrKey, PrStatus, Vote};

const QUIET: i64 = 10 * 60_000;
const FORGET: i64 = 60 * 86_400_000;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PrMark {
    pub(crate) seen: PrFacts,
    told: PrFacts,
    sent: Option<i64>,
    pub(crate) acted: i64,
    pub(crate) mine: bool,
    pub(crate) active: bool,
    pub(crate) viewed: String,
    pub(crate) hidden: Option<String>,
    pub(crate) last: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct ItemMark {
    pub(crate) comments: u32,
    pub(crate) comments_at: i64,
    pub(crate) state: String,
    pub(crate) reopened: bool,
    pub(crate) fresh: bool,
    pub(crate) viewed: String,
    pub(crate) hidden: Option<String>,
    pub(crate) last: i64,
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
    pub(crate) prs: BTreeMap<String, PrMark>,
    pub(crate) items: BTreeMap<String, ItemMark>,
    pub visited: Option<String>,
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

pub(crate) fn mark_key(org: &str, id: u32) -> String {
    format!("{}/{id}", org.to_lowercase())
}

fn code_mark(org: &str) -> String {
    format!("code:{}", org.to_lowercase())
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

pub(crate) struct News {
    pub(crate) kind: EventKind,
    pub(crate) text: String,
    named: bool,
    pub(crate) thread: Option<u32>,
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

pub(crate) fn news(watch: &PrWatch, mark: &PrMark, now: &PrFacts, data: &HomeData, on: &Switches) -> Vec<News> {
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
            events.push(Event {
                kind: first.kind,
                text: first.text,
                detail: detail.join(". "),
                title: watch.pr.title.clone(),
                target: Target::Pr(watch.pr.key()),
                thread: first.thread,
            });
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
        let back = old.is_some_and(|m| {
            m.away || marks.looked.is_some_and(|at| m.last < at) && millis(&watch.item.changed).is_some_and(|at| at > m.last - SLACK)
        });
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

pub fn expiring(book: &Book, today: Day) -> Vec<(String, String, i64)> {
    let left = |h: &crate::accounts::account_book::Holder| Some(Day::from_iso(h.expires.as_deref()?)?.since(today));
    book.holders
        .iter()
        .filter(|h| h.enabled)
        .filter_map(|h| Some((h.org.clone(), h.account.clone(), left(h)?)))
        .filter(|row| row.2 <= 14)
        .collect()
}
