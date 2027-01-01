//! Reviews of merge requests: comments on lines, the vote, and the state of a thread.

use serde_json::{Value, json};

use crate::ado_http::client::{AdoError, ErrorKind, Method, Transport};
use crate::ado_http::read_helpers::{list, text};
use crate::connectors::gitlab_changes::{diff, same_push};
use crate::connectors::gitlab_client::{Desk, host_client};
use crate::connectors::gitlab_merge_requests::{
    flag, forget_vote, pr_thread, raw_discussions, raw_merge_request, thread_id, votes, without_addresses,
};
use crate::connectors::gitlab_text::no_commands;
use crate::connectors::gitlab_write_merge_requests::{TEXT_LIMIT, open_active, open_any};
use crate::connectors::provider::host_and_path;
use crate::data::write_dispatch::{Receipt, ReviewReport, Row, each};
use crate::data::write_edits::{Note, NoteTarget, Review};
use crate::data::write_errors::{PlanError, WriteError};
use crate::model::{PrKey, ThreadStatus, Vote};

fn check_note(note: &Note) -> Result<(), PlanError> {
    if note.text.trim().is_empty() {
        return Err(PlanError::EmptyText);
    }
    if note.text.chars().count() > TEXT_LIMIT {
        return Err(PlanError::LongText(TEXT_LIMIT));
    }
    match &note.target {
        NoteTarget::Lines { first, last, .. } if *first == 0 || last < first => Err(PlanError::BadValue("the line range".into())),
        _ => Ok(()),
    }
}

/// A comment that is ready to send.
struct Ready<'n> {
    note: &'n Note,
    body: String,
    position: Option<Value>,
}

pub(crate) fn review(web: &dyn Transport, pen: &Desk, review: &Review) -> Result<Receipt, WriteError> {
    if review.notes.is_empty() && review.vote.is_none() {
        return Err(PlanError::NoChanges.into());
    }
    review.notes.iter().try_for_each(check_note)?;
    review.vote.map_or(Ok(()), check_vote)?;
    let empty = ReviewReport::default();
    let before = review.before.as_ref().unwrap_or(&empty);
    let id = review.pr.id;
    open_active(pen, &review.pr)?;
    let all = same_push(pen, id, review.seen)?;
    let on_file = |n: &Note| matches!(n.target, NoteTarget::File(_) | NoteTarget::Lines { .. });
    let changes = if review.notes.iter().any(on_file) {
        Some(diff(pen, id, &all, review.compared_from.unwrap_or_default(), review.seen)?)
    } else {
        None
    };
    // Every place is found before the first comment is sent.
    let mut work = Vec::new();
    for note in &review.notes {
        let position = match (&note.target, &changes) {
            (NoteTarget::File(path), Some(changes)) => Some(changes.on_file(path)?),
            (NoteTarget::Lines { path, side, first, last, .. }, Some(changes)) => Some(changes.on_lines(path, *side, *first, *last)?),
            _ => None,
        };
        work.push(Ready { note, body: no_commands(&without_addresses(pen, note.text.trim())), position });
    }
    let notes = each(&work, &before.notes, |ready| find_note(pen, id, ready), |ready| send_note(pen, id, ready))?;
    let vote = review.vote.map(|wanted| match &before.vote {
        Some(Row::Done(vote)) if *vote == wanted => Row::Done(wanted),
        _ if notes.iter().any(|n| n.done().is_none()) => Row::NotSent,
        _ => {
            match same_push(pen, id, review.seen).and_then(|all| cast(web, pen, &review.pr, all.last().map(|v| v.head.as_str()), wanted)) {
                Ok(vote) => Row::Done(vote),
                Err(error) if error.unsure() => Row::Unsure(error),
                Err(error) => Row::Failed(error),
            }
        }
    });
    Ok(Receipt::Review(ReviewReport { notes, vote }))
}

/// A thread by its short number. Its long name is needed to write.
fn discussion(pen: &Desk, id: u32, thread: u32) -> Result<(Value, String), WriteError> {
    let all = raw_discussions(pen, id)?;
    // The first comment of a thread can be a line of GitLab itself, so the shown thread counts.
    let same = |d: &Value| thread_id(d) == Some(thread) || pr_thread(pen, d).is_some_and(|t| t.id == thread);
    let mut found = all.into_iter().filter(same);
    let one = found.next().filter(|_| found.next().is_none());
    let one = one.ok_or_else(|| WriteError::Setup("the thread is not on the merge request any more. Read it again.".into()))?;
    let name = text(&one, "/id");
    if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err(WriteError::Setup("GitLab gave no name for this thread. Read it again.".into()));
    }
    Ok((one, name))
}

fn send_note(pen: &Desk, id: u32, ready: &Ready) -> Result<u32, WriteError> {
    if let NoteTarget::Reply(thread) = ready.note.target {
        let (_, name) = discussion(pen, id, thread)?;
        let path = pen.at(&format!("/merge_requests/{id}/discussions/{name}/notes"));
        pen.rest.write(Method::Post, &path, Some(&json!({ "body": ready.body })), "reply to the thread")?;
        return Ok(thread);
    }
    let mut body = json!({ "body": ready.body });
    if let Some(position) = &ready.position {
        body["position"] = position.clone();
    }
    let path = pen.at(&format!("/merge_requests/{id}/discussions"));
    let saved = pen.rest.write(Method::Post, &path, Some(&body), "add the review comment")?;
    Ok(thread_id(&saved).unwrap_or_default())
}

/// The comment of an earlier try whose result was not known.
fn find_note(pen: &Desk, id: u32, ready: &Ready) -> Result<Option<u32>, WriteError> {
    let said = |n: &Value| pen.is_me(n.get("author")) && text(n, "/body").trim() == ready.body.trim();
    let same = |d: &Value| {
        let notes = list(d, "notes");
        if let NoteTarget::Reply(thread) = ready.note.target {
            return thread_id(d) == Some(thread) && notes.iter().skip(1).any(said);
        }
        let Some(first) = notes.first().filter(|n| said(n)) else { return false };
        let place = first.get("position").filter(|p| p.is_object());
        match (&ready.position, place) {
            (None, None) => true,
            (Some(wanted), Some(place)) => {
                let kind = |p: &Value| text(p, "/position_type");
                let part = |p: &Value, name: &str| p.get(name).filter(|v| !v.is_null()).cloned();
                kind(wanted) == kind(place)
                    && ["old_path", "new_path", "old_line", "new_line"].iter().all(|name| part(wanted, name) == part(place, name))
            }
            _ => false,
        }
    };
    Ok(raw_discussions(pen, id)?.iter().find(|d| same(d)).and_then(thread_id))
}

fn check_vote(vote: Vote) -> Result<(), WriteError> {
    let reason = match vote {
        Vote::Approved | Vote::NoVote | Vote::Waiting => return Ok(()),
        Vote::ApprovedWithSuggestions => "GitLab has no approval with suggestions. Approve, and write the suggestions as comments.",
        Vote::Rejected => "GitLab has no rejection. Vote to wait for the author, which asks for changes.",
    };
    Err(WriteError::Setup(reason.into()))
}

fn my_state(pen: &Desk, key: &PrKey) -> Result<Vote, WriteError> {
    let value = raw_merge_request(pen, key.id)?;
    let (reviewers, _, failed) = votes(pen, &value);
    match failed.into_iter().next() {
        Some(error) => Err(error.into()),
        None => Ok(reviewers.iter().find(|r| r.me).map_or(Vote::NoVote, |r| r.vote)),
    }
}

/// `head` is the commit that was read, so an approval never covers a newer push.
fn cast(web: &dyn Transport, pen: &Desk, key: &PrKey, head: Option<&str>, wanted: Vote) -> Result<Vote, WriteError> {
    check_vote(wanted)?;
    let now = my_state(pen, key)?;
    if now == wanted {
        return Ok(wanted);
    }
    let path = |end: &str| pen.at(&format!("/merge_requests/{}/{end}", key.id));
    match (wanted, now) {
        (Vote::Approved, _) => {
            pen.rest.write(Method::Post, &path("approve"), Some(&json!({ "sha": head })), "approve the merge request")?;
        }
        (Vote::Waiting, _) => ask_changes(web, pen, key, "mergeRequestRequestChanges")?,
        (_, Vote::Waiting) => ask_changes(web, pen, key, "mergeRequestDestroyRequestedChanges")?,
        _ => {
            pen.rest.write(Method::Post, &path("unapprove"), None, "take the approval back")?;
        }
    }
    forget_vote(pen, key.id);
    Ok(wanted)
}

/// Only GraphQL can ask for changes. It answers 200 also when it refuses.
fn ask_changes(web: &dyn Transport, pen: &Desk, key: &PrKey, name: &str) -> Result<(), WriteError> {
    let query = format!("mutation($path: ID!, $iid: String!) {{ {name}(input: {{projectPath: $path, iid: $iid}}) {{ errors }} }}");
    let path = host_and_path(pen.org()).1;
    let body = json!({"query": query, "variables": {"path": path, "iid": key.id.to_string()}});
    let reply = host_client(web, pen.connection).write(Method::Post, "/api/graphql", Some(&body), "ask for changes")?;
    let said = |e: &Value| e.as_str().map_or_else(|| text(e, "/message"), str::to_owned);
    let result = reply.get("data").and_then(|d| d.get(name)).filter(|r| r.is_object());
    let errors: Vec<String> =
        list(&reply, "errors").iter().chain(result.map(|r| list(r, "errors")).unwrap_or_default()).map(said).collect();
    if !errors.is_empty() {
        return Err(WriteError::Setup(format!("GitLab refused the vote: {}. Only a reviewer can ask for changes.", errors.join("; "))));
    }
    if result.is_none() {
        let error = pen.rest.error(ErrorKind::Unexpected, "ask for changes", "the reply has no result. Read the merge request again");
        return Err(AdoError { unsure: true, ..error }.into());
    }
    Ok(())
}

pub(crate) fn vote(web: &dyn Transport, pen: &Desk, key: &PrKey, seen: u32, vote: Vote) -> Result<Receipt, WriteError> {
    check_vote(vote)?;
    open_active(pen, key)?;
    let all = same_push(pen, key.id, seen)?;
    cast(web, pen, key, all.last().map(|v| v.head.as_str()), vote).map(Receipt::Vote)
}

pub(crate) fn thread(pen: &Desk, key: &PrKey, id: u32, wanted: ThreadStatus) -> Result<Receipt, WriteError> {
    let resolved = match wanted {
        ThreadStatus::Active => false,
        ThreadStatus::Fixed | ThreadStatus::Closed => true,
        ThreadStatus::WontFix | ThreadStatus::ByDesign | ThreadStatus::Pending => {
            return Err(WriteError::Setup("a thread of GitLab is only open or resolved. Choose Active or Fixed.".into()));
        }
    };
    open_any(pen, key)?;
    let (found, name) = discussion(pen, key.id, id)?;
    let open: Vec<&Value> = list(&found, "notes").iter().filter(|n| flag(n, "/resolvable")).collect();
    if open.is_empty() {
        return Err(WriteError::Setup("this comment is not a thread that can be resolved.".into()));
    }
    if open.iter().any(|n| flag(n, "/resolved") != resolved) {
        let path = pen.at(&format!("/merge_requests/{}/discussions/{name}", key.id));
        pen.rest.write(Method::Put, &path, Some(&json!({ "resolved": resolved })), "resolve the thread")?;
    }
    Ok(Receipt::Thread(if resolved { ThreadStatus::Fixed } else { ThreadStatus::Active }))
}
