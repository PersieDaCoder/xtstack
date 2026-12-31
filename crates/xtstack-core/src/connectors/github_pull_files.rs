//! The changed files of a pull request of GitHub, with the text before and after.

use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;

use crate::accounts::credentials::Import;
use crate::ado_http::client::{AdoError, ErrorKind, Transport, segment};
use crate::ado_http::read_helpers::{Limits, list, par_map, text};
use crate::connectors::github_client::{Hub, first, readers, wait};
use crate::connectors::github_forms::branch_path;
use crate::connectors::github_items::keep;
use crate::connectors::github_pull_detail::{Now, now_of, talk_of};
use crate::model::{ChangedFile, Comment, PrDetail, PullRequest, Thread};
use crate::pull_requests::read_pr_lists::keep_later;

/// GitHub compares at most so many files.
const COMPARED: usize = 300;

enum Content {
    Text(String),
    Not(String),
}

/// One side of a file. A picture and a file that is too large have no text.
fn content(hub: &Hub, path: &str, commit: &str, limits: Limits, total: &AtomicU64) -> Content {
    if total.load(Ordering::Relaxed) >= limits.max_total_bytes {
        return Content::Not("total size limit reached, not loaded".into());
    }
    let client = hub.client.clone().with_header("Accept", "application/vnd.github.raw+json");
    let address = hub.at(&format!("/contents/{}?ref={}", branch_path(path), segment(commit)));
    match client.bytes(&address, limits.max_file_bytes, "read file content") {
        Ok(None) => Content::Not(format!("larger than {} KB, not shown", limits.max_file_bytes / 1024)),
        Ok(Some(bytes)) => {
            total.fetch_add(bytes.len() as u64, Ordering::Relaxed);
            let words = if bytes.contains(&0) { None } else { String::from_utf8(bytes).ok() };
            words.map_or_else(|| Content::Not("binary file, not shown".into()), Content::Text)
        }
        Err(error) => Content::Not(error.to_string()),
    }
}

fn files(hub: &Hub, rows: &[Value], (old, new): (&str, &str), limits: Limits, notes: &mut Vec<String>) -> Vec<ChangedFile> {
    let total = AtomicU64::new(0);
    let read = par_map(rows, |row| {
        let (path, status) = (text(row, "/filename"), text(row, "/status"));
        let before = Some(text(row, "/previous_filename")).filter(|p| !p.is_empty()).unwrap_or_else(|| path.clone());
        let empty = || Content::Text(String::new());
        let left = if status == "added" { empty() } else { content(hub, &before, old, limits, &total) };
        let right = if status == "removed" { empty() } else { content(hub, &path, new, limits, &total) };
        (path, left, right)
    });
    read.into_iter()
        .map(|(path, left, right)| {
            let (old_text, new_text) = match (left, right) {
                (Content::Text(left), Content::Text(right)) => (left, right),
                (Content::Not(why), _) | (_, Content::Not(why)) => {
                    notes.push(format!("{path}: {why}"));
                    Default::default()
                }
            };
            ChangedFile { path, old_text, new_text }
        })
        .collect()
}

/// The commit of a push. `0` is the base of the pull request.
fn commit(hub: &Hub, now: &Now, id: u32) -> Result<String, AdoError> {
    if id == 0 {
        return Ok(text(&now.node, "/baseRefOid"));
    }
    now.pushes.iter().find(|p| p.id == id).map(|p| p.commit.clone()).ok_or_else(|| {
        hub.client.error(ErrorKind::NotFound, "compare pushes", "this push is gone after a force push. Read all changes again")
    })
}

fn detail(hub: &Hub, pr: &PullRequest, range: Option<(u32, u32)>, limits: Limits) -> Result<PrDetail, AdoError> {
    let now = now_of(hub, pr.id)?;
    let last = now.latest();
    let (from, to) = range.map_or((0, last), |(from, to)| (from, to.min(last)));
    let new = if to == last { now.extra.head.clone() } else { commit(hub, &now, to)? };
    let old = commit(hub, &now, from)?;
    let whole = from == 0 && to == last;
    let mut notes = Vec::new();
    let (rows, talk) = std::thread::scope(|scope| {
        let talk = scope.spawn(|| talk_of(hub, pr.id));
        let compared = hub.client.get(&hub.at(&format!("/compare/{}...{}?per_page=1", segment(&old), segment(&new))), "compare commits");
        // This list is longer than that of a comparison, and is right also after the merge.
        let all = whole.then(|| hub.client.list(&hub.at(&format!("/pulls/{}/files", pr.id)), "read changed files"));
        let rows = compared.and_then(|compared| {
            let base = Some(text(&compared, "/merge_base_commit/sha")).filter(|sha| !sha.is_empty()).unwrap_or_else(|| old.clone());
            Ok((base, all.unwrap_or_else(|| Ok(list(&compared, "files").to_vec()))?))
        });
        (rows, wait(talk))
    });
    let (base, mut rows) = rows?;
    if rows.len() > limits.max_files || !whole && rows.len() >= COMPARED {
        notes.push(format!("showing the first {} changed files; there can be more", limits.max_files.min(rows.len())));
        rows.truncate(limits.max_files);
    }
    let mut pr = pr.clone();
    pr.threads_loaded = talk.is_ok();
    let talk = keep(talk, &mut notes);
    pr.open_threads = talk.open();
    keep_later(&mut pr.updated, &talk.latest());
    let files = files(hub, &rows, (&base, &new), limits, &mut notes);
    let threads = talk
        .threads
        .into_iter()
        .map(|t| Thread {
            id: t.id,
            path: t.path,
            side: t.side,
            line: t.first,
            status: t.status,
            comments: t.comments.into_iter().map(|c| Comment { author: c.author.name, body: c.body, when: c.when }).collect(),
        })
        .collect();
    Ok(PrDetail { pr, files, threads, errors: notes, from, seen: to })
}

/// `range` is two pushes to compare. Without it all changes are read.
pub(crate) fn load_files(
    web: &dyn Transport,
    found: &Import,
    pr: &PullRequest,
    range: Option<(u32, u32)>,
    limits: Limits,
) -> Result<PrDetail, String> {
    if range.is_some_and(|(from, to)| from >= to) {
        return Err("Choose an older push on the left.".into());
    }
    let hubs = readers(web, found, &pr.key().place)?;
    let (mut loaded, hub) = first(&hubs, |hub| detail(hub, pr, range, limits))?;
    if !hub.is_me(&pr.account) && !pr.account.is_empty() {
        loaded.errors.push(format!("read with {}; {} could not read it", hub.login, pr.account));
    }
    Ok(loaded)
}
