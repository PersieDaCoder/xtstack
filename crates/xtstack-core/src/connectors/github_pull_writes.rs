//! Changes to pull requests of GitHub: comments, reviews, threads, reviewers, links and the merge.

use serde_json::{Map, Value, json};

use crate::accounts::credentials::Import;
use crate::ado_http::client::{AdoError, ErrorKind, Method, Transport};
use crate::ado_http::read_helpers::{number, text};
use crate::connectors::github_client::{Hub, fold, login_of, pen, person, whole};
use crate::connectors::github_forms::branch_path;
use crate::connectors::github_item_writes::{TEXT_LIMIT, refuse};
use crate::connectors::github_pull_detail::{CONVERSATION, Now, Root, checks_of, now_of, talk_of};
use crate::connectors::github_pulls::vote as vote_of;
use crate::connectors::github_text::with_logins;
use crate::connectors::provider::{bare, pull_page};
use crate::data::write_dispatch::{PrState, Receipt, ReviewReport, Row, each};
use crate::data::write_edits::{Finish, MergeOptions, NewPr, Note, NoteTarget, PrEdit, Review, Spot, check_title};
use crate::data::write_errors::{NewPush, PlanError, WriteError};
use crate::model::{Check, MergeStrategy, Person, PrComment, PrKey, PrStatus, PrThread, Side, ThreadStatus, Vote};

const MY_OWN: &str = "GitHub does not let you vote on your own pull request.";

fn active(hub: &Hub, key: &PrKey) -> Result<Now, WriteError> {
    let now = now_of(hub, key.id)?;
    if now.pr.status != PrStatus::Active {
        return Err(PlanError::PrClosed.into());
    }
    Ok(now)
}

fn same_push(now: &Now, seen: u32) -> Result<(), WriteError> {
    let latest = now.latest();
    if latest == seen {
        return Ok(());
    }
    Err(WriteError::NewPush(NewPush { seen, latest, pushed: now.pushes.iter().filter(|p| p.id > seen).cloned().collect() }))
}

/// The state after a change with REST, from its reply.
fn saved_state(key: &PrKey, saved: &Value) -> PrState {
    let id = number(saved, "/number").unwrap_or(key.id);
    let merged = saved.get("merged").and_then(Value::as_bool) == Some(true) || !text(saved, "/merged_at").is_empty();
    PrState {
        place: key.place.clone(),
        repo: key.repo.clone(),
        id,
        status: match text(saved, "/state").as_str() {
            _ if merged => PrStatus::Completed,
            "closed" => PrStatus::Abandoned,
            _ => PrStatus::Active,
        },
        draft: saved.get("draft").and_then(Value::as_bool).unwrap_or_default(),
        auto_complete: saved.pointer("/auto_merge/enabled_by").filter(|v| v.is_object()).map(|by| person(&login_of(Some(by)))),
        merge: match saved.get("mergeable").and_then(Value::as_bool) {
            Some(true) => "succeeded".into(),
            Some(false) => "conflicts".into(),
            None => String::new(),
        },
        url: pull_page(&key.place.org, &key.place.project, &key.repo, id),
    }
}

/// The state as it was read, for changes whose reply does not have it.
fn read_state(key: &PrKey, now: &Now) -> PrState {
    PrState {
        place: key.place.clone(),
        repo: key.repo.clone(),
        id: key.id,
        status: now.pr.status,
        draft: now.pr.draft,
        auto_complete: now.extra.auto.clone(),
        merge: now.merge(),
        url: pull_page(&key.place.org, &key.place.project, &key.repo, key.id),
    }
}

fn check_body(body: &str) -> Result<(), PlanError> {
    if body.chars().count() > TEXT_LIMIT { Err(PlanError::LongText(TEXT_LIMIT)) } else { Ok(()) }
}

fn check_note(note: &Note, review: &Review) -> Result<(), WriteError> {
    if note.text.trim().is_empty() {
        return Err(PlanError::EmptyText.into());
    }
    check_body(&note.text)?;
    match &note.target {
        NoteTarget::Lines { first, last, .. } if *first == 0 || last < first => Err(PlanError::BadValue("the line range".into()).into()),
        NoteTarget::Lines { side: Side::Old, .. } if review.compared_from.is_some_and(|from| from > 0) => {
            Err(refuse("GitHub takes comments on old lines only when all changes are shown. Compare with the base first."))
        }
        _ => Ok(()),
    }
}

/// The changed files: the old and the new name of each.
fn files(hub: &Hub, id: u32) -> Result<Vec<(String, String)>, AdoError> {
    let rows = hub.client.list(&hub.at(&format!("/pulls/{id}/files")), "read changed files")?;
    Ok(rows.iter().map(|row| (text(row, "/previous_filename"), text(row, "/filename"))).collect())
}

pub(crate) fn review(web: &dyn Transport, found: &Import, review: &Review) -> Result<Receipt, WriteError> {
    if review.notes.is_empty() && review.vote.is_none() {
        return Err(PlanError::NoChanges.into());
    }
    review.notes.iter().try_for_each(|note| check_note(note, review))?;
    let hub = &pen(web, found, &review.pr.place, true)?;
    let now = active(hub, &review.pr)?;
    same_push(&now, review.seen)?;
    if review.vote.is_some_and(|v| v != Vote::NoVote) && hub.is_me(&now.extra.creator) {
        return Err(refuse(MY_OWN));
    }
    let path = |note: &Note| match &note.target {
        NoteTarget::File(path) | NoteTarget::Lines { path, .. } => Some(path.trim_start_matches('/').to_owned()),
        _ => None,
    };
    let files = if review.notes.iter().any(|n| path(n).is_some()) { files(hub, review.pr.id)? } else { Vec::new() };
    // GitHub knows a file by its new name.
    let named = |path: &str| files.iter().find(|(old, new)| new == path || old == path).map(|f| f.1.clone());
    if let Some(path) = review.notes.iter().filter_map(path).find(|p| named(p).is_none()) {
        return Err(PlanError::NoFile(path).into());
    }
    let empty = ReviewReport::default();
    let before = review.before.as_ref().unwrap_or(&empty);
    let head = &now.extra.head;
    let send = |note: &Note| send_note(hub, review.pr.id, head, note, path(note).and_then(|p| named(&p)));
    let lost = |note: &Note| find_note(hub, review.pr.id, note, path(note).and_then(|p| named(&p)));
    let notes = each(&review.notes, &before.notes, lost, send)?;
    let again = || {
        let now = active(hub, &review.pr)?;
        same_push(&now, review.seen).map(|()| now)
    };
    let vote = review.vote.map(|wanted| match &before.vote {
        Some(Row::Done(vote)) if *vote == wanted => Row::Done(wanted),
        _ if notes.iter().any(|n| n.done().is_none()) => Row::NotSent,
        _ => match again().and_then(|now| cast(hub, review.pr.id, &now, wanted)) {
            Ok(vote) => Row::Done(vote),
            Err(error) if error.unsure() => Row::Unsure(error),
            Err(error) => Row::Failed(error),
        },
    });
    Ok(Receipt::Review(ReviewReport { notes, vote }))
}

/// The first comment of a thread, by the number that the app has for it.
fn root(hub: &Hub, pr: u32, thread: u32) -> Result<(Root, ThreadStatus), WriteError> {
    let talk = talk_of(hub, pr)?;
    let mut same = talk.roots.iter().filter(|r| r.thread == thread);
    let (Some(root), None) = (same.next(), same.next()) else {
        return Err(refuse("the thread is not on the pull request any more. Read it again."));
    };
    let status = talk.threads.iter().find(|t| t.id == thread).map_or(ThreadStatus::Active, |t| t.status);
    Ok((root.clone(), status))
}

/// Each comment is sent alone and is visible at once. The answer is the number of its thread.
fn send_note(hub: &Hub, pr: u32, head: &str, note: &Note, path: Option<String>) -> Result<u32, WriteError> {
    let words = with_logins(&note.text);
    let general = matches!(note.target, NoteTarget::Pr | NoteTarget::Reply(CONVERSATION));
    if general {
        let path = hub.at(&format!("/issues/{pr}/comments"));
        hub.client.write(Method::Post, &path, Some(&json!({"body": words})), "comment on pull request")?;
        return Ok(CONVERSATION);
    }
    let comments = hub.at(&format!("/pulls/{pr}/comments"));
    let mut body = json!({"body": words, "commit_id": head, "path": path});
    match &note.target {
        NoteTarget::Reply(thread) => {
            let (root, _) = root(hub, pr, *thread)?;
            let path = format!("{comments}/{}/replies", root.comment);
            hub.client.write(Method::Post, &path, Some(&json!({"body": words})), "reply to thread")?;
            return Ok(*thread);
        }
        NoteTarget::Lines { side, first, last, .. } => {
            let side = if *side == Side::Old { "LEFT" } else { "RIGHT" };
            (body["line"], body["side"]) = (json!(last), json!(side));
            if first < last {
                (body["start_line"], body["start_side"]) = (json!(first), json!(side));
            }
        }
        _ => body["subject_type"] = json!("file"),
    }
    let saved = hub.client.write(Method::Post, &comments, Some(&body), "add review comment")?;
    Ok(whole(&saved, "/id").map(fold).unwrap_or_default())
}

/// A comment whose result was not known: it is there when you said these words in this place.
fn find_note(hub: &Hub, pr: u32, note: &Note, path: Option<String>) -> Result<Option<u32>, WriteError> {
    let talk = talk_of(hub, pr)?;
    let words = with_logins(&note.text);
    let said = |c: &PrComment| c.mine && c.body.trim() == words.trim();
    let same = |t: &&PrThread| match &note.target {
        NoteTarget::Pr | NoteTarget::Reply(CONVERSATION) => t.id == CONVERSATION && t.comments.iter().any(said),
        NoteTarget::Reply(id) => t.id == *id && t.comments.iter().any(said),
        NoteTarget::File(_) => t.last.is_none() && t.path == path && t.comments.first().is_some_and(said),
        NoteTarget::Lines { side, first, last, .. } => {
            let here = t.side == *side && t.first == Some(*first) && t.last == Some(*last) && t.path == path;
            here && t.comments.first().is_some_and(said)
        }
    };
    Ok(talk.threads.iter().find(same).map(|t| t.id))
}

fn cast(hub: &Hub, id: u32, now: &Now, wanted: Vote) -> Result<Vote, WriteError> {
    if hub.is_me(&now.extra.creator) {
        return Err(refuse(MY_OWN));
    }
    let reviews = hub.at(&format!("/pulls/{id}/reviews"));
    let event = match wanted {
        Vote::Approved | Vote::ApprovedWithSuggestions => "APPROVE",
        Vote::Waiting | Vote::Rejected => "REQUEST_CHANGES",
        Vote::NoVote => {
            let all = hub.client.list(&reviews, "read reviews")?;
            let mine = |r: &&Value| hub.is_me(&login_of(r.get("user"))) && vote_of(&text(r, "/state")) != Vote::NoVote;
            let last = all.iter().rfind(mine).and_then(|r| r.get("id")?.as_u64());
            let last = last.ok_or(PlanError::NoChanges)?;
            let body = json!({"message": "The reviewer took the vote back.", "event": "DISMISS"});
            hub.client.write(Method::Put, &format!("{reviews}/{last}/dismissals"), Some(&body), "take back the vote")?;
            return Ok(Vote::NoVote);
        }
    };
    let mut body = json!({"commit_id": now.extra.head, "event": event});
    if event == "REQUEST_CHANGES" {
        // GitHub does not take this vote without words.
        body["body"] = json!("Changes are needed. See the comments.");
    }
    let saved = hub.client.write(Method::Post, &reviews, Some(&body), "vote on pull request")?;
    let state = text(&saved, "/state");
    Ok(if state.is_empty() { wanted } else { vote_of(&state) })
}

pub(crate) fn vote(web: &dyn Transport, found: &Import, key: &PrKey, seen: u32, vote: Vote) -> Result<Receipt, WriteError> {
    let hub = pen(web, found, &key.place, true)?;
    let now = active(&hub, key)?;
    same_push(&now, seen)?;
    cast(&hub, key.id, &now, vote).map(Receipt::Vote)
}

pub(crate) fn thread(web: &dyn Transport, found: &Import, key: &PrKey, id: u32, wanted: ThreadStatus) -> Result<Receipt, WriteError> {
    if id == CONVERSATION {
        return Err(refuse("GitHub cannot resolve the conversation of a pull request, only threads in the files."));
    }
    let hub = pen(web, found, &key.place, true)?;
    let (root, old) = root(&hub, key.id, id)?;
    let (wanted, name) = match wanted {
        ThreadStatus::Active | ThreadStatus::Pending => (ThreadStatus::Active, "unresolveReviewThread"),
        _ => (ThreadStatus::Fixed, "resolveReviewThread"),
    };
    if old != wanted {
        let kind = format!("{}{}", name[..1].to_uppercase(), &name[1..]);
        let mutation = format!("mutation($input:{kind}Input!){{{name}(input:$input){{thread{{isResolved}}}}}}");
        hub.change(&mutation, json!({"threadId": root.node}), "set thread status")?;
    }
    Ok(Receipt::Thread(wanted))
}

/// How a pull request names an issue that its merge closes.
fn closes(key: &PrKey, spot: &Spot) -> String {
    let same = spot.place.org.eq_ignore_ascii_case(&key.place.org);
    if same { format!("Closes #{}", spot.id) } else { format!("Closes {}#{}", bare(&spot.place.org), spot.id) }
}

/// The issue that a line of the description closes, when the line says nothing else.
fn closing_line(line: &str) -> Option<String> {
    let mut words = line.trim().trim_start_matches(['-', '*']).split_whitespace();
    let verb = words.next()?.trim_end_matches(':').to_lowercase();
    let known = ["close", "closes", "closed", "fix", "fixes", "fixed", "resolve", "resolves", "resolved"];
    let target = words.next()?.trim_end_matches('.').to_lowercase();
    (known.contains(&verb.as_str()) && target.contains('#') && words.next().is_none()).then_some(target)
}

fn with_line(body: &str, line: &str) -> String {
    let body = body.trim_end();
    let gap = match body.lines().last() {
        None => "",
        Some(last) if closing_line(last).is_some() => "\n",
        Some(_) => "\n\n",
    };
    format!("{body}{gap}{line}")
}

/// GitHub links an issue by the words "Closes #12" in the description of the pull request.
pub(crate) fn link_items(
    web: &dyn Transport,
    found: &Import,
    key: &PrKey,
    (add, remove): (&[Spot], &[Spot]),
    before: &[Row<u32>],
) -> Result<Receipt, WriteError> {
    if add.is_empty() && remove.is_empty() {
        return Err(PlanError::NoChanges.into());
    }
    let hub = pen(web, found, &key.place, true)?;
    let work: Vec<(&Spot, bool)> = add.iter().map(|s| (s, true)).chain(remove.iter().map(|s| (s, false))).collect();
    let send = |(spot, add): &(&Spot, bool)| {
        let now = active(&hub, key)?;
        let line = closes(key, spot);
        let target = line.trim_start_matches("Closes ").to_lowercase();
        let long = format!("{}#{}", bare(&spot.place.org), spot.id).to_lowercase();
        let is_it = |line: &&str| closing_line(line).is_some_and(|t| t == target || t == long);
        let body = now.body();
        let new = if *add {
            if body.lines().any(|line| is_it(&line)) {
                return Ok(spot.id);
            }
            with_line(&body, &line)
        } else {
            if !body.lines().any(|line| is_it(&line)) {
                return Err(refuse(format!(
                    "the description of the pull request has no line \"{line}\". Remove the link on GitHub, or change the description."
                )));
            }
            body.lines().filter(|line| !is_it(line)).collect::<Vec<_>>().join("\n").trim_end().to_owned()
        };
        check_body(&new)?;
        let path = hub.at(&format!("/pulls/{}", key.id));
        hub.client.write(Method::Patch, &path, Some(&json!({"body": new})), "link issues")?;
        Ok(spot.id)
    };
    // To send a link again changes nothing when it is there, so a lost one is simply sent.
    each(&work, before, |_| Ok(None), send).map(Receipt::Links)
}

fn branch(name: &str) -> &str {
    name.trim().trim_start_matches("refs/heads/")
}

fn reviewer(person: &Person) -> Result<Value, PlanError> {
    if person.unique.trim().is_empty() {
        // A team has only the short name from the page of the pull request.
        return if person.id.trim().is_empty() || person.id == "team" {
            Err(PlanError::UnknownPerson(person.name.clone()))
        } else {
            Ok(json!({"team_reviewers": [person.id]}))
        };
    }
    Ok(json!({"reviewers": [person.unique]}))
}

pub(crate) fn create(web: &dyn Transport, found: &Import, new: &NewPr) -> Result<Receipt, WriteError> {
    check_title(&new.title)?;
    let (source, target) = (branch(&new.source), branch(&new.target));
    if source.is_empty() || target.is_empty() || source == target {
        return Err(PlanError::BadValue("the branch".into()).into());
    }
    let hub = pen(web, found, &new.place, true)?;
    if new.reviewers.iter().any(|(p, _)| hub.is_me(&p.unique)) {
        return Err(refuse("GitHub does not let you review your own pull request."));
    }
    let mut people: Vec<String> = Vec::new();
    for (person, _) in &new.reviewers {
        reviewer(person)?;
        people.push(person.unique.clone());
    }
    let key = PrKey { place: new.place.clone(), repo: new.repo.clone(), id: 0 };
    let mut words = with_logins(&new.description);
    for id in &new.items {
        words = with_line(&words, &closes(&key, &Spot { place: new.place.clone(), id: *id }));
    }
    check_body(&words)?;
    let body = json!({"title": new.title.trim(), "head": source, "base": target, "body": words, "draft": new.draft});
    let saved = hub.client.write(Method::Post, &hub.at("/pulls"), Some(&body), "create pull request")?;
    let state = saved_state(&key, &saved);
    if state.id == 0 {
        let error = hub.client.error(ErrorKind::Unexpected, "create pull request", "the reply has no number");
        return Err(hub.half(error, "The pull request can be there."));
    }
    if !people.is_empty() {
        let path = hub.at(&format!("/pulls/{}/requested_reviewers", state.id));
        let asked = hub.client.write(Method::Post, &path, Some(&json!({"reviewers": people})), "ask for reviews");
        asked.map_err(|error| hub.half(error, &format!("Pull request {} is made.", state.id)))?;
    }
    Ok(Receipt::Pr(state))
}

fn set_draft(hub: &Hub, now: &Now, draft: bool) -> Result<(), AdoError> {
    let (kind, name) = if draft {
        ("ConvertPullRequestToDraft", "convertPullRequestToDraft")
    } else {
        ("MarkPullRequestReadyForReview", "markPullRequestReadyForReview")
    };
    let mutation = format!("mutation($input:{kind}Input!){{{name}(input:$input){{pullRequest{{isDraft}}}}}}");
    hub.change(&mutation, json!({"pullRequestId": text(&now.node, "/id")}), "change draft").map(|_| ())
}

pub(crate) fn edit(web: &dyn Transport, found: &Import, key: &PrKey, edit: &PrEdit) -> Result<Receipt, WriteError> {
    if let Some(title) = &edit.title {
        check_title(&title.new)?;
    }
    if let Some(description) = &edit.description {
        check_body(&description.new)?;
    }
    let hub = pen(web, found, &key.place, true)?;
    let now = active(&hub, key)?;
    let mut body = Map::new();
    if let Some(swap) = &edit.title {
        if now.pr.title != swap.old {
            return Err(PlanError::Changed("title").into());
        }
        body.insert("title".into(), json!(swap.new.trim()));
    }
    if let Some(swap) = &edit.description {
        if now.body() != swap.old.replace("\r\n", "\n") {
            return Err(PlanError::Changed("description").into());
        }
        body.insert("body".into(), json!(with_logins(&swap.new)));
    }
    if let Some(swap) = &edit.target {
        if now.pr.target_branch != branch(&swap.old) {
            return Err(PlanError::Changed("target branch").into());
        }
        body.insert("base".into(), json!(branch(&swap.new)));
    }
    let draft = edit.draft.filter(|draft| *draft != now.pr.draft);
    if body.is_empty() && draft.is_none() {
        return Err(PlanError::NoChanges.into());
    }
    let mut state = read_state(key, &now);
    let saved = !body.is_empty();
    if saved {
        let path = hub.at(&format!("/pulls/{}", key.id));
        state = saved_state(key, &hub.client.write(Method::Patch, &path, Some(&Value::Object(body)), "edit pull request")?);
    }
    if let Some(draft) = draft {
        let error = |error| if saved { hub.half(error, "The text is saved.") } else { error.into() };
        set_draft(&hub, &now, draft).map_err(error)?;
        state.draft = draft;
    }
    Ok(Receipt::Pr(state))
}

/// GitHub has no optional reviewers: everyone who is asked shows as asked.
pub(crate) fn add_reviewer(web: &dyn Transport, found: &Import, key: &PrKey, person: &Person) -> Result<Receipt, WriteError> {
    let body = reviewer(person)?;
    let hub = pen(web, found, &key.place, true)?;
    let now = active(&hub, key)?;
    if person.unique.eq_ignore_ascii_case(&now.extra.creator) {
        return Err(refuse("GitHub does not let the author review the pull request."));
    }
    if now.extra.reviewers.iter().any(|r| r.required && r.person.id.eq_ignore_ascii_case(&person.unique)) {
        return Err(PlanError::NoChanges.into());
    }
    let path = hub.at(&format!("/pulls/{}/requested_reviewers", key.id));
    hub.client.write(Method::Post, &path, Some(&body), "add reviewer")?;
    Ok(Receipt::Pr(read_state(key, &now)))
}

pub(crate) fn remove_reviewer(web: &dyn Transport, found: &Import, key: &PrKey, person: &Person) -> Result<Receipt, WriteError> {
    let body = reviewer(person)?;
    let hub = pen(web, found, &key.place, true)?;
    let now = active(&hub, key)?;
    let is_team = person.unique.trim().is_empty();
    let row =
        now.extra.reviewers.iter().find(|r| if is_team { r.person.id == "team" } else { r.person.id.eq_ignore_ascii_case(&person.unique) });
    let row = row.ok_or(PlanError::NoChanges)?;
    if !row.required {
        return Err(refuse(format!("{} gave a review already, and GitHub keeps it.", person.name)));
    }
    // GitHub asks for the list of people also when there are only teams.
    let mut body = body;
    if is_team {
        body["reviewers"] = json!([]);
    }
    let path = hub.at(&format!("/pulls/{}/requested_reviewers", key.id));
    hub.client.write(Method::Delete, &path, Some(&body), "remove reviewer")?;
    Ok(Receipt::Pr(read_state(key, &now)))
}

fn method(strategy: MergeStrategy) -> Option<&'static str> {
    match strategy {
        MergeStrategy::NoFastForward => Some("merge"),
        MergeStrategy::Squash => Some("squash"),
        MergeStrategy::Rebase => Some("rebase"),
        MergeStrategy::RebaseMerge => None,
    }
}

/// The first line and the rest of the message of the merge commit.
fn message(options: &MergeOptions) -> Option<(String, String)> {
    let words = options.message.as_deref().map(str::trim).filter(|m| !m.is_empty() && options.strategy != MergeStrategy::Rebase)?;
    let (title, rest) = words.split_once('\n').unwrap_or((words, ""));
    Some((title.trim().to_owned(), rest.trim().to_owned()))
}

fn ready(hub: &Hub, now: &Now, seen: u32, wanted: &MergeOptions) -> Result<&'static str, WriteError> {
    if now.pr.draft {
        return Err(PlanError::PrDraft.into());
    }
    same_push(now, seen)?;
    let Some(method) = method(wanted.strategy).filter(|_| now.strategies().contains(&wanted.strategy)) else {
        return Err(PlanError::Strategy(wanted.strategy).into());
    };
    let issues = now.node.pointer("/closingIssuesReferences/nodes").and_then(Value::as_array).map_or(0, Vec::len);
    if !wanted.close_items && issues > 0 && now.pr.target_branch == text(&now.repo, "/defaultBranchRef/name") {
        return Err(refuse("GitHub closes the linked issues at this merge. Remove the links first, or allow it."));
    }
    if wanted.delete_source && !text(&now.node, "/headRepository/nameWithOwner").eq_ignore_ascii_case(bare(&hub.connection.org)) {
        return Err(refuse("the source branch is in another repository, so it cannot be deleted here. Turn that off."));
    }
    Ok(method)
}

fn cleans_up(now: &Now) -> bool {
    now.repo.get("deleteBranchOnMerge").and_then(Value::as_bool) == Some(true)
}

fn complete(hub: &Hub, key: &PrKey, seen: u32, options: &MergeOptions) -> Result<PrState, WriteError> {
    let now = active(hub, key)?;
    let method = ready(hub, &now, seen, options)?;
    if now.pr.conflicts {
        return Err(PlanError::PrConflict.into());
    }
    let (checks, _) = checks_of(hub, key.id)?;
    let waiting: Vec<Check> = checks.into_iter().filter(|c| c.blocking && !c.passes()).collect();
    if !waiting.is_empty() {
        return Err(WriteError::Policy(waiting));
    }
    // With the commit, GitHub refuses the merge when somebody pushed in this moment.
    let mut body = json!({"sha": now.extra.head, "merge_method": method});
    if let Some((title, rest)) = message(options) {
        (body["commit_title"], body["commit_message"]) = (json!(title), json!(rest));
    }
    let path = hub.at(&format!("/pulls/{}/merge", key.id));
    hub.client.write(Method::Put, &path, Some(&body), "complete pull request")?;
    if options.delete_source && !cleans_up(&now) {
        let path = hub.at(&format!("/git/refs/heads/{}", branch_path(&now.pr.source_branch)));
        let gone = hub.client.write(Method::Delete, &path, None, "delete source branch");
        gone.map_err(|error| hub.half(error, "The pull request is merged."))?;
    }
    Ok(PrState { status: PrStatus::Completed, auto_complete: None, merge: "succeeded".into(), ..read_state(key, &now) })
}

fn auto_complete(hub: &Hub, key: &PrKey, seen: u32, options: &MergeOptions) -> Result<PrState, WriteError> {
    const MUTATION: &str = "mutation($input:EnablePullRequestAutoMergeInput!){enablePullRequestAutoMerge(input:$input){\
                            pullRequest{autoMergeRequest{enabledBy{login}}}}}";
    let now = active(hub, key)?;
    let method = ready(hub, &now, seen, options)?;
    if options.delete_source && !cleans_up(&now) {
        return Err(refuse("GitHub deletes the branch after an automatic merge only when the repository is set so. Turn that off."));
    }
    let mut input =
        json!({"pullRequestId": text(&now.node, "/id"), "mergeMethod": method.to_uppercase(), "expectedHeadOid": now.extra.head});
    if let Some((title, rest)) = message(options) {
        (input["commitHeadline"], input["commitBody"]) = (json!(title), json!(rest));
    }
    hub.change(MUTATION, input, "set auto-complete")?;
    Ok(PrState { auto_complete: Some(person(&hub.login)), ..read_state(key, &now) })
}

pub(crate) fn finish(web: &dyn Transport, found: &Import, key: &PrKey, how: &Finish) -> Result<Receipt, WriteError> {
    const CANCEL: &str = "mutation($input:DisablePullRequestAutoMergeInput!){disablePullRequestAutoMerge(input:$input){\
                          pullRequest{number}}}";
    let hub = &pen(web, found, &key.place, true)?;
    let set = |state: &str, operation: &'static str| {
        let path = hub.at(&format!("/pulls/{}", key.id));
        hub.client.write(Method::Patch, &path, Some(&json!({"state": state})), operation).map(|saved| saved_state(key, &saved))
    };
    let state = match how {
        Finish::Complete { seen, options } => complete(hub, key, *seen, options)?,
        Finish::AutoComplete { seen, options } => auto_complete(hub, key, *seen, options)?,
        Finish::CancelAutoComplete => {
            let now = active(hub, key)?;
            hub.change(CANCEL, json!({"pullRequestId": text(&now.node, "/id")}), "cancel auto-complete")?;
            PrState { auto_complete: None, ..read_state(key, &now) }
        }
        Finish::Abandon => {
            active(hub, key)?;
            set("closed", "close pull request")?
        }
        Finish::Reactivate => {
            if now_of(hub, key.id)?.pr.status != PrStatus::Abandoned {
                return Err(PlanError::PrClosed.into());
            }
            set("open", "reopen pull request")?
        }
    };
    Ok(Receipt::Pr(state))
}
