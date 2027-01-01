//! What Home and the notifications need: your pull requests with threads and checks, your issues,
//! the issues where somebody named you, and the current milestones.

use std::collections::HashSet;
use std::sync::Mutex;

use serde_json::{Value, json};

use crate::accounts::credentials::{Connection, Import};
use crate::ado_http::client::{AdoError, Transport, segment};
use crate::ado_http::read_helpers::{is_expected, number, par_map, text};
use crate::connectors::github_client::{Hub, is_chosen, second, sign_in_all, wait};
use crate::connectors::github_forms::{current, milestones};
use crate::connectors::github_items::{CLOSED, category, issues, item_comments, my_open_issues, work_item};
use crate::connectors::github_pull_detail::{checks_of, talk_of};
use crate::connectors::github_pulls::{Extra, With, by_number, commit_lists, contribute, find, my_done, my_open, status};
use crate::connectors::github_search::{mentioning, mentions_me};
use crate::dates::{Day, millis, now};
use crate::home::home_data::{CurrentSprint, HomeData, ItemWatch, LinkedPr, Me, PrWatch, Said, Source, SourceState};
use crate::home::read_home::{HomeAsk, HomeLoad};
use crate::model::{ItemComment, PrStatus, PullRequest};

const MENTION_DAYS: i64 = 7;
const DAY: i64 = 86_400_000;
const LINKED: usize = 50;

#[derive(Default)]
struct Notes(Mutex<(Vec<String>, Option<u32>)>);

impl Notes {
    fn add(&self, error: &AdoError, quiet: bool) {
        let mut held = self.0.lock().unwrap_or_else(|e| e.into_inner());
        held.1 = held.1.max(error.retry_after);
        let line = error.to_string();
        if !quiet && !held.0.contains(&line) {
            held.0.push(line);
        }
    }

    fn keep<T>(&self, result: Result<T, AdoError>) -> Option<T> {
        result.map_err(|error| self.add(&error, false)).ok()
    }
}

/// A repository and the accounts that can sign in for it.
struct Home<'h, 'a> {
    org: String,
    hubs: Vec<&'h Hub<'a>>,
}

pub(crate) fn load_home(web: &dyn Transport, found: &Import, ask: &HomeAsk) -> HomeLoad {
    let notes = Notes(Mutex::new((found.problems.clone(), None)));
    let connections: Vec<&Connection> = found.connections.iter().collect();
    let (hubs, refused) = sign_in_all(web, &connections);
    refused.iter().for_each(|(_, error)| notes.add(error, false));
    let mut homes: Vec<Home> = Vec::new();
    for connection in &connections {
        if !homes.iter().any(|h| h.org.eq_ignore_ascii_case(&connection.org)) {
            homes.push(Home { org: connection.org.clone(), hubs: Vec::new() });
        }
    }
    for hub in &hubs {
        if let Some(home) = homes.iter_mut().find(|h| h.org.eq_ignore_ascii_case(&hub.connection.org))
            && !home.hubs.iter().any(|h| h.is_me(&hub.login))
        {
            home.hubs.push(hub);
        }
    }
    let mut data = HomeData::default();
    for home in &homes {
        for hub in &home.hubs {
            let own = ask.emails.iter().filter(|(a, _)| hub.is_me(a)).map(|(_, email)| email.trim().to_lowercase());
            let mut emails: Vec<String> = own.filter(|e| !e.is_empty()).collect();
            if emails.is_empty() {
                emails.push(hub.login.to_lowercase());
            }
            data.me.push(Me { org: home.org.clone(), account: hub.login.clone(), id: hub.login.clone(), emails });
        }
    }
    let read = par_map(&homes, |home| {
        std::thread::scope(|scope| {
            let work = scope.spawn(|| work_of(home, found, ask, &notes));
            let pulls = pulls_of(home, found, ask, &data.me, &notes);
            (pulls, wait(work))
        })
    });
    for (home, ((prs, state), work)) in homes.iter().zip(read) {
        let lost = refused.iter().find(|(c, _)| c.org.eq_ignore_ascii_case(&home.org)).map(|(_, e)| SourceState::Failed(e.to_string()));
        data.prs.extend(prs);
        data.items.extend(work.items);
        data.mentions.extend(work.mentions);
        data.sprints.extend(work.sprints);
        data.sources.push(Source {
            org: home.org.clone(),
            accounts: home.hubs.iter().map(|h| h.login.clone()).collect(),
            state: if home.hubs.is_empty() { lost.unwrap_or(SourceState::Failed("not signed in".into())) } else { state },
        });
    }
    let (problems, retry_after) = notes.0.into_inner().unwrap_or_else(|e| e.into_inner());
    data.problems = problems;
    HomeLoad { data, retry_after }
}

fn pulls_of(home: &Home, found: &Import, ask: &HomeAsk, me: &[Me], notes: &Notes) -> (Vec<PrWatch>, SourceState) {
    let mut hubs = home.hubs.clone();
    hubs.sort_by_key(|hub| !is_chosen(found, hub, true));
    let mut all: Vec<(PullRequest, Extra, &Hub)> = Vec::new();
    let (mut state, mut read) = (SourceState::Ok, false);
    for hub in &hubs {
        let chosen = is_chosen(found, hub, true);
        if !chosen && hubs.iter().any(|h| is_chosen(found, h, true)) {
            continue;
        }
        let mut searches = my_open(hub);
        if ask.include_closed {
            searches.extend(my_done(hub, false, ""));
        } else if !ask.since.is_empty() {
            searches.extend(my_done(hub, true, &ask.since));
        }
        match find(hub, &searches, With { threads: true, ..With::default() }, "list pull requests") {
            Ok(pulls) => {
                read = true;
                for (pr, extra) in pulls {
                    if !all.iter().any(|a| a.0.id == pr.id) {
                        all.push((pr, extra, hub));
                    }
                }
            }
            Err(error) => {
                let quiet = is_expected(&error);
                state = if quiet { SourceState::NoCode } else { SourceState::Failed(error.to_string()) };
                notes.add(&error, quiet);
            }
        }
    }
    let Some(hub) = hubs.first().copied().filter(|_| read) else { return (Vec::new(), state) };
    if !ask.include_closed
        && let Some(since) = millis(&ask.since)
    {
        // The search takes a day, and the day starts at another moment here.
        let recent = |extra: &Extra| extra.closed.as_deref().and_then(millis).is_none_or(|at| at >= since);
        all.retain(|(pr, extra, _)| pr.status == PrStatus::Active || recent(extra));
    }
    let here = |org: &str| org.eq_ignore_ascii_case(&home.org);
    let gone: Vec<u32> =
        ask.marks.tracked().into_iter().filter(|(org, id)| here(org) && !all.iter().any(|a| a.0.id == *id)).map(|t| t.1).collect();
    if !gone.is_empty() {
        all.extend(notes.keep(by_number(hub, &gone)).into_iter().flatten().map(|(pr, extra)| (pr, extra, hub)));
    }
    let old = |pr: &PullRequest| ask.before.iter().flat_map(|b| &b.prs).find(|w| w.pr.id == pr.id && here(&w.pr.org));
    // Commits are read once for each push.
    let known = |pr: &PullRequest, extra: &Extra| old(pr).is_some_and(|o| o.head == extra.head && o.pr.contributors_loaded);
    let fresh: Vec<u32> = all.iter().filter(|(pr, extra, _)| extra.commits.is_none() && !known(pr, extra)).map(|a| a.0.id).collect();
    if !fresh.is_empty() {
        for (id, commits) in notes.keep(commit_lists(hub, &fresh)).unwrap_or_default() {
            if let Some((pr, extra, _)) = all.iter_mut().find(|a| a.0.id == id) {
                contribute(pr, &commits);
                extra.commits = Some(commits);
            }
        }
    }
    let emails: Vec<&String> = me.iter().filter(|m| here(&m.org)).flat_map(|m| &m.emails).collect();
    let watched = par_map(&all, |(pr, extra, hub)| watch(hub, pr, extra, old(pr), ask, &emails, notes));
    (watched, SourceState::Ok)
}

fn watch(hub: &Hub, pr: &PullRequest, extra: &Extra, old: Option<&PrWatch>, ask: &HomeAsk, emails: &[&String], notes: &Notes) -> PrWatch {
    let mut pr = pr.clone();
    let mut mine = hub.is_me(&extra.creator);
    let mut pushed = old.and_then(|o| o.pushed.clone());
    match (&extra.commits, old) {
        (Some(commits), _) => {
            mine |= commits.iter().any(|c| hub.is_me(&c.author) || emails.iter().any(|e| **e == c.email));
            if commits.len() > 1 || old.is_some_and(|o| o.head != extra.head) {
                pushed = commits.last().map(|c| c.when.clone());
            }
        }
        (None, Some(old)) => {
            mine |= old.mine;
            pr.main_contributor.clone_from(&old.pr.main_contributor);
            pr.main_contributor_commits = old.pr.main_contributor_commits;
            pr.contributors_loaded = old.pr.contributors_loaded && old.head == extra.head;
        }
        (None, None) => {}
    }
    let mut watch = PrWatch {
        status: pr.status,
        creator: extra.creator.clone(),
        repo_id: extra.repo_id.clone(),
        project_id: extra.repo_id.clone(),
        head: extra.head.clone(),
        mine,
        auto_complete: pr.auto_complete,
        reviewers: extra.reviewers.clone(),
        checks: old.and_then(|o| o.checks.clone()),
        threads: old.and_then(|o| o.threads.clone()),
        my_last: old.and_then(|o| o.my_last.clone()),
        pushed,
        closed: extra.closed.clone(),
        pr,
    };
    let reviewing = extra.reviewed || watch.reviewers.iter().any(|r| r.me);
    let changed = ask.changed.iter().any(|(org, id)| *id == watch.pr.id && org.eq_ignore_ascii_case(&watch.pr.org));
    let read = ask.deep || old.is_none() || changed;
    if watch.status != PrStatus::Active || !read || !(mine || reviewing) {
        return watch;
    }
    if let Some(talk) = notes.keep(talk_of(hub, watch.pr.id)) {
        watch.pr.open_threads = talk.open();
        watch.pr.threads_loaded = true;
        (watch.threads, watch.my_last) = (Some(talk.threads), talk.my_last);
    }
    // That a token may not see the checks is told on the page of the pull request.
    if let Some((checks, _)) = notes.keep(checks_of(hub, watch.pr.id)) {
        watch.checks = Some(checks);
    }
    watch
}

#[derive(Default)]
struct Work {
    items: Vec<ItemWatch>,
    mentions: Vec<ItemWatch>,
    sprints: Vec<CurrentSprint>,
}

fn work_of(home: &Home, found: &Import, ask: &HomeAsk, notes: &Notes) -> Work {
    let here = |org: &str| org.eq_ignore_ascii_case(&home.org);
    let mut out = Work::default();
    let old = ask.before.as_ref().filter(|_| !ask.deep || ask.prs_only);
    if let Some(before) = old {
        out.sprints = before.sprints.iter().filter(|s| here(&s.place.org)).cloned().collect();
    }
    let hubs: Vec<&Hub> = home.hubs.iter().copied().filter(|hub| !ask.prs_only && is_chosen(found, hub, false)).collect();
    if let Some(hub) = hubs.first().filter(|_| old.is_none()) {
        match milestones(hub) {
            Ok(all) => {
                let sprint = |sprint: &crate::model::Sprint| CurrentSprint { place: hub.place(), sprint: sprint.clone() };
                out.sprints =
                    Day::from_iso(&crate::dates::iso(now())).map(|today| current(&all, today).map(sprint).collect()).unwrap_or_default();
            }
            Err(error) => notes.add(&error, is_expected(&error)),
        }
    }
    let mut seen = HashSet::new();
    let lists = par_map(&hubs, |hub| (items_of(hub, ask, notes), mentioning(hub, now() - MENTION_DAYS * DAY)));
    for (hub, (items, mentions)) in hubs.iter().zip(lists) {
        out.items.extend(items.into_iter().filter(|w| seen.insert(w.item.id)));
        // Only for notifications, so a failure makes no noise.
        let named = mentions.map_err(|error| notes.add(&error, true)).unwrap_or_default();
        let named: Vec<ItemWatch> = named.iter().filter_map(|issue| item_watch(hub, issue)).filter(|w| seen.insert(w.item.id)).collect();
        out.mentions.extend(with_comments(hub, named, ask, notes).into_iter().map(|w| ItemWatch { category: String::new(), ..w }));
    }
    out
}

fn item_watch(hub: &Hub, issue: &Value) -> Option<ItemWatch> {
    let item = work_item(hub, issue)?;
    Some(ItemWatch {
        category: category(&item.state).to_owned(),
        comments: number(issue, "/comments").unwrap_or_default(),
        others: None,
        prs: None,
        screenshot: None,
        done: None,
        // The lists of GitHub do not say who made the last change.
        changed_by: None,
        item,
    })
}

/// Your open issues, and those that you closed since the start of the day.
fn items_of(hub: &Hub, ask: &HomeAsk, notes: &Notes) -> Vec<ItemWatch> {
    let since = millis(&ask.since);
    let done = || {
        let since = since.map(second).unwrap_or_default();
        let filter = format!("state=closed&assignee={}&since={since}", segment(&hub.login));
        issues(hub, &filter, "list issues that you closed")
    };
    let (open, closed) = std::thread::scope(|scope| {
        let closed = scope.spawn(|| if since.is_some() { done() } else { Ok(Vec::new()) });
        (my_open_issues(hub), wait(closed))
    });
    let mut out: Vec<ItemWatch> = notes.keep(open).unwrap_or_default().iter().filter_map(|issue| item_watch(hub, issue)).collect();
    for issue in notes.keep(closed).unwrap_or_default() {
        let when = text(&issue, "/closed_at");
        if let Some(watch) = item_watch(hub, &issue).filter(|w| w.item.state == CLOSED && millis(&when) >= since) {
            out.push(ItemWatch { done: Some(when), ..watch });
        }
    }
    let ids: Vec<u32> = out.iter().map(|w| w.item.id).collect();
    for ids in ids.chunks(LINKED) {
        let Some(links) = notes.keep(linked(hub, ids)) else { continue };
        for watch in &mut out {
            if let Some((_, prs)) = links.iter().find(|(id, _)| *id == watch.item.id) {
                watch.prs = Some(prs.clone());
            }
        }
    }
    with_comments(hub, out, ask, notes)
}

/// The pull requests that close these issues.
fn linked(hub: &Hub, ids: &[u32]) -> Result<Vec<(u32, Vec<LinkedPr>)>, AdoError> {
    const PRS: &str =
        "closedByPullRequestsReferences(first:20,includeClosedPrs:true){nodes{number state closedAt repository{nameWithOwner}}}";
    let parts: String = ids.iter().map(|id| format!(" i{id}:issue(number:{id}){{{PRS}}}")).collect();
    let query = format!("query($owner:String!,$name:String!){{repository(owner:$owner,name:$name){{databaseId{parts}}}}}");
    let (data, _) = hub.graph(&query, json!({}), "read linked pull requests")?;
    let row = |node: &Value| {
        let org = format!("github:{}", text(node, "/repository/nameWithOwner"));
        Some(LinkedPr {
            org: if org.eq_ignore_ascii_case(&hub.connection.org) { hub.connection.org.clone() } else { org },
            id: number(node, "/number")?,
            status: Some(status(node)),
            closed: node.get("closedAt").and_then(Value::as_str).map(str::to_owned),
        })
    };
    let rows = |id: &u32| {
        let nodes = data.pointer(&format!("/repository/i{id}/closedByPullRequestsReferences/nodes"))?.as_array()?;
        Some((*id, nodes.iter().filter_map(row).collect()))
    };
    Ok(ids.iter().filter_map(rows).collect())
}

/// Reads the comments of an issue only when there are more than before.
fn with_comments(hub: &Hub, items: Vec<ItemWatch>, ask: &HomeAsk, notes: &Notes) -> Vec<ItemWatch> {
    let before: Vec<&ItemWatch> = ask.before.iter().flat_map(|b| b.items.iter().chain(&b.mentions)).collect();
    let read = par_map(&items, |watch| {
        let (org, id) = (&watch.item.org, watch.item.id);
        let old = before.iter().find(|w| w.item.id == id && w.item.org.eq_ignore_ascii_case(org));
        if let Some(old) = old.filter(|o| o.comments == watch.comments && o.others.is_some()) {
            return old.others.clone();
        }
        // The first look at a repository only learns how many comments there are.
        let known = ask.marks.comment_count(org, id);
        if !known.map_or(watch.comments > 0 && ask.marks.knows(org), |known| watch.comments > known) {
            return None;
        }
        let comments = notes.keep(item_comments(hub, id, watch.comments))?;
        let said = |c: &ItemComment| Said { when: c.when.clone(), mentions_me: mentions_me(hub, c), by: c.author.name.clone() };
        Some(comments.iter().filter(|c| !c.mine).map(said).collect())
    });
    items.into_iter().zip(read).map(|(watch, others)| ItemWatch { others, ..watch }).collect()
}
