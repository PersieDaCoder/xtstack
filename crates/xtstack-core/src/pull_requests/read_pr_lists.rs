use serde_json::Value;

use crate::accounts::credentials::Import;
use crate::accounts::session::{BASE, Session, reads_code, same_pat};
use crate::ado_http::client::{AdoError, Client, segment};
use crate::ado_http::read_helpers::{CODE, PAGE, PAGES, list, number, par_map, text};
use crate::model::{Comment, PullRequest, Side, Thread, ThreadStatus, Vote};
use crate::pull_requests::read_pr::pr_status;
use crate::work_items::read_item_lists::projects;

fn pull_requests_in_status(session: &Session, project: Option<&str>, id: &str, role: &str, status: &str) -> Result<Vec<Value>, AdoError> {
    let scope = project.map(|p| format!("/{}", segment(p))).unwrap_or_default();
    let mut found = Vec::new();
    for page in 0..PAGES {
        let url = format!(
            "{BASE}/{}{scope}/_apis/git/pullrequests?searchCriteria.status={status}&searchCriteria.{role}={}\
             &$top={PAGE}&$skip={}&api-version=7.1",
            session.connection.org,
            segment(id),
            page * PAGE
        );
        let mut reply = session.client.get_json(&url, "list pull requests", CODE)?;
        let Some(Value::Array(values)) = reply.get_mut("value").map(Value::take) else { break };
        let more = values.len() >= PAGE;
        found.extend(values);
        if !more {
            break;
        }
    }
    Ok(found)
}

pub(crate) fn pull_requests_in(session: &Session, project: Option<&str>, id: &str, role: &str) -> Result<Vec<Value>, AdoError> {
    pull_requests_in_status(session, project, id, role, "active")
}

fn all_pull_requests_in(session: &Session, project: Option<&str>, id: &str, role: &str) -> Result<Vec<Value>, AdoError> {
    pull_requests_in_status(session, project, id, role, "all")
}

fn completed_pull_requests_in(session: &Session, project: Option<&str>, id: &str, role: &str) -> Result<Vec<Value>, AdoError> {
    let scope = project.map(|p| format!("/{}", segment(p))).unwrap_or_default();
    let url = format!(
        "{BASE}/{}{scope}/_apis/git/pullrequests?searchCriteria.status=completed&searchCriteria.{role}={}\
         &$top=100&api-version=7.1",
        session.connection.org,
        segment(id)
    );
    let reply = session.client.get_json(&url, "list completed pull requests", CODE)?;
    Ok(list(&reply, "value").to_vec())
}

type PrRead = fn(&Session, Option<&str>, &str, &str) -> Result<Vec<Value>, AdoError>;

fn gather_pull_requests(session: &Session, ids: &[&str], only: &[String], read: PrRead) -> (Vec<Value>, Vec<AdoError>) {
    // One list of the organization answers for every project. Ask project by project only if it is refused.
    if only.len() != 1 {
        let asks: Vec<(Option<&str>, &str, &str)> =
            ids.iter().flat_map(|id| ["reviewerId", "creatorId"].map(|role| (None, *id, role))).collect();
        let replies = par_map(&asks, |(target, id, role)| read(session, *target, id, role));
        if replies.iter().all(Result::is_ok) {
            let mut found: Vec<Value> = replies.into_iter().flat_map(|reply| reply.unwrap_or_default()).collect();
            let wanted = |v: &Value| only.iter().any(|p| text(v, "/repository/project/name").eq_ignore_ascii_case(p));
            found.retain(|v| only.is_empty() || wanted(v));
            return (found, Vec::new());
        }
    }
    let names = if only.is_empty() { projects(session).unwrap_or_default() } else { only.to_vec() };
    let targets: Vec<Option<&str>> = if names.is_empty() { vec![None] } else { names.iter().map(|n| Some(n.as_str())).collect() };
    let asks: Vec<(Option<&str>, &str, &str)> = targets
        .iter()
        .flat_map(|target| ids.iter().flat_map(move |id| ["reviewerId", "creatorId"].map(|role| (*target, *id, role))))
        .collect();
    let mut replies = par_map(&asks, |(target, id, role)| read(session, *target, id, role)).into_iter();
    let mut found = Vec::new();
    let mut errors = Vec::new();
    for target in &targets {
        // One project that fails gives one error and none of its rows.
        match replies.by_ref().take(ids.len() * 2).collect::<Vec<_>>().into_iter().collect::<Result<Vec<_>, _>>() {
            Ok(values) => found.extend(values.into_iter().flatten()),
            Err(error) => errors.push(AdoError { target: target.unwrap_or_default().into(), ..error }),
        }
    }
    if errors.len() == targets.len() && errors.windows(2).all(|w| w[0].kind == w[1].kind) {
        errors.truncate(1);
        errors.iter_mut().for_each(|e| e.target = "".into());
    }
    (found, errors)
}

pub(crate) fn my_pull_requests(session: &Session, ids: &[&str], only: &[String]) -> (Vec<Value>, Vec<AdoError>) {
    gather_pull_requests(session, ids, only, pull_requests_in)
}

pub(crate) fn all_pull_requests(session: &Session, ids: &[&str], only: &[String]) -> (Vec<Value>, Vec<AdoError>) {
    gather_pull_requests(session, ids, only, all_pull_requests_in)
}

pub(crate) fn my_completed_pull_requests(session: &Session, ids: &[&str], only: &[String]) -> (Vec<Value>, Vec<AdoError>) {
    gather_pull_requests(session, ids, only, completed_pull_requests_in)
}

pub(crate) fn vote(value: i64) -> Vote {
    match value {
        10 => Vote::Approved,
        5 => Vote::ApprovedWithSuggestions,
        -5 => Vote::Waiting,
        -10 => Vote::Rejected,
        _ => Vote::NoVote,
    }
}

pub(crate) fn keep_later(latest: &mut String, candidate: &str) {
    if candidate.is_empty() {
        return;
    }
    let newer = match (crate::dates::millis(latest), crate::dates::millis(candidate)) {
        (Some(have), Some(want)) => want > have,
        (None, Some(_)) => true,
        _ => latest.is_empty(),
    };
    if newer {
        *latest = candidate.to_owned();
    }
}

pub(crate) fn pull_request(value: &Value, sessions: &[&Session], finder: &Session) -> Option<PullRequest> {
    let reviewers = list(value, "reviewers");
    let reviewer =
        sessions.iter().find_map(|s| reviewers.iter().find(|r| text(r, "/id").eq_ignore_ascii_case(&s.identity.id)).map(|r| (*s, r)));
    let creator = text(value, "/createdBy/id");
    let author = sessions.iter().find(|s| s.identity.id.eq_ignore_ascii_case(&creator)).copied();
    let account = reviewer.map(|r| r.0).or(author).unwrap_or(finder);
    let branch = |path: &str| {
        let name = text(value, path);
        name.strip_prefix("refs/heads/").map(str::to_string).unwrap_or(name)
    };
    let created = text(value, "/creationDate");
    let mut updated = String::new();
    for path in ["/lastUpdatedDate", "/closedDate"] {
        keep_later(&mut updated, &text(value, path));
    }
    keep_later(&mut updated, &created);
    Some(PullRequest {
        org: finder.connection.org.clone(),
        project: text(value, "/repository/project/name"),
        repo: text(value, "/repository/name"),
        account: account.identity.sign_in_name.clone(),
        id: number(value, "/pullRequestId")?,
        title: text(value, "/title"),
        author: text(value, "/createdBy/displayName"),
        source_branch: branch("/sourceRefName"),
        target_branch: branch("/targetRefName"),
        created,
        updated,
        status: pr_status(value),
        draft: value.get("isDraft").and_then(Value::as_bool).unwrap_or_default(),
        auto_complete: value.get("autoCompleteSetBy").is_some_and(Value::is_object),
        my_vote: reviewer.map(|r| vote(r.1.get("vote").and_then(Value::as_i64).unwrap_or_default())),
        required: reviewer.and_then(|r| r.1.get("isRequired")?.as_bool()).unwrap_or_default(),
        conflicts: text(value, "/mergeStatus") == "conflicts",
        open_threads: 0,
        threads_loaded: false,
        main_contributor: String::new(),
        main_contributor_commits: 0,
        contributors_loaded: false,
    })
}

pub(crate) fn pr_url(org: &str, project: &str, repo: &str) -> String {
    format!("{BASE}/{org}/{}/_apis/git/repositories/{}", segment(project), segment(repo))
}

pub(crate) fn status(name: &str) -> ThreadStatus {
    match name {
        "active" => ThreadStatus::Active,
        "fixed" => ThreadStatus::Fixed,
        "wontFix" => ThreadStatus::WontFix,
        "byDesign" => ThreadStatus::ByDesign,
        "pending" => ThreadStatus::Pending,
        _ => ThreadStatus::Closed,
    }
}

fn thread(value: &Value) -> Option<Thread> {
    let deleted = |v: &Value| v.get("isDeleted").and_then(Value::as_bool).unwrap_or_default();
    if deleted(value) {
        return None;
    }
    let comments: Vec<Comment> = list(value, "comments")
        .iter()
        .filter(|c| !deleted(c) && text(c, "/commentType") != "system")
        .map(|c| Comment { author: text(c, "/author/displayName"), body: text(c, "/content"), when: text(c, "/publishedDate") })
        .collect();
    if comments.is_empty() {
        return None;
    }
    let right = number(value, "/threadContext/rightFileStart/line");
    let left = number(value, "/threadContext/leftFileStart/line");
    let path = value.pointer("/threadContext/filePath").and_then(Value::as_str);
    Some(Thread {
        id: number(value, "/id")?,
        path: path.map(|p| p.trim_start_matches('/').to_string()),
        side: if right.is_none() && left.is_some() { Side::Old } else { Side::New },
        line: right.or(left),
        status: status(&text(value, "/status")),
        comments,
    })
}

pub(crate) fn open_threads(threads: &[Thread]) -> u32 {
    threads.iter().filter(|t| matches!(t.status, ThreadStatus::Active | ThreadStatus::Pending)).count() as u32
}

pub(crate) fn threads_with_activity(client: &Client, url: &str) -> Result<(Vec<Thread>, String), AdoError> {
    let reply = client.get_json(url, "read pull request threads", CODE)?;
    let deleted = |value: &Value| value.get("isDeleted").and_then(Value::as_bool).unwrap_or_default();
    let values = list(&reply, "value");
    let mut latest = String::new();
    for value in values {
        if deleted(value) {
            continue;
        }
        for path in ["/lastUpdatedDate", "/publishedDate"] {
            keep_later(&mut latest, &text(value, path));
        }
        for comment in list(value, "comments") {
            if !deleted(comment) {
                keep_later(&mut latest, &text(comment, "/publishedDate"));
            }
        }
    }
    Ok((values.iter().filter_map(thread).collect(), latest))
}

type PrList = (Vec<Value>, Vec<AdoError>);
type ListRead = fn(&Session, &[&str], &[String]) -> PrList;

/// One reader for each PAT, and the pull requests that it lists.
pub(crate) fn pull_request_lists<'s, 'a>(
    sessions: &'s [Session<'a>],
    found: &Import,
    kinds: &[ListRead],
) -> (Vec<&'s Session<'a>>, Vec<PrList>) {
    let mut readers: Vec<&Session> = Vec::new();
    for session in sessions {
        if !readers
            .iter()
            .any(|r| r.connection.org.eq_ignore_ascii_case(&session.connection.org) && r.connection.token == session.connection.token)
        {
            readers.push(session);
        }
    }
    readers.sort_by_key(|s| !reads_code(sessions, s, found));
    let lists = par_map(&readers, |session| {
        let org = &session.connection.org;
        let mut ids: Vec<&str> =
            sessions.iter().filter(|s| s.connection.org.eq_ignore_ascii_case(org)).map(|s| s.identity.id.as_str()).collect();
        ids.sort_unstable();
        ids.dedup();
        let only: Vec<String> = if found.routes.is_empty() {
            Vec::new()
        } else {
            same_pat(sessions, session).iter().map(|s| s.connection.project.clone()).collect()
        };
        let (mut values, mut failed) = (Vec::new(), Vec::new());
        for (more, errors) in par_map(kinds, |read| read(session, &ids, &only)) {
            values.extend(more);
            failed.extend(errors);
        }
        (values, failed)
    });
    (readers, lists)
}
