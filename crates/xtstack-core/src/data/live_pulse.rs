//! What changed since the last look, for very few requests. Nothing here answers from kept replies.
//! Azure DevOps cannot call a desktop app, so the app asks a small question often and reads only what moved.

use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

use serde_json::{Value, json};

use crate::accounts::credentials::{Connection, Import};
use crate::accounts::session::{BASE, Session, client, reads_code, same_pat, sessions_by};
use crate::ado_http::client::{AdoError, ErrorKind, Transport};
use crate::ado_http::read_helpers::{KINDS_KEPT, WORK, is_expected, is_refused, list, par_map, text};
use crate::model::{PrKey, PullRequest, WorkItem};
use crate::pull_requests::read_pr_lists::{
    my_pull_requests, open_threads, pr_url, pull_request, pull_request_lists, threads_with_activity,
};
use crate::work_items::read_item_lists::{FIELDS, batch, work_item};

const CHANGED_LIMIT: usize = 200;
const KNOWN_LIMIT: usize = 400;

#[derive(Clone, Debug, Default)]
pub struct PulseAsk {
    /// Changes from this moment on, in ISO time.
    pub since: String,
    /// The same for one reader, see [`reader`].
    pub since_by: HashMap<String, String>,
    /// Readers to leave alone for now.
    pub skip: Vec<String>,
    /// Readers that may not read work items.
    pub skip_items: Vec<String>,
    /// Organization and id of the work items on the screens. The items assigned to you are always included.
    pub items: Vec<(String, u32)>,
    /// Organization and iteration path of the open sprint.
    pub sprint: Option<(String, String)>,
    /// Also look at the active pull requests.
    pub prs: bool,
    /// Pull requests whose threads to look at.
    pub threads: Vec<PrKey>,
}

#[derive(Clone, Debug)]
pub struct Talked {
    pub key: PrKey,
    pub open: u32,
    pub latest: String,
    /// Changes when a comment or a thread does.
    pub mark: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Pulse {
    pub items: Vec<WorkItem>,
    /// The active pull requests, each with a mark that changes when the pull request does.
    pub prs: Option<Vec<(PullRequest, u64)>>,
    /// Organizations, in lower case, whose list in `prs` is complete. In the others a missing one may still be there.
    pub whole: Vec<String>,
    pub threads: Vec<Talked>,
    /// The readers that answered about work items, with the time of the newest change.
    pub looked: Vec<(String, Option<i64>)>,
    pub trouble: Vec<Trouble>,
    /// No reader answered.
    pub failed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trouble {
    pub reader: String,
    /// The PAT is refused. To ask again soon does not help.
    pub refused: bool,
    /// The PAT works, but not for work items.
    pub items_only: bool,
    pub retry_after: Option<u32>,
}

/// The name of one PAT on one organization.
pub fn reader(org: &str, key: &str) -> String {
    format!("{}/{key}", org.to_lowercase())
}

fn reader_of(connection: &Connection) -> String {
    reader(&connection.org, &connection.key)
}

fn mark(parts: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    parts.hash(&mut hasher);
    hasher.finish()
}

fn quoted(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

fn changed_wiql(session: &Session, projects: &[String], ask: &PulseAsk) -> String {
    let org = &session.connection.org;
    let names: Vec<String> = projects.iter().map(|p| quoted(p)).collect();
    let mut any = vec!["[System.AssignedTo] = @Me".to_string(), "[System.Id] IN (@RecentMentions)".to_string()];
    let ids: Vec<String> =
        ask.items.iter().filter(|(o, _)| o.eq_ignore_ascii_case(org)).take(KNOWN_LIMIT).map(|(_, id)| id.to_string()).collect();
    if !ids.is_empty() {
        any.push(format!("[System.Id] IN ({})", ids.join(", ")));
    }
    if let Some((_, path)) = ask.sprint.as_ref().filter(|(o, _)| o.eq_ignore_ascii_case(org)) {
        any.push(format!("[System.IterationPath] = {}", quoted(path)));
    }
    format!(
        "SELECT [System.Id] FROM WorkItems WHERE [System.TeamProject] IN ({}) AND [System.ChangedDate] >= {} AND ({}) ORDER BY [System.ChangedDate] DESC",
        names.join(", "),
        quoted(ask.since_by.get(&reader_of(session.connection)).unwrap_or(&ask.since)),
        any.join(" OR ")
    )
}

fn changed_ids(session: &Session, projects: &[String], ask: &PulseAsk) -> Result<Vec<u64>, AdoError> {
    let url = format!("{BASE}/{}/_apis/wit/wiql?timePrecision=true&$top={CHANGED_LIMIT}&api-version=7.1", session.connection.org);
    let reply =
        session.client.post_read(&url, &json!({ "query": changed_wiql(session, projects, ask) }), "look for changed work items", WORK)?;
    Ok(list(&reply, "workItems").iter().filter_map(|w| w.get("id")?.as_u64()).collect())
}

fn changed_items(sessions: &[Session], session: &Session, ask: &PulseAsk) -> Result<Vec<WorkItem>, AdoError> {
    const TOPIC: &str = "pulse projects";
    let mut projects: Vec<String> =
        same_pat(sessions, session).iter().map(|s| s.connection.project.clone()).filter(|p| !p.is_empty()).collect();
    projects.sort();
    projects.dedup();
    let about = projects.join("|");
    if let Some(good) = session.client.recall::<Vec<String>>(TOPIC, &about) {
        projects.clone_from(&good);
    }
    if projects.is_empty() {
        return Ok(Vec::new());
    }
    let ids = match changed_ids(session, &projects, ask) {
        // One project that is gone or hidden refuses the whole query. Leave it out from now on.
        Err(error) if projects.len() > 1 && matches!(error.status, Some(400 | 403 | 404)) => {
            let each = par_map(&projects, |project| changed_ids(session, std::slice::from_ref(project), ask));
            // Only a refusal hides a project. After any other error, ask for all of them again.
            if let Some(error) = each.iter().filter_map(|ids| ids.as_ref().err()).find(|e| !matches!(e.status, Some(400 | 403 | 404))) {
                return Err(error.clone());
            }
            let good: Vec<String> = projects.iter().zip(&each).filter(|(_, ids)| ids.is_ok()).map(|(p, _)| p.clone()).collect();
            if good.is_empty() {
                return Err(error);
            }
            session.client.remember(TOPIC, &about, KINDS_KEPT, good);
            each.into_iter().flat_map(Result::unwrap_or_default).collect()
        }
        other => other?,
    };
    let read = batch(session, &ids, &FIELDS, "read changed work items")?;
    Ok(read.iter().filter_map(|v| work_item(session, v)).collect())
}

fn pr_mark(value: &Value) -> u64 {
    let reviewers: Vec<_> = list(value, "reviewers")
        .iter()
        .map(|r| (text(r, "/id"), r.get("vote").and_then(Value::as_i64), r.get("isRequired").and_then(Value::as_bool)))
        .collect();
    let words = ["/status", "/title", "/mergeStatus", "/targetRefName", "/lastMergeSourceCommit/commitId", "/autoCompleteSetBy/id"]
        .map(|path| text(value, path));
    mark((words, value.get("isDraft").and_then(Value::as_bool), reviewers))
}

fn talk_of(sessions: &[Session], key: &PrKey) -> Result<Talked, AdoError> {
    let mut readers: Vec<&Session> = sessions.iter().filter(|s| s.connection.org.eq_ignore_ascii_case(&key.place.org)).collect();
    readers.sort_by_key(|s| !s.identity.sign_in_name.eq_ignore_ascii_case(&key.place.account));
    let url = format!("{}/pullRequests/{}/threads?api-version=7.1", pr_url(&key.place.org, &key.place.project, &key.repo), key.id);
    let mut tried: Vec<&Connection> = Vec::new();
    let mut failed = None;
    for session in readers {
        if tried.iter().any(|c| c.token == session.connection.token) {
            continue;
        }
        tried.push(session.connection);
        match threads_with_activity(&session.client, &url) {
            Ok((threads, latest)) => {
                let said: Vec<_> = threads
                    .iter()
                    .map(|t| {
                        (t.id, format!("{:?}", t.status), t.comments.len(), t.comments.iter().map(|c| c.body.as_str()).collect::<Vec<_>>())
                    })
                    .collect();
                return Ok(Talked { key: key.clone(), open: open_threads(&threads), mark: mark((said, &latest)), latest });
            }
            Err(error) => failed = failed.or(Some(error)),
        }
    }
    Err(failed.unwrap_or_else(|| sessions[0].client.error(ErrorKind::NoAccount, "read pull request threads", "no reader".into())))
}

pub fn load_pulse_with(transport: &dyn Transport, found: Import, ask: &PulseAsk) -> Pulse {
    let same = |a: &Connection, b: &Connection| a.org.eq_ignore_ascii_case(&b.org) && a.token == b.token;
    let (skipped, _): (Vec<&Connection>, Vec<&Connection>) = found.connections.iter().partition(|c| ask.skip.contains(&reader_of(c)));
    let connections: Vec<&Connection> = found.connections.iter().filter(|c| !skipped.iter().any(|s| same(s, c))).collect();
    let mut errors = Vec::new();
    let fresh = |connection| {
        let mut client = client(transport, connection);
        client.ask_the_server();
        client
    };
    let sessions = sessions_by(&fresh, &connections, &mut errors);
    let mut out = Pulse::default();
    let trouble = |error: &AdoError, items_only: bool| Trouble {
        reader: reader(&error.org, &error.key),
        refused: is_refused(error),
        items_only,
        retry_after: error.retry_after,
    };
    out.trouble.extend(errors.iter().map(|e| trouble(e, false)));
    if sessions.is_empty() {
        return Pulse { failed: true, ..out };
    }
    // An organization with a PAT that is out does not show all of its pull requests.
    let mut partial: HashSet<String> =
        skipped.iter().map(|c| c.org.to_lowercase()).chain(errors.iter().map(|e| e.org.to_lowercase())).collect();
    let mut readers: Vec<&Session> = Vec::new();
    for session in &sessions {
        if !readers.iter().any(|r| same(r.connection, session.connection)) {
            readers.push(session);
        }
    }
    let workers: Vec<&Session> = readers.iter().copied().filter(|s| !ask.skip_items.contains(&reader_of(s.connection))).collect();
    let (items, prs, threads) = std::thread::scope(|scope| {
        let items = scope.spawn(|| par_map(&workers, |session| changed_items(&sessions, session, ask)));
        let prs = scope.spawn(|| ask.prs.then(|| pull_request_lists(&sessions, &found, &[my_pull_requests])));
        let threads = par_map(&ask.threads, |key| {
            let here = sessions.iter().any(|s| s.connection.org.eq_ignore_ascii_case(&key.place.org));
            here.then(|| talk_of(&sessions, key))
        });
        (items.join(), prs.join(), threads)
    });
    let items = items.unwrap_or_else(|panic| std::panic::resume_unwind(panic));
    let prs = prs.unwrap_or_else(|panic| std::panic::resume_unwind(panic));

    let mut seen = HashSet::new();
    for (session, read) in workers.iter().zip(items) {
        match read {
            Ok(items) => {
                out.looked.push((reader_of(session.connection), items.iter().filter_map(|i| crate::dates::millis(&i.changed)).max()));
                out.items.extend(items.into_iter().filter(|w| seen.insert((w.org.to_lowercase(), w.id))));
            }
            Err(error) => out.trouble.push(trouble(&error, is_expected(&error))),
        }
    }
    if let Some((listers, lists)) = prs {
        let mut active = Vec::new();
        let mut listed = HashSet::new();
        for (session, (values, failed)) in listers.into_iter().zip(lists) {
            // A PAT that expired a moment ago is refused too, and its pull requests are still there.
            if failed.iter().any(|e| e.kind == ErrorKind::Unauthorized) && reads_code(&sessions, session, &found) {
                partial.insert(session.connection.org.to_lowercase());
            }
            for error in failed.iter().filter(|e| !is_expected(e)) {
                partial.insert(session.connection.org.to_lowercase());
                // The items of this reader are fine, so only a request to wait slows it down.
                if error.retry_after.is_some() || error.kind == ErrorKind::Throttled {
                    out.trouble.push(trouble(error, false));
                }
            }
            let org: Vec<&Session> = sessions.iter().filter(|s| s.connection.org.eq_ignore_ascii_case(&session.connection.org)).collect();
            for value in &values {
                if let Some(pr) = pull_request(value, &org, session)
                    && listed.insert((pr.org.to_lowercase(), pr.id))
                {
                    active.push((pr, pr_mark(value)));
                }
            }
        }
        out.prs = Some(active);
        out.whole = readers.iter().map(|s| s.connection.org.to_lowercase()).filter(|org| !partial.contains(org)).collect();
        out.whole.sort();
        out.whole.dedup();
    }
    for read in threads.into_iter().flatten() {
        match read {
            Ok(talked) => out.threads.push(talked),
            Err(error) if error.retry_after.is_some() || error.kind == ErrorKind::Throttled => out.trouble.push(trouble(&error, false)),
            Err(_) => {}
        }
    }
    // Azure DevOps can answer and still ask to slow down.
    for session in &sessions {
        if let Some(wait) = session.client.asked_to_wait() {
            out.trouble.push(Trouble { reader: reader_of(session.connection), refused: false, items_only: false, retry_after: Some(wait) });
        }
    }
    out.failed = out.looked.is_empty() && out.trouble.iter().any(|t| !t.items_only);
    out
}
