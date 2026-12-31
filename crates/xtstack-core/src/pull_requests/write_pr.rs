use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::accounts::session::{BASE, Session};
use crate::ado_http::client::{AdoError, Method, Payload, segment};
use crate::ado_http::read_helpers::{CODE, list, number, text};
use crate::data::write_dispatch::{Pens, PrState, Receipt, ReviewReport, Row, each};
use crate::data::write_edits::{
    Finish, LinkEdit, MergeOptions, NewPr, Note, NoteTarget, PR_TEXT_LIMIT, PrEdit, Review, Spot, Swap, Upload, check_title,
};
use crate::data::write_errors::{NewPush, PlanError, WriteError};
use crate::model::{Check, FileRef, MergeStrategy, Person, PrComment, PrKey, PrStatus, PrThread, Side, ThreadStatus, Vote};
use crate::pull_requests::read_pr::{
    checks as read_checks, iterations as read_iterations, pr_status, raw_pr, status_name, strategies as read_strategies, threads_of,
};
use crate::pull_requests::read_pr_lists::{pr_url, status};
use crate::work_items::read_item_form::person;
use crate::work_items::write_item::{check_file, relink};

const WRITE: &str = "Code (read & write)";
const NOTE_LIMIT: usize = 150_000;
const NOBODY: &str = "00000000-0000-0000-0000-000000000000";

fn open(pen: &Session, key: &PrKey) -> Result<(Value, String), WriteError> {
    let value = raw_pr(pen, key.id)?;
    let (project, repo) = (text(&value, "/repository/project/name"), text(&value, "/repository/name"));
    if !project.eq_ignore_ascii_case(&key.place.project) || !repo.eq_ignore_ascii_case(&key.repo) {
        return Err(WriteError::Setup(format!(
            "pull request {} belongs to {project}/{repo}, not to {}/{}.",
            key.id, key.place.project, key.repo
        )));
    }
    let root = format!(
        "{BASE}/{}/_apis/git/repositories/{}/pullRequests/{}",
        pen.connection.org,
        segment(&text(&value, "/repository/id")),
        key.id
    );
    Ok((value, root))
}

fn open_active(pen: &Session, key: &PrKey) -> Result<(Value, String), WriteError> {
    let (value, root) = open(pen, key)?;
    if pr_status(&value) != PrStatus::Active {
        return Err(PlanError::PrClosed.into());
    }
    Ok((value, root))
}

fn same_push(pen: &Session, root: &str, seen: u32) -> Result<(), WriteError> {
    let all = read_iterations(pen, root)?;
    let latest = all.last().map_or(0, |i| i.id);
    if latest == seen {
        return Ok(());
    }
    Err(WriteError::NewPush(NewPush { seen, latest, pushed: all.into_iter().filter(|i| i.id > seen).collect() }))
}

fn state(key: &PrKey, org: &str, value: &Value) -> PrState {
    let id = number(value, "/pullRequestId").unwrap_or(key.id);
    PrState {
        place: key.place.clone(),
        repo: key.repo.clone(),
        id,
        status: pr_status(value),
        draft: value.get("isDraft").and_then(Value::as_bool).unwrap_or_default(),
        auto_complete: value.get("autoCompleteSetBy").filter(|v| v.is_object()).map(person).filter(|p| p.id != NOBODY),
        merge: text(value, "/mergeStatus"),
        url: format!("{BASE}/{org}/{}/_git/{}/pullrequest/{id}", segment(&key.place.project), segment(&key.repo)),
    }
}

fn tracking(pen: &Session, root: &str, seen: u32, from: u32) -> Result<BTreeMap<String, u32>, AdoError> {
    let mut out = BTreeMap::new();
    let mut skip = 0;
    loop {
        let url = format!("{root}/iterations/{seen}/changes?$compareTo={from}&$top=2000&$skip={skip}&api-version=7.1");
        let reply = pen.client.get_json(&url, "read changed files", CODE)?;
        for entry in list(&reply, "changeEntries") {
            let Some(id) = number(entry, "/changeTrackingId") else { continue };
            for path in ["/item/path", "/originalPath"] {
                let path = text(entry, path);
                if !path.is_empty() {
                    out.entry(path.trim_start_matches('/').to_string()).or_insert(id);
                }
            }
        }
        let next = reply.get("nextSkip").and_then(Value::as_u64).unwrap_or_default();
        if next <= skip {
            return Ok(out);
        }
        skip = next;
    }
}

fn note_path(note: &Note) -> Option<&str> {
    match &note.target {
        NoteTarget::File(path) | NoteTarget::Lines { path, .. } => Some(path.trim_start_matches('/')),
        _ => None,
    }
}

fn check_note(note: &Note) -> Result<(), PlanError> {
    if note.text.trim().is_empty() {
        return Err(PlanError::EmptyText);
    }
    if note.text.chars().count() > NOTE_LIMIT {
        return Err(PlanError::LongText(NOTE_LIMIT));
    }
    match &note.target {
        NoteTarget::Lines { first, last, .. } if *first == 0 || last < first => Err(PlanError::BadValue("the line range".into())),
        _ => Ok(()),
    }
}

pub(crate) fn review(pen: &Session, review: &Review) -> Result<Receipt, WriteError> {
    if review.notes.is_empty() && review.vote.is_none() {
        return Err(PlanError::NoChanges.into());
    }
    review.notes.iter().try_for_each(check_note)?;
    let empty = ReviewReport::default();
    let before = review.before.as_ref().unwrap_or(&empty);
    let (_, root) = open_active(pen, &review.pr)?;
    same_push(pen, &root, review.seen)?;
    let files = if review.notes.iter().any(|n| note_path(n).is_some()) {
        tracking(pen, &root, review.seen, review.compared_from.unwrap_or_default())?
    } else {
        BTreeMap::new()
    };
    if let Some(path) = review.notes.iter().filter_map(note_path).find(|p| !files.contains_key(*p)) {
        return Err(PlanError::NoFile(path.to_string()).into());
    }
    let send = |note: &Note| send_note(pen, &root, review, note, &files);
    let notes = each(&review.notes, &before.notes, |note| find_note(pen, &root, note), send)?;
    let vote = review.vote.map(|wanted| match &before.vote {
        Some(Row::Done(vote)) if *vote == wanted => Row::Done(wanted),
        _ if notes.iter().any(|n| n.done().is_none()) => Row::NotSent,
        _ => match same_push(pen, &root, review.seen).and_then(|()| cast(pen, &root, wanted)) {
            Ok(vote) => Row::Done(vote),
            Err(error) if error.unsure() => Row::Unsure(error),
            Err(error) => Row::Failed(error),
        },
    });
    Ok(Receipt::Review(ReviewReport { notes, vote }))
}

fn send_note(pen: &Session, root: &str, review: &Review, note: &Note, files: &BTreeMap<String, u32>) -> Result<u32, WriteError> {
    if let NoteTarget::Reply(thread) = note.target {
        let body = json!({"parentCommentId": 1, "content": note.text, "commentType": 1});
        pen.client.write(
            Method::Post,
            &format!("{root}/threads/{thread}/comments?api-version=7.1"),
            Payload::Json(body),
            "reply to thread",
            WRITE,
        )?;
        return Ok(thread);
    }
    let mut body = json!({"comments": [{"parentCommentId": 0, "content": note.text, "commentType": 1}], "status": 1});
    if let Some(path) = note_path(note) {
        let mut context = json!({ "filePath": format!("/{path}") });
        if let NoteTarget::Lines { side, first, last, last_width, .. } = &note.target {
            let name = if *side == Side::Old { "left" } else { "right" };
            context[format!("{name}FileStart")] = json!({"line": first, "offset": 1});
            context[format!("{name}FileEnd")] = json!({"line": last, "offset": last_width + 1});
        }
        body["threadContext"] = context;
        body["pullRequestThreadContext"] = json!({
            "changeTrackingId": files.get(path),
            "iterationContext": {
                "firstComparingIteration": review.compared_from.unwrap_or(review.seen),
                "secondComparingIteration": review.seen
            }
        });
    }
    let saved =
        pen.client.write(Method::Post, &format!("{root}/threads?api-version=7.1"), Payload::Json(body), "add review comment", WRITE)?;
    Ok(number(&saved, "/id").unwrap_or_default())
}

fn find_note(pen: &Session, root: &str, note: &Note) -> Result<Option<u32>, WriteError> {
    let talk = threads_of(pen, root, std::slice::from_ref(&pen.identity.id))?;
    let said = |c: &PrComment| c.mine && c.body.trim() == note.text.trim();
    let same = |t: &PrThread| match &note.target {
        NoteTarget::Reply(id) => t.id == *id && t.comments.iter().any(said),
        NoteTarget::Pr => t.path.is_none() && t.comments.first().is_some_and(said),
        NoteTarget::File(path) => {
            t.first.is_none() && t.path.as_deref() == Some(path.trim_start_matches('/')) && t.comments.first().is_some_and(said)
        }
        NoteTarget::Lines { path, side, first, .. } => {
            t.side == *side
                && t.first == Some(*first)
                && t.path.as_deref() == Some(path.trim_start_matches('/'))
                && t.comments.first().is_some_and(said)
        }
    };
    Ok(talk.threads.iter().find(|t| same(t)).map(|t| t.id))
}

fn cast(pen: &Session, root: &str, vote: Vote) -> Result<Vote, WriteError> {
    let number = match vote {
        Vote::Approved => 10,
        Vote::ApprovedWithSuggestions => 5,
        Vote::NoVote => 0,
        Vote::Waiting => -5,
        Vote::Rejected => -10,
    };
    let url = format!("{root}/reviewers/{}?api-version=7.1", segment(&pen.identity.id));
    let saved = pen.client.write(Method::Put, &url, Payload::Json(json!({ "vote": number })), "vote on pull request", WRITE)?;
    Ok(saved.get("vote").and_then(Value::as_i64).map_or(vote, crate::pull_requests::read_pr_lists::vote))
}

pub(crate) fn vote(pen: &Session, key: &PrKey, seen: u32, vote: Vote) -> Result<Receipt, WriteError> {
    let (_, root) = open_active(pen, key)?;
    same_push(pen, &root, seen)?;
    cast(pen, &root, vote).map(Receipt::Vote)
}

pub(crate) fn thread(pen: &Session, key: &PrKey, id: u32, wanted: ThreadStatus) -> Result<Receipt, WriteError> {
    let (_, root) = open(pen, key)?;
    let url = format!("{root}/threads/{id}?api-version=7.1");
    let saved = pen.client.write(Method::Patch, &url, Payload::Json(json!({"status": status_name(wanted)})), "set thread status", WRITE)?;
    Ok(Receipt::Thread(saved.get("status").and_then(Value::as_str).map_or(wanted, status)))
}

pub(crate) fn upload(pen: &Session, key: &PrKey, file: &Upload) -> Result<Receipt, WriteError> {
    check_file(file)?;
    let (_, root) = open(pen, key)?;
    let url = format!("{root}/attachments/{}?api-version=7.1", segment(&file.name));
    let saved = pen.client.write(Method::Post, &url, Payload::Bytes(file.bytes.to_vec()), "upload pull request file", WRITE)?;
    Ok(Receipt::File(FileRef { url: text(&saved, "/url"), name: file.name.clone(), size: file.bytes.len() as u64 }))
}

pub(crate) fn link_items(desk: &Pens, key: &PrKey, add: &[Spot], remove: &[Spot], before: &[Row<u32>]) -> Result<Receipt, WriteError> {
    if add.is_empty() && remove.is_empty() {
        return Err(PlanError::NoChanges.into());
    }
    let work: Vec<(&Spot, bool)> = add.iter().map(|s| (s, true)).chain(remove.iter().map(|s| (s, false))).collect();
    work.iter().try_for_each(|(spot, _)| desk.allowed(&spot.place, false))?;
    let (value, _) = open(&desk.reader(&key.place)?, key)?;
    let link = |spot: &Spot| {
        if spot.place.org.eq_ignore_ascii_case(&key.place.org) {
            let (project_id, repo_id) = (text(&value, "/repository/project/id"), text(&value, "/repository/id"));
            LinkEdit::PullRequest { project_id, repo_id, id: key.id }
        } else {
            LinkEdit::Web { url: state(key, &key.place.org, &value).url, comment: format!("Pull request {}", key.id) }
        }
    };
    let send = |(spot, add): &(&Spot, bool)| relink(&desk.pen(&spot.place, false)?, spot, &link(spot), *add);
    each(&work, before, |_| Ok(None), send).map(Receipt::Links)
}

fn head(branch: &str) -> String {
    format!("refs/heads/{}", branch.trim().trim_start_matches("refs/heads/"))
}

fn check_words(title: Option<&str>, description: Option<&str>) -> Result<(), PlanError> {
    title.map_or(Ok(()), check_title)?;
    if description.is_some_and(|d| d.chars().count() > PR_TEXT_LIMIT) {
        return Err(PlanError::LongText(PR_TEXT_LIMIT));
    }
    Ok(())
}

pub(crate) fn create(pen: &Session, new: &NewPr) -> Result<Receipt, WriteError> {
    check_words(Some(&new.title), Some(&new.description))?;
    if new.source.trim().is_empty() || new.target.trim().is_empty() || head(&new.source) == head(&new.target) {
        return Err(PlanError::BadValue("the branch".into()).into());
    }
    if let Some((person, _)) = new.reviewers.iter().find(|(p, _)| p.id.is_empty()) {
        return Err(PlanError::UnknownPerson(person.name.clone()).into());
    }
    let org = &pen.connection.org;
    let repo = pen.client.get_json(&format!("{}?api-version=7.1", pr_url(org, &new.place.project, &new.repo)), "read repository", CODE)?;
    let id = text(&repo, "/id");
    if id.is_empty() {
        return Err(WriteError::Setup(format!("the repository {} was not found.", new.repo)));
    }
    let body = json!({
        "sourceRefName": head(&new.source),
        "targetRefName": head(&new.target),
        "title": new.title.trim(),
        "description": new.description,
        "isDraft": new.draft,
        "reviewers": new.reviewers.iter().map(|(p, required)| json!({"id": p.id, "isRequired": required})).collect::<Vec<_>>(),
        "workItemRefs": new.items.iter().map(|id| json!({"id": id.to_string()})).collect::<Vec<_>>()
    });
    let url = format!("{BASE}/{org}/_apis/git/repositories/{}/pullrequests?api-version=7.1", segment(&id));
    let saved = pen.client.write(Method::Post, &url, Payload::Json(body), "create pull request", WRITE)?;
    let key = PrKey { place: new.place.clone(), repo: new.repo.clone(), id: number(&saved, "/pullRequestId").unwrap_or_default() };
    Ok(Receipt::Pr(state(&key, org, &saved)))
}

fn save(pen: &Session, key: &PrKey, root: &str, body: Value, operation: &'static str) -> Result<Receipt, WriteError> {
    let saved = pen.client.write(Method::Patch, &format!("{root}?api-version=7.1"), Payload::Json(body), operation, WRITE)?;
    Ok(Receipt::Pr(state(key, &pen.connection.org, &saved)))
}

pub(crate) fn edit(pen: &Session, key: &PrKey, edit: &PrEdit) -> Result<Receipt, WriteError> {
    let new = |swap: &'_ Option<Swap>| swap.as_ref().map(|s| s.new.clone());
    check_words(new(&edit.title).as_deref(), new(&edit.description).as_deref())?;
    let (value, root) = open_active(pen, key)?;
    let mut body = serde_json::Map::new();
    if let Some(swap) = &edit.title {
        if text(&value, "/title") != swap.old {
            return Err(PlanError::Changed("title").into());
        }
        body.insert("title".into(), json!(swap.new.trim()));
    }
    if let Some(swap) = &edit.description {
        if text(&value, "/description") != swap.old {
            return Err(PlanError::Changed("description").into());
        }
        body.insert("description".into(), json!(swap.new));
    }
    if let Some(swap) = &edit.target {
        if text(&value, "/targetRefName") != head(&swap.old) {
            return Err(PlanError::Changed("target branch").into());
        }
        body.insert("targetRefName".into(), json!(head(&swap.new)));
    }
    if let Some(draft) = edit.draft {
        body.insert("isDraft".into(), json!(draft));
    }
    if body.is_empty() {
        return Err(PlanError::NoChanges.into());
    }
    save(pen, key, &root, Value::Object(body), "edit pull request")
}

fn is_reviewer(value: &Value, person: &Person) -> bool {
    list(value, "reviewers").iter().any(|r| text(r, "/id").eq_ignore_ascii_case(&person.id))
}

pub(crate) fn add_reviewer(pen: &Session, key: &PrKey, person: &Person, required: bool) -> Result<Receipt, WriteError> {
    if person.id.is_empty() {
        return Err(PlanError::UnknownPerson(person.name.clone()).into());
    }
    let (value, root) = open_active(pen, key)?;
    if is_reviewer(&value, person) {
        return Err(PlanError::NoChanges.into());
    }
    let url = format!("{root}/reviewers/{}?api-version=7.1", segment(&person.id));
    pen.client.write(Method::Put, &url, Payload::Json(json!({"vote": 0, "isRequired": required})), "add reviewer", WRITE)?;
    Ok(Receipt::Pr(state(key, &pen.connection.org, &value)))
}

pub(crate) fn remove_reviewer(pen: &Session, key: &PrKey, person: &Person) -> Result<Receipt, WriteError> {
    let (value, root) = open_active(pen, key)?;
    if !is_reviewer(&value, person) {
        return Err(PlanError::NoChanges.into());
    }
    let url = format!("{root}/reviewers/{}?api-version=7.1", segment(&person.id));
    pen.client.write(Method::Delete, &url, Payload::Nothing, "remove reviewer", WRITE)?;
    Ok(Receipt::Pr(state(key, &pen.connection.org, &value)))
}

fn merge_name(strategy: MergeStrategy) -> &'static str {
    match strategy {
        MergeStrategy::NoFastForward => "noFastForward",
        MergeStrategy::Squash => "squash",
        MergeStrategy::Rebase => "rebase",
        MergeStrategy::RebaseMerge => "rebaseMerge",
    }
}

fn options(options: &MergeOptions) -> Value {
    let mut out = json!({
        "mergeStrategy": merge_name(options.strategy),
        "deleteSourceBranch": options.delete_source,
        "transitionWorkItems": options.close_items
    });
    if let Some(message) = options.message.as_ref().filter(|m| !m.trim().is_empty()) {
        out["mergeCommitMessage"] = json!(message);
    }
    out
}

fn ready(pen: &Session, value: &Value, root: &str, seen: u32, wanted: &MergeOptions) -> Result<(), WriteError> {
    if value.get("isDraft").and_then(Value::as_bool).unwrap_or_default() {
        return Err(PlanError::PrDraft.into());
    }
    same_push(pen, root, seen)?;
    if !read_strategies(pen, value)?.contains(&wanted.strategy) {
        return Err(PlanError::Strategy(wanted.strategy).into());
    }
    Ok(())
}

pub(crate) fn finish(pen: &Session, key: &PrKey, how: &Finish) -> Result<Receipt, WriteError> {
    if let Finish::Reactivate = how {
        let (value, root) = open(pen, key)?;
        if pr_status(&value) != PrStatus::Abandoned {
            return Err(PlanError::PrClosed.into());
        }
        return save(pen, key, &root, json!({"status": "active"}), "reactivate pull request");
    }
    let (value, root) = open_active(pen, key)?;
    match how {
        Finish::Complete { seen, options: wanted } => {
            ready(pen, &value, &root, *seen, wanted)?;
            if text(&value, "/mergeStatus") == "conflicts" {
                return Err(PlanError::PrConflict.into());
            }
            let checks = read_checks(pen, &text(&value, "/repository/project/id"), key.id)?;
            let waiting: Vec<Check> = checks.into_iter().filter(|c| c.blocking && !c.passes()).collect();
            if !waiting.is_empty() {
                return Err(WriteError::Policy(waiting));
            }
            let commit = text(&value, "/lastMergeSourceCommit/commitId");
            if commit.is_empty() {
                return Err(WriteError::Setup("Azure DevOps gave no last commit of the pull request. Read it again.".into()));
            }
            let body = json!({"status": "completed", "lastMergeSourceCommit": {"commitId": commit}, "completionOptions": options(wanted)});
            save(pen, key, &root, body, "complete pull request")
        }
        Finish::AutoComplete { seen, options: wanted } => {
            ready(pen, &value, &root, *seen, wanted)?;
            let body = json!({"autoCompleteSetBy": {"id": pen.identity.id}, "completionOptions": options(wanted)});
            save(pen, key, &root, body, "set auto-complete")
        }
        Finish::CancelAutoComplete => save(pen, key, &root, json!({"autoCompleteSetBy": {"id": NOBODY}}), "cancel auto-complete"),
        Finish::Abandon | Finish::Reactivate => save(pen, key, &root, json!({"status": "abandoned"}), "abandon pull request"),
    }
}
