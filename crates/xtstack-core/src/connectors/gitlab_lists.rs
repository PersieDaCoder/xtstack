//! The lists of GitLab: your issues and your merge requests, in every project that is connected.

use std::collections::HashSet;

use serde_json::Value;

use crate::accounts::credentials::{Connection, Import};
use crate::ado_http::client::{AdoError, Transport};
use crate::ado_http::read_helpers::{is_expected, is_refused, number, par_map};
use crate::connectors::connector::Early;
use crate::connectors::gitlab_client::{Desk, desks, is_routed};
use crate::connectors::gitlab_issues::{my_issues, work_items};
use crate::connectors::gitlab_merge_requests::{last_said, my_merge_requests, my_vote, open_count, pull_request, threads};
use crate::data::live_pulse::reader;
use crate::model::{Account, Area, Fault, PrStatus, PullRequest, Snapshot, Vote, WorkItem};
use crate::pull_requests::read_pr_lists::keep_later;
use crate::work_items::read_item_lists::ItemLists;

/// The desks of the chosen accounts first, so their rows win.
pub(crate) fn sorted<'a>(
    web: &'a dyn Transport,
    found: &Import,
    connections: &[&'a Connection],
    code: bool,
) -> (Vec<Desk<'a>>, Vec<(&'a Connection, AdoError)>) {
    let (mut desks, failed) = desks(web, connections);
    desks.sort_by_key(|d| !is_routed(found, d, code));
    (desks, failed)
}

/// Merged a short time ago, with you as the author or a reviewer.
fn merged(desk: &Desk) -> Result<Vec<Value>, AdoError> {
    let read = par_map(&["author_id", "reviewer_id"], |role| {
        let path = format!("/merge_requests?scope=all&state=merged&order_by=updated_at&{role}={}&per_page=50", desk.me.id);
        desk.get(&path, "list merged merge requests").map(|v| v.as_array().cloned().unwrap_or_default())
    });
    let mut out = Vec::new();
    for part in read {
        out.extend(part?);
    }
    Ok(out)
}

/// A refusal is no news when another account is chosen for this part of the project.
fn is_quiet(found: &Import, desk: &Desk, code: bool, error: &AdoError) -> bool {
    is_expected(error) && !is_routed(found, desk, code)
}

fn fault(connection: &Connection, area: Area, error: &AdoError) -> Fault {
    let account = connection.account.clone().unwrap_or_else(|| error.account.to_string());
    Fault { org: connection.org.clone(), account, area, refused: is_refused(error), text: error.to_string() }
}

pub(crate) fn snapshot(web: &dyn Transport, found: &Import, early: Early) -> Snapshot {
    let connections: Vec<&Connection> = found.connections.iter().collect();
    let (desks, failed) = sorted(web, found, &connections, true);
    let mut out = Snapshot { errors: found.problems.clone(), ..Snapshot::default() };
    let mut faults: Vec<Fault> = failed.iter().map(|(connection, error)| fault(connection, Area::SignIn, error)).collect();
    for desk in &desks {
        if !out.accounts.iter().any(|a| a.sign_in_name.eq_ignore_ascii_case(&desk.me.username)) {
            out.accounts.push(Account { sign_in_name: desk.me.username.clone(), display_name: desk.me.name.clone() });
        }
        if !out.projects.contains(&desk.place()) {
            out.projects.push(desk.place());
        }
    }
    let (work, code) = std::thread::scope(|scope| {
        let work = scope.spawn(|| par_map(&desks, my_issues));
        let done = scope.spawn(|| par_map(&desks, merged));
        let open = par_map(&desks, |desk| my_merge_requests(desk, "state=opened"));
        let done = done.join().expect("a read ended early");
        let code: Vec<[Result<Vec<Value>, AdoError>; 2]> = open.into_iter().zip(done).map(|(a, b)| [a, b]).collect();
        (work.join().expect("a read ended early"), code)
    });
    let mut seen = HashSet::new();
    let by_work = |routed: bool| desks.iter().zip(&work).filter(move |(d, _)| is_routed(found, d, false) == routed);
    for (desk, values) in by_work(true).chain(by_work(false)) {
        match values {
            Ok(values) => {
                let items = work_items(desk, values);
                out.work_items.extend(items.into_iter().filter(|i| seen.insert((i.org.to_lowercase(), i.id))));
            }
            Err(error) if is_quiet(found, desk, false, error) => {}
            Err(error) => faults.push(fault(desk.connection, Area::Items, error)),
        }
    }
    let mut listed = HashSet::new();
    let mut pending: Vec<(PullRequest, &Value, &Desk)> = Vec::new();
    for (desk, parts) in desks.iter().zip(&code) {
        let mut told = false;
        for part in parts {
            match part {
                Ok(values) => pending.extend(values.iter().filter_map(|value| {
                    let pr = pull_request(desk, value, None)?;
                    listed.insert((pr.org.to_lowercase(), pr.id)).then_some((pr, value, desk))
                })),
                Err(error) if told || is_quiet(found, desk, true, error) => {}
                Err(error) => {
                    told = true;
                    faults.push(fault(desk.connection, Area::Code, error));
                }
            }
        }
    }
    let finish = |mut out: Snapshot, prs: Vec<PullRequest>, faults: Vec<Fault>| {
        out.pull_requests = prs;
        out.work_items.sort_by(|a, b| b.changed.cmp(&a.changed));
        out.pull_requests.sort_by(|a, b| b.created.cmp(&a.created));
        // One token that is refused fails for all its projects with the same words.
        for fault in &faults {
            if !out.errors.contains(&fault.text) {
                out.errors.push(fault.text.clone());
            }
        }
        out.faults = faults;
        out
    };
    if let Some(early) = early.filter(|_| faults.is_empty()) {
        let prs = pending.iter().map(|(pr, ..)| PullRequest { threads_loaded: pr.status != PrStatus::Active, ..pr.clone() });
        early(finish(out.clone(), prs.collect(), Vec::new()));
    }
    let read = par_map(&pending, |(pr, value, desk)| {
        if pr.status != PrStatus::Active {
            return (my_vote(desk, value), Ok((0, String::new())));
        }
        (my_vote(desk, value), threads(desk, pr.id).map(|threads| (open_count(&threads), last_said(&threads))))
    });
    let mut prs = Vec::new();
    for ((mut pr, _, desk), (vote, talk)) in pending.into_iter().zip(read) {
        pr.my_vote = vote;
        match talk {
            Ok((open, latest)) => {
                (pr.open_threads, pr.threads_loaded) = (open, true);
                keep_later(&mut pr.updated, &latest);
            }
            Err(error) => {
                let error = AdoError { target: format!("merge request {}", pr.id).into(), ..error };
                faults.push(fault(desk.connection, Area::Code, &error));
            }
        }
        prs.push(pr);
    }
    finish(out, prs, faults)
}

pub(crate) fn items(web: &dyn Transport, found: &Import, skip: &[String]) -> ItemLists {
    let (held, connections): (Vec<&Connection>, Vec<&Connection>) =
        found.connections.iter().partition(|c| skip.contains(&reader(&c.org, &c.key)));
    let (desks, failed) = sorted(web, found, &connections, false);
    let place = |c: &Connection| (c.org.clone(), c.project.clone());
    let mut out = ItemLists { again: failed.iter().any(|(_, e)| !is_refused(e)), ..ItemLists::default() };
    out.missing.extend(held.into_iter().chain(failed.iter().map(|(c, _)| *c)).map(place));
    let mut seen = HashSet::new();
    for (desk, values) in desks.iter().zip(par_map(&desks, my_issues)) {
        match values {
            Ok(values) => {
                let items: Vec<WorkItem> = work_items(desk, &values);
                out.items.extend(items.into_iter().filter(|i| seen.insert((i.org.to_lowercase(), i.id))));
            }
            Err(error) if is_quiet(found, desk, false, &error) => {}
            Err(error) => {
                out.missing.push(place(desk.connection));
                out.again |= !is_refused(&error);
            }
        }
    }
    out.items.sort_by(|a, b| b.changed.cmp(&a.changed));
    out
}

/// The vote that a list shows before the reviewers are read.
pub(crate) fn unread_vote(desk: &Desk, value: &Value) -> Option<Vote> {
    let reviewers = value.get("reviewers").and_then(Value::as_array)?;
    reviewers.iter().any(|r| desk.is_me(Some(r))).then_some(Vote::NoVote)
}

pub(crate) fn iid(value: &Value) -> u32 {
    number(value, "/iid").unwrap_or_default()
}
