//! Home for GitLab: what waits for you, with the facts that notifications compare.

use std::collections::HashSet;
use std::sync::Mutex;

use serde_json::Value;

use crate::accounts::credentials::{Connection, Import};
use crate::ado_http::client::{AdoError, Transport, segment};
use crate::ado_http::read_helpers::{is_expected, list, par_map, text};
use crate::connectors::gitlab_changes::versions;
use crate::connectors::gitlab_client::{Desk, is_routed, person};
use crate::connectors::gitlab_issues::{category, is_system, last_actor, my_issues, names, org_of, raw_notes, work_item};
use crate::connectors::gitlab_lists::{iid, sorted, unread_vote};
use crate::connectors::gitlab_merge_requests::{
    checks, commits, is_mine, last_said, my_last, my_merge_requests, open_count, pull_request, raw_merge_request, status, threads, votes,
};
use crate::connectors::gitlab_pickers::{current_sprints, mentions};
use crate::dates::{millis, now};
use crate::home::home_data::{CurrentSprint, HomeData, ItemWatch, LinkedPr, Me, PrWatch, Said, Source, SourceState};
use crate::home::read_home::{HomeAsk, HomeLoad};
use crate::model::{PrStatus, Reviewer, Vote, main_contributor};
use crate::pull_requests::read_pr_lists::keep_later;

const MENTION_DAYS: i64 = 7 * 86_400_000;

/// Collects what went wrong, each line once, and the longest time to wait.
#[derive(Default)]
struct Problems(Mutex<(Vec<String>, Option<u32>)>);

impl Problems {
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

pub(crate) fn home(web: &dyn Transport, found: &Import, ask: &HomeAsk) -> HomeLoad {
    let problems = Problems(Mutex::new((found.problems.clone(), None)));
    let connections: Vec<&Connection> = found.connections.iter().collect();
    let (desks, refused) = sorted(web, found, &connections, true);
    refused.iter().for_each(|(_, error)| problems.add(error, false));
    let me: Vec<Me> = desks.iter().map(|desk| identity(desk, ask)).collect();
    let work: Vec<&Desk> = desks.iter().filter(|d| !ask.prs_only && is_routed(found, d, false)).collect();
    let (pulls, sprints, listed, others) = std::thread::scope(|scope| {
        let sprints = scope.spawn(|| sprints(&work, ask, &problems));
        let listed = scope.spawn(|| par_map(&work, |desk| issues(desk, ask, &problems)));
        let others = scope.spawn(|| par_map(&work, |desk| problems.keep(mentions(desk, now() - MENTION_DAYS)).unwrap_or_default()));
        let pulls = par_map(&desks, |desk| pull_requests(desk, found, ask, &problems));
        let wait = "a read ended early";
        (pulls, sprints.join().expect(wait), listed.join().expect(wait), others.join().expect(wait))
    });
    let mut data = HomeData { sprints, ..HomeData::default() };
    let mut seen = HashSet::new();
    for (watched, _) in &pulls {
        data.prs.extend(watched.iter().filter(|w| seen.insert((w.pr.org.to_lowercase(), w.pr.id))).cloned());
    }
    let mut seen = HashSet::new();
    data.items = listed.into_iter().flatten().filter(|w| seen.insert((w.item.org.to_lowercase(), w.item.id))).collect();
    for (item, said) in others.into_iter().flatten() {
        let key = (item.org.to_lowercase(), item.id);
        let said = Said { when: said.when, mentions_me: true, by: said.author.name };
        // Several mentions in one issue are one row.
        let old = data.mentions.iter_mut().find(|w| w.item.id == item.id && w.item.org == item.org);
        if let Some(watch) = old {
            let all = watch.others.get_or_insert_default();
            if !all.contains(&said) {
                all.push(said);
            }
        } else if !seen.contains(&key) {
            data.mentions.push(ItemWatch {
                category: category(&item.state).into(),
                comments: 0,
                others: Some(vec![said]),
                prs: None,
                screenshot: None,
                done: None,
                changed_by: None,
                item,
            });
        }
    }
    data.sources = sources(&desks, &refused, pulls.into_iter().map(|p| p.1).collect());
    for one in me {
        if !data.me.contains(&one) {
            data.me.push(one);
        }
    }
    let (lines, retry_after) = problems.0.into_inner().unwrap_or_else(|e| e.into_inner());
    data.problems = lines;
    HomeLoad { data, retry_after }
}

fn identity(desk: &Desk, ask: &HomeAsk) -> Me {
    let own = ask.emails.iter().filter(|(account, _)| account.eq_ignore_ascii_case(&desk.me.username));
    let emails = own.map(|(_, email)| email.trim().to_lowercase()).filter(|e| !e.is_empty()).collect();
    Me { org: desk.org().to_owned(), account: desk.me.username.clone(), id: desk.me.id.to_string(), emails }
}

/// One line for each project. With more accounts, the best answer counts.
fn sources(desks: &[Desk], refused: &[(&Connection, AdoError)], states: Vec<SourceState>) -> Vec<Source> {
    let mut out: Vec<Source> = Vec::new();
    let mut add = |org: &str, account: String, state: SourceState| match out.iter_mut().find(|s| s.org.eq_ignore_ascii_case(org)) {
        Some(source) => {
            source.accounts.push(account);
            if source.state != SourceState::Ok && state == SourceState::Ok {
                source.state = state;
            }
        }
        None => out.push(Source { org: org.to_owned(), accounts: vec![account], state }),
    };
    for (desk, state) in desks.iter().zip(states) {
        add(desk.org(), desk.me.username.clone(), state);
    }
    for (connection, error) in refused {
        add(&connection.org, connection.account.clone().unwrap_or_default(), SourceState::Failed(error.to_string()));
    }
    out
}

fn sprints(work: &[&Desk], ask: &HomeAsk, problems: &Problems) -> Vec<CurrentSprint> {
    if let Some(before) = ask.before.as_ref().filter(|_| !ask.deep) {
        return before.sprints.iter().filter(|s| work.iter().any(|d| d.org().eq_ignore_ascii_case(&s.place.org))).cloned().collect();
    }
    let read = par_map(work, |desk| current_sprints(desk));
    let mut out: Vec<CurrentSprint> = Vec::new();
    for (desk, sprints) in work.iter().zip(read) {
        match sprints {
            Ok(sprints) => out.extend(sprints.into_iter().map(|sprint| CurrentSprint { place: desk.place(), sprint })),
            Err(error) => problems.add(&error, is_expected(&error)),
        }
    }
    out
}

/// Your open issues, and those that were closed today.
fn issues(desk: &Desk, ask: &HomeAsk, problems: &Problems) -> Vec<ItemWatch> {
    let done = || {
        if ask.since.is_empty() {
            return Ok(Vec::new());
        }
        let from = segment(&ask.since);
        let path = format!("/issues?scope=all&state=closed&assignee_id={}&updated_after={from}&order_by=updated_at", desk.me.id);
        desk.list(&path, "list closed issues")
    };
    let (open, done) = std::thread::scope(|scope| {
        let done = scope.spawn(done);
        (my_issues(desk), done.join().expect("a read ended early"))
    });
    let mut values = problems.keep(open).unwrap_or_default();
    let since = millis(&ask.since).unwrap_or_default();
    let today = |v: &Value| millis(&text(v, "/closed_at")).is_some_and(|at| at >= since);
    values.extend(problems.keep(done).unwrap_or_default().into_iter().filter(today));
    par_map(&values, |value| item_watch(desk, value, ask, problems)).into_iter().flatten().collect()
}

fn item_watch(desk: &Desk, value: &Value, ask: &HomeAsk, problems: &Problems) -> Option<ItemWatch> {
    let item = work_item(desk, value)?;
    let same = |w: &&ItemWatch| w.item.id == item.id && w.item.org.eq_ignore_ascii_case(&item.org);
    let old = ask.before.iter().flat_map(|b| &b.items).find(same);
    let count = |path: &str| value.pointer(path).and_then(Value::as_u64).unwrap_or_default() as u32;
    let comments = count("/user_notes_count");
    let known = ask.marks.knows(&item.org);
    let moved = old.is_none_or(|o| o.item.rev != item.rev);
    // The comments are read only when their number grew since you saw them.
    let grew = ask.marks.comment_count(&item.org, item.id).map_or(known && comments > 0, |seen| comments > seen);
    let others = if grew && (moved || old.is_some_and(|o| o.others.is_none())) {
        problems.keep(raw_notes(desk, item.id)).map(|notes| {
            let other = |n: &&Value| !is_system(n) && !desk.is_me(n.get("author"));
            let said = |n: &Value| Said {
                when: text(n, "/created_at"),
                mentions_me: names(&text(n, "/body"), &desk.me.username),
                by: text(n, "/author/name"),
            };
            notes.iter().filter(other).map(said).collect()
        })
    } else {
        old.and_then(|o| o.others.clone()).filter(|_| grew)
    };
    let prs = if count("/merge_requests_count") == 0 {
        Some(Vec::new())
    } else if ask.deep || moved {
        problems.keep(linked(desk, item.id))
    } else {
        old.and_then(|o| o.prs.clone())
    };
    let changed_by = if known && moved {
        last_actor(desk, item.id).map(|(who, _)| who).filter(|who| who.id != desk.me.id.to_string()).map(|who| who.name)
    } else {
        old.and_then(|o| o.changed_by.clone())
    };
    let closed = text(value, "/closed_at");
    Some(ItemWatch {
        category: category(&item.state).into(),
        comments,
        others,
        prs,
        screenshot: None,
        done: (category(&item.state) == "Completed").then_some(closed),
        changed_by,
        item,
    })
}

fn linked(desk: &Desk, id: u32) -> Result<Vec<LinkedPr>, AdoError> {
    let found = desk.list(&format!("/issues/{id}/related_merge_requests"), "read the merge requests")?;
    Ok(found
        .iter()
        .map(|m| LinkedPr { org: org_of(desk, m), id: iid(m), status: Some(status(m)), closed: closed(m) })
        .filter(|p| p.id > 0)
        .collect())
}

fn closed(value: &Value) -> Option<String> {
    ["/merged_at", "/closed_at"].iter().map(|p| text(value, p)).find(|when| !when.is_empty())
}

fn pull_requests(desk: &Desk, found: &Import, ask: &HomeAsk, problems: &Problems) -> (Vec<PrWatch>, SourceState) {
    let routed = is_routed(found, desk, true);
    let open = my_merge_requests(desk, if ask.include_closed { "state=all" } else { "state=opened" });
    let mut values = match open {
        Ok(values) => values,
        Err(error) => {
            // Merge requests can be off in the project.
            problems.add(&error, is_expected(&error));
            let state = if is_expected(&error) { SourceState::NoCode } else { SourceState::Failed(error.to_string()) };
            return (Vec::new(), state);
        }
    };
    if !ask.include_closed && !ask.since.is_empty() && routed {
        let path = format!(
            "/merge_requests?scope=all&state=merged&author_id={}&updated_after={}&order_by=updated_at",
            desk.me.id,
            segment(&ask.since)
        );
        values.extend(problems.keep(desk.list(&path, "list merged merge requests")).unwrap_or_default());
    }
    let mut seen = HashSet::new();
    values.retain(|v| seen.insert(iid(v)));
    // One that was open at the last look and is not in the lists any more was merged, closed or given away.
    let tracked = ask.marks.tracked().into_iter().filter(|(org, id)| org.eq_ignore_ascii_case(desk.org()) && !seen.contains(id));
    let gone: Vec<u32> = tracked.map(|t| t.1).collect();
    if routed {
        for value in par_map(&gone, |id| raw_merge_request(desk, *id)) {
            values.extend(problems.keep(value));
        }
    }
    let watched = par_map(&values, |value| watch(desk, value, ask, problems));
    (watched.into_iter().flatten().collect(), SourceState::Ok)
}

/// A row of a list has no votes, so those of the last look stay until they are read.
fn listed_reviewers(desk: &Desk, value: &Value, old: Option<&PrWatch>) -> Vec<Reviewer> {
    let row = |user: &Value| {
        let person = person(user);
        let vote = old.and_then(|o| o.reviewers.iter().find(|r| r.person.id == person.id)).map_or(Vote::NoVote, |r| r.vote);
        Reviewer { person, vote, required: false, declined: false, me: desk.is_me(Some(user)) }
    };
    list(value, "reviewers").iter().map(row).collect()
}

fn watch(desk: &Desk, value: &Value, ask: &HomeAsk, problems: &Problems) -> Option<PrWatch> {
    let mut pr = pull_request(desk, value, unread_vote(desk, value))?;
    let same = |w: &&PrWatch| w.pr.id == pr.id && w.pr.org.eq_ignore_ascii_case(&pr.org);
    let old = ask.before.iter().flat_map(|b| &b.prs).find(same);
    let head = text(value, "/sha");
    match old.filter(|o| o.head == head && !head.is_empty() && o.pr.contributors_loaded) {
        Some(old) => {
            pr.main_contributor.clone_from(&old.pr.main_contributor);
            pr.main_contributor_commits = old.pr.main_contributor_commits;
            pr.contributors_loaded = true;
        }
        None => {
            if let Some(all) = problems.keep(commits(desk, pr.id)) {
                (pr.main_contributor, pr.main_contributor_commits) = main_contributor(&all).unwrap_or_default();
                pr.contributors_loaded = true;
            }
        }
    }
    let mine = is_mine(desk, value);
    let project = value.get("project_id").and_then(Value::as_u64).map(|id| id.to_string()).unwrap_or_default();
    let mut watch = PrWatch {
        status: pr.status,
        creator: value.get("author").map(person).unwrap_or_default().id,
        repo_id: project.clone(),
        project_id: project,
        head,
        mine,
        auto_complete: pr.auto_complete,
        reviewers: listed_reviewers(desk, value, old),
        checks: old.and_then(|o| o.checks.clone()),
        threads: old.and_then(|o| o.threads.clone()),
        my_last: old.and_then(|o| o.my_last.clone()),
        pushed: old.and_then(|o| o.pushed.clone()),
        closed: closed(value),
        pr,
    };
    let reviewing = !mine && watch.reviewers.iter().any(|r| r.me);
    let id = watch.pr.id;
    let changed = ask.changed.iter().any(|(org, n)| *n == id && org.eq_ignore_ascii_case(&watch.pr.org));
    let read = ask.deep || changed || old.is_none_or(|o| o.pr.updated != watch.pr.updated && o.threads.is_none());
    if watch.status == PrStatus::Active && read && (mine || reviewing) {
        let ((reviewers, approvals, failed), whole, talk) = std::thread::scope(|scope| {
            let votes = scope.spawn(|| votes(desk, value));
            let whole = scope.spawn(|| raw_merge_request(desk, id));
            let talk = threads(desk, id);
            let wait = "a read ended early";
            (votes.join().expect(wait), whole.join().expect(wait), talk)
        });
        failed.iter().for_each(|error| problems.add(error, false));
        watch.reviewers = reviewers;
        if let Some(talk) = problems.keep(talk) {
            (watch.pr.open_threads, watch.pr.threads_loaded) = (open_count(&talk), true);
            keep_later(&mut watch.pr.updated, &last_said(&talk));
            (watch.my_last, watch.threads) = (my_last(&talk), Some(talk));
        }
        if let Some(whole) = problems.keep(whole) {
            let settings = desk.settings().unwrap_or_default();
            watch.checks = Some(checks(&whole, &settings, &approvals));
        }
        if reviewing
            && watch.my_last.is_some()
            && let Some(turns) = problems.keep(versions(desk, id))
        {
            watch.pushed = turns.last().filter(|_| turns.len() > 1).map(|v| v.when.clone());
        }
    } else if let Some(old) = old {
        (watch.pr.open_threads, watch.pr.threads_loaded) = (old.pr.open_threads, old.pr.threads_loaded);
    }
    let me = watch.reviewers.iter().find(|r| r.me).map(|r| r.vote);
    watch.pr.my_vote = me.or(watch.pr.my_vote);
    Some(watch)
}
