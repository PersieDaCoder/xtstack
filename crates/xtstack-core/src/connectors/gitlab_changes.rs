//! The versions of a merge request, the files that changed between two of them, and the place of a line.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{Value, json};

use crate::ado_http::client::{AdoError, ErrorKind, segment};
use crate::ado_http::read_helpers::{Limits, list, par_map, text};
use crate::connectors::gitlab_client::Desk;
use crate::connectors::gitlab_merge_requests::{last_said, open_count, plain_thread, threads};
use crate::data::write_errors::{NewPush, PlanError, WriteError};
use crate::model::{ChangedFile, Iteration, Person, PrDetail, PullRequest, Side};
use crate::pull_requests::read_pr_lists::keep_later;

/// One push. GitLab keeps a version of the diff for each.
#[derive(Clone, Debug)]
pub(crate) struct Version {
    id: u64,
    pub(crate) head: String,
    base: String,
    start: String,
    pub(crate) when: String,
}

/// The oldest version first. Its number in XTStack is its place in this list, from 1.
pub(crate) fn versions(desk: &Desk, id: u32) -> Result<Vec<Version>, AdoError> {
    let mut all: Vec<Version> = desk
        .list(&format!("/merge_requests/{id}/versions"), "read the versions")?
        .iter()
        .filter_map(|v| {
            Some(Version {
                id: v.get("id")?.as_u64()?,
                head: text(v, "/head_commit_sha"),
                base: text(v, "/base_commit_sha"),
                start: text(v, "/start_commit_sha"),
                when: text(v, "/created_at"),
            })
        })
        .collect();
    all.sort_by_key(|v| v.id);
    Ok(all)
}

pub(crate) fn iterations(versions: &[Version], author: &Person) -> Vec<Iteration> {
    let row =
        |(at, v): (usize, &Version)| Iteration { id: at as u32 + 1, author: author.clone(), when: v.when.clone(), commit: v.head.clone() };
    versions.iter().enumerate().map(row).collect()
}

/// The versions, when `seen` is still the last one.
pub(crate) fn same_push(desk: &Desk, id: u32, seen: u32) -> Result<Vec<Version>, WriteError> {
    let all = versions(desk, id)?;
    let latest = all.len() as u32;
    if latest == seen && latest > 0 {
        return Ok(all);
    }
    let pushed = iterations(&all, &Person::default()).into_iter().filter(|i| i.id > seen).collect();
    Err(WriteError::NewPush(NewPush { seen, latest, pushed }))
}

/// The files that changed, and between which commits.
pub(crate) struct Diff {
    files: Vec<Value>,
    base: String,
    start: String,
    head: String,
    cut: bool,
}

/// `from` 0: everything in the merge request.
pub(crate) fn diff(desk: &Desk, id: u32, all: &[Version], from: u32, to: u32) -> Result<Diff, AdoError> {
    let version = |number: u32| (number as usize).checked_sub(1).and_then(|at| all.get(at));
    let missing = || desk.rest.error(ErrorKind::NotFound, "read changed files", "the merge request has no such version. Read it again");
    let to = version(to).ok_or_else(missing)?;
    if from == 0 {
        let reply = desk.get(&format!("/merge_requests/{id}/versions/{}", to.id), "read changed files")?;
        return Ok(Diff {
            files: list(&reply, "diffs").to_vec(),
            base: to.base.clone(),
            start: to.start.clone(),
            head: to.head.clone(),
            cut: text(&reply, "/state").starts_with("overflow"),
        });
    }
    let from = version(from).ok_or_else(missing)?;
    let path = format!("/repository/compare?from={}&to={}&straight=true", segment(&from.head), segment(&to.head));
    let reply = desk.get(&path, "compare two versions")?;
    Ok(Diff {
        files: list(&reply, "diffs").to_vec(),
        base: from.head.clone(),
        start: from.head.clone(),
        head: to.head.clone(),
        cut: reply.get("compare_timeout").and_then(Value::as_bool).unwrap_or_default(),
    })
}

fn is(file: &Value, name: &str) -> bool {
    file.get(name).and_then(Value::as_bool).unwrap_or_default()
}

fn path_of(file: &Value) -> String {
    text(file, if is(file, "deleted_file") { "/old_path" } else { "/new_path" })
}

enum Blob {
    Text(String),
    No(String),
}

fn contents(desk: &Desk, diff: &Diff, files: &[Value], limits: Limits, notes: &mut Vec<String>) -> Vec<ChangedFile> {
    // A side that does not exist has no key.
    let old = |f: &Value| (!is(f, "new_file")).then(|| (text(f, "/old_path"), diff.base.clone()));
    let new = |f: &Value| (!is(f, "deleted_file")).then(|| (text(f, "/new_path"), diff.head.clone()));
    let mut wanted: Vec<(String, String)> = files.iter().flat_map(|f| [old(f), new(f)]).flatten().collect();
    wanted.sort();
    wanted.dedup();
    let total = AtomicU64::new(0);
    let read = par_map(&wanted, |(path, commit)| {
        if total.load(Ordering::Relaxed) >= limits.max_total_bytes {
            return Blob::No("total size limit reached, not loaded".into());
        }
        let address = desk.at(&format!("/repository/files/{}/raw?ref={}", segment(path), segment(commit)));
        match desk.rest.bytes(&address, limits.max_file_bytes, "read a file") {
            Ok(None) => Blob::No(format!("larger than {} KB, not shown", limits.max_file_bytes / 1024)),
            Ok(Some(bytes)) => {
                total.fetch_add(bytes.len() as u64, Ordering::Relaxed);
                let binary = || Blob::No("binary file, not shown".into());
                if bytes.contains(&0) { binary() } else { String::from_utf8(bytes).map_or_else(|_| binary(), Blob::Text) }
            }
            Err(error) => Blob::No(error.to_string()),
        }
    });
    let blobs: HashMap<(String, String), Blob> = wanted.into_iter().zip(read).collect();
    files
        .iter()
        .map(|file| {
            let mut problem = None;
            let mut side = |key: Option<(String, String)>| match key.and_then(|key| blobs.get(&key)) {
                Some(Blob::Text(content)) => content.clone(),
                Some(Blob::No(why)) => {
                    problem = Some(why.clone());
                    String::new()
                }
                None => String::new(),
            };
            let (mut old_text, mut new_text) = (side(old(file)), side(new(file)));
            let path = path_of(file);
            if let Some(problem) = problem {
                notes.push(format!("{path}: {problem}"));
                old_text.clear();
                new_text.clear();
            }
            ChangedFile { path, old_text, new_text }
        })
        .collect()
}

/// `range` compares two versions. Without it, everything in the last version is read.
pub(crate) fn pr_detail(desk: &Desk, pr: &PullRequest, range: Option<(u32, u32)>, limits: Limits) -> Result<PrDetail, AdoError> {
    let all = versions(desk, pr.id)?;
    let last = all.len() as u32;
    if last == 0 {
        return Err(desk.rest.error(ErrorKind::Unexpected, "read the versions", "GitLab still prepares the changes. Try again soon"));
    }
    let (from, to) = range.map_or((0, last), |(from, to)| (from, to.min(last)));
    let (read, talk) = std::thread::scope(|scope| {
        let talk = scope.spawn(|| threads(desk, pr.id));
        let mut notes = Vec::new();
        let read = diff(desk, pr.id, &all, from, to).map(|diff| {
            let shown = &diff.files[..diff.files.len().min(limits.max_files)];
            if shown.len() < diff.files.len() || diff.cut {
                notes.push(format!("showing the first {} changed files; this merge request has more", shown.len()));
            }
            contents(desk, &diff, shown, limits, &mut notes)
        });
        (read.map(|files| (files, notes)), talk.join().expect("a read ended early"))
    });
    let (files, mut errors) = read?;
    let mut pr = pr.clone();
    let threads = match talk {
        Ok(threads) => {
            pr.threads_loaded = true;
            threads
        }
        Err(error) => {
            errors.push(error.to_string());
            Vec::new()
        }
    };
    pr.open_threads = open_count(&threads);
    keep_later(&mut pr.updated, &last_said(&threads));
    Ok(PrDetail { pr, files, threads: threads.into_iter().map(plain_thread).collect(), errors, from, seen: to })
}

/// The numbers of one line in the old and in the new file. An added or removed line has only one.
fn line_pair(diff: &str, side: Side, line: u32) -> Option<(Option<u32>, Option<u32>)> {
    let span = |text: &str| -> Option<(u32, u32)> {
        let (from, count) = text.split_once(',').unwrap_or((text, "1"));
        Some((from.parse().ok()?, count.parse().ok()?))
    };
    let of = |old: u32, new: u32| if side == Side::Old { old } else { new };
    // The next line on each side. Between the hunks both sides go on together.
    let (mut old, mut new) = (1u32, 1u32);
    for text in diff.lines() {
        if let Some(head) = text.strip_prefix("@@ -") {
            let mut parts = head.split(' ');
            let (from_old, count_old) = span(parts.next()?)?;
            let (from_new, count_new) = span(parts.next()?.strip_prefix('+')?)?;
            // An empty side names the line before the change.
            let (from_old, from_new) = (from_old + u32::from(count_old == 0), from_new + u32::from(count_new == 0));
            if line < of(from_old, from_new) {
                break;
            }
            (old, new) = (from_old, from_new);
            continue;
        }
        let here = line == of(old, new);
        match text.as_bytes().first() {
            Some(b'+') => {
                if here && side == Side::New {
                    return Some((None, Some(new)));
                }
                new += 1;
            }
            Some(b'-') => {
                if here && side == Side::Old {
                    return Some((Some(old), None));
                }
                old += 1;
            }
            Some(b'\\') => {}
            _ => {
                if here {
                    return Some((Some(old), Some(new)));
                }
                old += 1;
                new += 1;
            }
        }
    }
    let past = line.checked_sub(of(old, new))?;
    Some((Some(old + past), Some(new + past)))
}

impl Diff {
    fn file(&self, path: &str) -> Result<&Value, PlanError> {
        let path = path.trim_start_matches('/');
        let has = |f: &&Value| text(f, "/new_path") == path || text(f, "/old_path") == path;
        self.files.iter().find(has).ok_or_else(|| PlanError::NoFile(path.to_owned()))
    }

    fn position(&self, file: &Value, kind: &str) -> Value {
        json!({
            "position_type": kind,
            "base_sha": self.base,
            "start_sha": self.start,
            "head_sha": self.head,
            "old_path": text(file, "/old_path"),
            "new_path": text(file, "/new_path"),
        })
    }

    pub(crate) fn on_file(&self, path: &str) -> Result<Value, WriteError> {
        Ok(self.position(self.file(path)?, "file"))
    }

    pub(crate) fn on_lines(&self, path: &str, side: Side, first: u32, last: u32) -> Result<Value, WriteError> {
        let file = self.file(path)?;
        let diff = text(file, "/diff");
        if diff.is_empty() {
            let path = path_of(file);
            return Err(WriteError::Setup(format!(
                "GitLab does not give the changed lines of {path}, so a comment cannot name a line. Comment on the file."
            )));
        }
        let pair = |line: u32| line_pair(&diff, side, line).ok_or_else(|| PlanError::BadValue("the line".into()));
        let mut position = self.position(file, "text");
        let (start, end) = (pair(first)?, pair(last)?);
        // An unchanged line needs both numbers.
        if let Some(old) = end.0 {
            position["old_line"] = json!(old);
        }
        if let Some(new) = end.1 {
            position["new_line"] = json!(new);
        }
        if first != last {
            let point = |(old, new): (Option<u32>, Option<u32>)| {
                let mut point = json!({"old_line": old, "new_line": new});
                match (old, new) {
                    (None, _) => point["type"] = json!("new"),
                    (_, None) => point["type"] = json!("old"),
                    _ => {}
                }
                point
            };
            position["line_range"] = json!({"start": point(start), "end": point(end)});
        }
        Ok(position)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_has_the_numbers_of_both_files() {
        let diff = "@@ -3,4 +3,5 @@ fn main\n a\n-b\n+c\n+d\n e\n f\n@@ -20,0 +22,2 @@\n+x\n+y\n";
        for (side, line, pair) in [
            (Side::New, 1, (Some(1), Some(1))),
            (Side::New, 3, (Some(3), Some(3))),
            (Side::Old, 4, (Some(4), None)),
            (Side::New, 4, (None, Some(4))),
            (Side::New, 5, (None, Some(5))),
            (Side::Old, 5, (Some(5), Some(6))),
            (Side::New, 10, (Some(9), Some(10))),
            (Side::New, 22, (None, Some(22))),
            (Side::New, 24, (Some(21), Some(24))),
            (Side::Old, 21, (Some(21), Some(24))),
        ] {
            assert_eq!(line_pair(diff, side, line), Some(pair), "{side:?} {line}");
        }
    }
}
