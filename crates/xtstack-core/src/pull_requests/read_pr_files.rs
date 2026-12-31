use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;

use crate::accounts::credentials::{Connection, Import};
use crate::accounts::session::{Session, one_per_pat, sessions};
use crate::ado_http::client::{AdoError, Client, ErrorKind, Transport};
use crate::ado_http::read_helpers::{CODE, Limits, is_routed, list, number, par_map, text};
use crate::model::{ChangedFile, PrDetail, PullRequest};
use crate::pull_requests::read_pr_lists::{keep_later, open_threads, pr_url, threads_with_activity};

pub(crate) struct Change {
    pub(crate) path: String,
    pub(crate) old: Option<String>,
    pub(crate) new: Option<String>,
}

pub(crate) fn change(entry: &Value) -> Option<Change> {
    let item = entry.get("item")?;
    if item.get("isFolder").and_then(Value::as_bool).unwrap_or_default() {
        return None;
    }
    if matches!(text(item, "/gitObjectType").as_str(), "tree" | "commit") {
        return None;
    }
    let kind = text(entry, "/changeType").to_lowercase();
    let mut path = text(item, "/path");
    if path.is_empty() {
        path = text(entry, "/originalPath");
    }
    let sha = |key: &str| {
        let value = text(item, key);
        (value.len() >= 40 && value.chars().all(|c| c.is_ascii_hexdigit())).then_some(value)
    };
    let kinds: Vec<&str> = kind.split(',').map(str::trim).collect();
    let old = if kinds.contains(&"add") { None } else { sha("/originalObjectId") };
    let new = if kinds.contains(&"delete") { None } else { sha("/objectId") };
    let old = match old {
        None if kinds == ["rename"] => new.clone(),
        other => other,
    };
    Some(Change { path: path.trim_start_matches('/').to_string(), old, new })
}

enum Blob {
    Text(String),
    Binary,
    TooLarge,
    OverBudget,
    Failed(String),
}

pub(crate) fn files(client: &Client, base: &str, changes: &[Change], limits: Limits, notes: &mut Vec<String>) -> Vec<ChangedFile> {
    let mut shas: Vec<&str> = changes.iter().flat_map(|c| [c.old.as_deref(), c.new.as_deref()]).flatten().collect();
    shas.sort_unstable();
    shas.dedup();
    let total = AtomicU64::new(0);
    let blobs: HashMap<&str, Blob> = shas
        .iter()
        .copied()
        .zip(par_map(&shas, |sha| {
            if total.load(Ordering::Relaxed) >= limits.max_total_bytes {
                return Blob::OverBudget;
            }
            let url = format!("{base}/blobs/{sha}?$format=octetstream&api-version=7.1");
            match client.get_bytes(&url, "read file content", CODE, limits.max_file_bytes) {
                Ok(None) => Blob::TooLarge,
                Ok(Some(bytes)) => {
                    total.fetch_add(bytes.len() as u64, Ordering::Relaxed);
                    if bytes.contains(&0) { Blob::Binary } else { String::from_utf8(bytes).map_or(Blob::Binary, Blob::Text) }
                }
                Err(error) => Blob::Failed(error.to_string()),
            }
        }))
        .collect();
    changes
        .iter()
        .map(|change| {
            let mut problem = None;
            let mut side = |sha: &Option<String>| {
                let Some(sha) = sha else { return String::new() };
                match &blobs[sha.as_str()] {
                    Blob::Text(content) => return content.clone(),
                    Blob::Binary => problem = Some("binary file, not shown".to_string()),
                    Blob::TooLarge => {
                        problem = Some(format!("larger than {} KB, not shown", limits.max_file_bytes / 1024));
                    }
                    Blob::OverBudget => problem = Some("total size limit reached, not loaded".to_string()),
                    Blob::Failed(error) => problem = Some(error.clone()),
                }
                String::new()
            };
            let (mut old_text, mut new_text) = (side(&change.old), side(&change.new));
            if let Some(problem) = problem {
                notes.push(format!("{}: {problem}", change.path));
                old_text.clear();
                new_text.clear();
            }
            ChangedFile { path: change.path.clone(), old_text, new_text }
        })
        .collect()
}

fn changed_files(
    client: &Client,
    base: &str,
    id: u32,
    (from, last): (u32, u32),
    limits: Limits,
) -> Result<(Vec<ChangedFile>, Vec<String>), AdoError> {
    let mut notes = Vec::new();
    let mut changes = Vec::new();
    let mut skip = 0;
    loop {
        let url = format!("{base}/pullRequests/{}/iterations/{last}/changes?$compareTo={from}&$top=2000&$skip={skip}&api-version=7.1", id);
        let reply = client.get_json(&url, "read changed files", CODE)?;
        changes.extend(list(&reply, "changeEntries").iter().filter_map(change));
        let next = reply.get("nextSkip").and_then(Value::as_u64).unwrap_or_default();
        if next <= skip || changes.len() > limits.max_files {
            break;
        }
        skip = next;
    }
    if changes.len() > limits.max_files {
        notes.push(format!("showing the first {} changed files; this pull request has more", limits.max_files));
        changes.truncate(limits.max_files);
    }
    Ok((files(client, base, &changes, limits, &mut notes), notes))
}

fn detail(session: &Session, pr: &PullRequest, range: Option<(u32, u32)>, limits: Limits) -> Result<PrDetail, AdoError> {
    let client = &session.client;
    let base = pr_url(&session.connection.org, &pr.project, &pr.repo);
    let url = format!("{base}/pullRequests/{}/iterations?api-version=7.1", pr.id);
    let iterations = client.get_json(&url, "read pull request iterations", CODE)?;
    let Some(last) = list(&iterations, "value").iter().filter_map(|i| number(i, "/id")).max() else {
        let hint = "the pull request has no iterations".to_string();
        return Err(client.error(ErrorKind::Unexpected, "read pull request iterations", hint));
    };

    let (from, last) = range.map_or((0, last), |(from, to)| (from, to.min(last)));

    let url = format!("{base}/pullRequests/{}/threads?api-version=7.1&$iteration={last}&$baseIteration={from}", pr.id);
    let (read, talk) = std::thread::scope(|scope| {
        let talk = scope.spawn(|| threads_with_activity(client, &url));
        let read = changed_files(client, &base, pr.id, (from, last), limits);
        (read, talk.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)))
    });
    let (files, mut notes) = read?;
    let mut pr = pr.clone();
    let (threads, latest) = match talk {
        Ok((threads, latest)) => {
            pr.threads_loaded = true;
            (threads, latest)
        }
        Err(error) => {
            notes.push(error.to_string());
            (Vec::new(), String::new())
        }
    };
    pr.open_threads = open_threads(&threads);
    keep_later(&mut pr.updated, &latest);
    Ok(PrDetail { pr, files, threads, errors: notes, from, seen: last })
}

pub fn load_pr_detail_with(transport: &dyn Transport, found: Import, pr: &PullRequest, limits: Limits) -> Result<PrDetail, String> {
    pr_detail(transport, found, pr, None, limits)
}

pub(crate) fn pr_detail(
    transport: &dyn Transport,
    found: Import,
    pr: &PullRequest,
    range: Option<(u32, u32)>,
    limits: Limits,
) -> Result<PrDetail, String> {
    let connections: Vec<&Connection> = found.connections.iter().filter(|c| c.org.eq_ignore_ascii_case(&pr.org)).collect();
    if connections.is_empty() {
        return Err(format!("no PAT for organization {} (account {})", pr.org, pr.account));
    }
    let mut failures = Vec::new();
    let mut sessions = sessions(transport, &connections, &mut failures);
    sessions.sort_by_key(|s| (!s.identity.sign_in_name.eq_ignore_ascii_case(&pr.account), !is_routed(&found.routes, s, true)));
    one_per_pat(&mut sessions);
    for session in &sessions {
        match detail(session, pr, range, limits) {
            Ok(mut loaded) => {
                if !session.identity.sign_in_name.eq_ignore_ascii_case(&pr.account) {
                    let reader = &session.identity.sign_in_name;
                    loaded.errors.push(format!("read with {reader}; {} could not read it", pr.account));
                }
                return Ok(loaded);
            }
            Err(error) => failures.push(error),
        }
    }
    let reasons: Vec<String> = failures.iter().map(AdoError::to_string).collect();
    Err(format!("cannot read PR {} for {} on {}: {}", pr.id, pr.account, pr.org, reasons.join("; ")))
}
