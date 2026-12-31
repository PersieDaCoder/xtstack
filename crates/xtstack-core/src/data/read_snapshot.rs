use std::collections::{BTreeMap, HashSet};

use crate::accounts::credentials::{Connection, Import};
use crate::accounts::session::{BASE, Session, reads_code, sessions};
use crate::ado_http::client::{AdoError, ErrorKind, Transport, segment};
use crate::ado_http::read_helpers::{is_expected, is_routed, par_map, text};
use crate::model::{Account, Area, Fault, PrStatus, Project, PullRequest, Snapshot};
use crate::pull_requests::read_pr_lists::{
    keep_later, my_completed_pull_requests, my_pull_requests, open_threads, pr_url, pull_request, pull_request_lists, threads_with_activity,
};
use crate::work_items::read_item_lists::my_work_items;

pub fn load_snapshot_with(transport: &dyn Transport, found: Import) -> (Snapshot, Vec<AdoError>) {
    load_snapshot_early(transport, found, None)
}

/// Who is signed in, and where.
fn signed_in(sessions: &[Session]) -> Snapshot {
    let mut snapshot = Snapshot::default();
    let mut known = HashSet::new();
    for session in sessions {
        if known.insert(session.identity.sign_in_name.to_lowercase()) {
            snapshot
                .accounts
                .push(Account { sign_in_name: session.identity.sign_in_name.clone(), display_name: session.identity.display_name.clone() });
        }
        let project = Project {
            org: session.connection.org.clone(),
            project: session.connection.project.clone(),
            account: session.identity.sign_in_name.clone(),
        };
        if !project.project.is_empty() && !snapshot.projects.contains(&project) {
            snapshot.projects.push(project);
        }
    }
    snapshot
}

/// Gives the lists to `early` as soon as they are here, before the threads of each pull request are read.
/// An active pull request then has `threads_loaded` off. `early` is not called when something failed.
pub fn load_snapshot_early(transport: &dyn Transport, found: Import, early: Option<&dyn Fn(Snapshot)>) -> (Snapshot, Vec<AdoError>) {
    let mut errors = Vec::new();
    let connections: Vec<&Connection> = found.connections.iter().collect();
    let sessions = sessions(transport, &connections, &mut errors);
    let signed = errors.len();
    let mut snapshot = signed_in(&sessions);

    let (work, readers, lists) = std::thread::scope(|scope| {
        let work = scope.spawn(|| par_map(&sessions, my_work_items));
        let (readers, lists) = pull_request_lists(&sessions, &found, &[my_pull_requests, my_completed_pull_requests]);
        (work.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)), readers, lists)
    });
    let mut seen = HashSet::new();
    for (session, (items, failed)) in sessions.iter().zip(work) {
        let quiet = !is_routed(&found.routes, session, false);
        errors.extend(failed.into_iter().filter(|e| !quiet || !is_expected(e)));
        snapshot.work_items.extend(items.into_iter().filter(|w| seen.insert((w.org.to_lowercase(), w.id))));
    }
    snapshot.work_items.sort_by(|a, b| b.changed.cmp(&a.changed));
    let listed_items = errors.len();

    let mut orgs: BTreeMap<String, Vec<&Session>> = BTreeMap::new();
    for session in &sessions {
        orgs.entry(session.connection.org.to_lowercase()).or_default().push(session);
    }
    let mut listed = HashSet::new();
    let mut pending: Vec<(PullRequest, String, &Session)> = Vec::new();
    for (session, (values, failed)) in readers.into_iter().zip(lists) {
        let quiet = !reads_code(&sessions, session, &found);
        errors.extend(failed.into_iter().filter(|e| !quiet || !is_expected(e)));
        let org = session.connection.org.to_lowercase();
        for value in &values {
            let Some(pr) = pull_request(value, &orgs[&org], session) else { continue };
            if listed.insert((org.clone(), pr.id)) {
                pending.push((pr, text(value, "/repository/id"), session));
            }
        }
    }
    let by_need = |a: &PullRequest, b: &PullRequest| b.required.cmp(&a.required).then_with(|| b.created.cmp(&a.created));
    if let Some(early) = early.filter(|_| errors.is_empty()) {
        let mut lists = snapshot.clone();
        lists.pull_requests =
            pending.iter().map(|(pr, ..)| PullRequest { threads_loaded: pr.status != PrStatus::Active, ..pr.clone() }).collect();
        lists.pull_requests.sort_by(by_need);
        lists.errors.clone_from(&found.problems);
        early(lists);
    }
    let counts = par_map(&pending, |(pr, repo_id, session)| {
        if pr.status != PrStatus::Active {
            return Ok((0, String::new()));
        }
        let repo = if repo_id.is_empty() { &pr.repo } else { repo_id };
        // The same address as Home uses, so that one read serves both. A name needs the project.
        let base = if repo_id.is_empty() {
            pr_url(&pr.org, &pr.project, repo)
        } else {
            format!("{BASE}/{}/_apis/git/repositories/{}", pr.org, segment(repo))
        };
        let url = format!("{base}/pullRequests/{}/threads?api-version=7.1", pr.id);
        threads_with_activity(&session.client, &url).map(|(threads, latest)| (open_threads(&threads), latest))
    });
    for ((mut pr, _, _), count) in pending.into_iter().zip(counts) {
        match count {
            Ok((count, latest)) => {
                pr.open_threads = count;
                pr.threads_loaded = true;
                keep_later(&mut pr.updated, &latest);
            }
            Err(error) => errors.push(AdoError { target: format!("PR {}", pr.id).into(), ..error }),
        }
        snapshot.pull_requests.push(pr);
    }
    snapshot.pull_requests.sort_by(by_need);

    snapshot.faults = errors
        .iter()
        .enumerate()
        .map(|(i, error)| Fault {
            org: error.org.to_string(),
            account: error.account.to_string(),
            area: if i < signed {
                Area::SignIn
            } else if i < listed_items {
                Area::Items
            } else {
                Area::Code
            },
            refused: matches!(error.kind, ErrorKind::NotSignedIn | ErrorKind::Unauthorized | ErrorKind::Forbidden),
            text: error.to_string(),
        })
        .collect();
    snapshot.errors = found.problems.into_iter().chain(errors.iter().map(AdoError::to_string)).collect();
    if let Some(cache) = transport.cache() {
        cache.save();
    }
    (snapshot, errors)
}
