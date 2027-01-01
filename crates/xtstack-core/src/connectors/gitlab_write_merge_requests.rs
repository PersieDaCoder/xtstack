//! Changes to merge requests of GitLab: create, edit, reviewers, linked issues, merge and close.

use serde_json::{Map, Value, json};

use crate::ado_http::client::{AdoError, ErrorKind, Method};
use crate::ado_http::read_helpers::{list, number, text};
use crate::connectors::gitlab_changes::same_push;
use crate::connectors::gitlab_client::{Desk, person};
use crate::connectors::gitlab_issues::CLOSED;
use crate::connectors::gitlab_merge_requests::{
    approvals, bare_title, checks, flag, linked_issues, merge_state, raw_merge_request, status, strategies, with_addresses,
    without_addresses,
};
use crate::connectors::gitlab_text::no_commands;
use crate::connectors::provider::{host_and_path, item_page, pull_page_of};
use crate::data::write_dispatch::{PrState, Receipt, Row, each};
use crate::data::write_edits::{Finish, MergeOptions, NewPr, PrEdit, Spot, check_title};
use crate::data::write_errors::{PlanError, WriteError};
use crate::model::{Check, MergeStrategy, Person, PrKey, PrStatus};

pub(crate) const TEXT_LIMIT: usize = 1_000_000;

fn setup(reason: impl Into<String>) -> WriteError {
    WriteError::Setup(reason.into())
}

pub(crate) fn open_any(pen: &Desk, key: &PrKey) -> Result<Value, WriteError> {
    Ok(raw_merge_request(pen, key.id)?)
}

pub(crate) fn open_active(pen: &Desk, key: &PrKey) -> Result<Value, WriteError> {
    let value = open_any(pen, key)?;
    if status(&value) != PrStatus::Active { Err(PlanError::PrClosed.into()) } else { Ok(value) }
}

fn state(key: &PrKey, value: &Value) -> PrState {
    let key = PrKey { id: number(value, "/iid").unwrap_or(key.id), ..key.clone() };
    let status = status(value);
    let auto = flag(value, "/merge_when_pipeline_succeeds") && status == PrStatus::Active;
    PrState {
        url: pull_page_of(&key),
        place: key.place,
        repo: key.repo,
        id: key.id,
        status,
        draft: flag(value, "/draft"),
        auto_complete: auto.then(|| value.get("merge_user").filter(|u| u.is_object()).map(person).unwrap_or_default()),
        merge: merge_state(value).into(),
    }
}

fn save(pen: &Desk, key: &PrKey, body: &Value, operation: &'static str) -> Result<Value, WriteError> {
    let saved = pen.rest.write(Method::Put, &pen.at(&format!("/merge_requests/{}", key.id)), Some(body), operation)?;
    if number(&saved, "/iid") != Some(key.id) {
        let error = pen.rest.error(ErrorKind::Unexpected, operation, "sent, but the reply has no merge request. Read it again");
        return Err(AdoError { unsure: true, ..error }.into());
    }
    Ok(saved)
}

fn branch(name: &str) -> &str {
    name.trim().trim_start_matches("refs/heads/")
}

fn draft_title(title: &str, draft: bool) -> String {
    format!("{}{}", if draft { "Draft: " } else { "" }, bare_title(title))
}

fn check_words(title: Option<&str>, description: Option<&str>) -> Result<(), PlanError> {
    title.map_or(Ok(()), |title| check_title(bare_title(title)))?;
    if description.is_some_and(|d| d.chars().count() > TEXT_LIMIT) { Err(PlanError::LongText(TEXT_LIMIT)) } else { Ok(()) }
}

fn user_id(person: &Person) -> Result<u64, PlanError> {
    person.id.parse().map_err(|_| PlanError::UnknownPerson(person.name.clone()))
}

const NOT_REQUIRED: &str = "GitLab has no required reviewer. Approval rules ask for a number of approvals. Add the person as optional.";

pub(crate) fn create(pen: &Desk, new: &NewPr) -> Result<Receipt, WriteError> {
    check_words(Some(&new.title), Some(&new.description))?;
    let (source, target) = (branch(&new.source), branch(&new.target));
    if source.is_empty() || target.is_empty() || source == target {
        return Err(PlanError::BadValue("the branch".into()).into());
    }
    if new.reviewers.iter().any(|r| r.1) {
        return Err(setup(NOT_REQUIRED));
    }
    let reviewers = new.reviewers.iter().map(|(p, _)| user_id(p)).collect::<Result<Vec<u64>, _>>()?;
    let mut words = no_commands(&without_addresses(pen, &new.description));
    for id in &new.items {
        words = with_line(&words, &format!("{RELATED} #{id}"));
    }
    let mut body = json!({
        "source_branch": source,
        "target_branch": target,
        "title": draft_title(&new.title, new.draft),
        "description": words,
    });
    if !reviewers.is_empty() {
        body["reviewer_ids"] = json!(reviewers);
    }
    let saved = pen.rest.write(Method::Post, &pen.at("/merge_requests"), Some(&body), "create the merge request")?;
    let Some(id) = number(&saved, "/iid") else {
        let hint = "the reply has no merge request. Look for it before you send it again";
        let error = pen.rest.error(ErrorKind::Unexpected, "create the merge request", hint);
        return Err(AdoError { unsure: true, ..error }.into());
    };
    let key = PrKey { place: new.place.clone(), repo: new.repo.clone(), id };
    Ok(Receipt::Pr(state(&key, &saved)))
}

pub(crate) fn edit(pen: &Desk, key: &PrKey, edit: &PrEdit) -> Result<Receipt, WriteError> {
    check_words(edit.title.as_ref().map(|s| s.new.as_str()), edit.description.as_ref().map(|s| s.new.as_str()))?;
    let value = open_active(pen, key)?;
    let title = text(&value, "/title");
    let mut body = Map::new();
    if let Some(swap) = &edit.title
        && bare_title(&title) != bare_title(&swap.old)
    {
        return Err(PlanError::Changed("title").into());
    }
    if edit.title.is_some() || edit.draft.is_some() {
        // The title says whether it is a draft.
        let words = edit.title.as_ref().map_or(title.as_str(), |s| s.new.as_str());
        let new = draft_title(words, edit.draft.unwrap_or_else(|| flag(&value, "/draft")));
        if new != title {
            body.insert("title".into(), json!(new));
        }
    }
    if let Some(swap) = &edit.description {
        if with_addresses(pen, &text(&value, "/description")) != swap.old {
            return Err(PlanError::Changed("description").into());
        }
        body.insert("description".into(), json!(no_commands(&without_addresses(pen, &swap.new))));
    }
    if let Some(swap) = &edit.target {
        if text(&value, "/target_branch") != branch(&swap.old) {
            return Err(PlanError::Changed("target branch").into());
        }
        body.insert("target_branch".into(), json!(branch(&swap.new)));
    }
    if body.is_empty() {
        return Err(PlanError::NoChanges.into());
    }
    guarded(pen, key, &value, body, "edit the merge request").map(|saved| Receipt::Pr(state(key, &saved)))
}

/// Saves the title or the description only when nobody changed them after `value` was read.
fn guarded(pen: &Desk, key: &PrKey, value: &Value, mut body: Map<String, Value>, operation: &'static str) -> Result<Value, WriteError> {
    if let Some(version) = value.get("lock_version").filter(|v| v.is_u64()) {
        body.insert("lock_version".into(), version.clone());
    }
    save(pen, key, &Value::Object(body), operation).map_err(|error| match error {
        WriteError::Ado(error) if error.status == Some(409) => PlanError::Changed("title or description").into(),
        error => error,
    })
}

fn reviewer_ids(value: &Value) -> Vec<u64> {
    list(value, "reviewers").iter().filter_map(|r| r.get("id")?.as_u64()).collect()
}

pub(crate) fn add_reviewer(pen: &Desk, key: &PrKey, person: &Person, required: bool) -> Result<Receipt, WriteError> {
    if required {
        return Err(setup(NOT_REQUIRED));
    }
    let id = user_id(person)?;
    let value = open_active(pen, key)?;
    let old = reviewer_ids(&value);
    if old.contains(&id) {
        return Err(PlanError::NoChanges.into());
    }
    let all: Vec<u64> = old.iter().copied().chain([id]).collect();
    let saved = save(pen, key, &json!({ "reviewer_ids": all }), "add the reviewer")?;
    if !reviewer_ids(&saved).contains(&id) {
        return Err(setup(format!("GitLab did not take {} as a reviewer. The free edition allows only one.", person.name)));
    }
    Ok(Receipt::Pr(state(key, &saved)))
}

pub(crate) fn remove_reviewer(pen: &Desk, key: &PrKey, person: &Person) -> Result<Receipt, WriteError> {
    let id = user_id(person)?;
    let value = open_active(pen, key)?;
    let mut all = reviewer_ids(&value);
    if !all.contains(&id) {
        return Err(PlanError::NoChanges.into());
    }
    all.retain(|old| *old != id);
    // A zero takes all of them away.
    let body = json!({ "reviewer_ids": if all.is_empty() { vec![0] } else { all } });
    save(pen, key, &body, "remove the reviewer").map(|saved| Receipt::Pr(state(key, &saved)))
}

const RELATED: &str = "Related to";

/// How a merge request names an issue: `#5`, `group/other#5`, or its page on another host.
fn reference(key: &PrKey, spot: &Spot) -> String {
    let ((host, path), (own_host, own_path)) = (host_and_path(&spot.place.org), host_and_path(&key.place.org));
    if !host.eq_ignore_ascii_case(own_host) {
        item_page(&spot.place.org, &spot.place.project, spot.id)
    } else if path.eq_ignore_ascii_case(own_path) {
        format!("#{}", spot.id)
    } else {
        format!("{path}#{}", spot.id)
    }
}

fn with_line(words: &str, line: &str) -> String {
    if words.lines().any(|l| l.trim().eq_ignore_ascii_case(line)) {
        return words.to_owned();
    }
    [words.trim_end(), line].into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join("\n\n")
}

/// Takes out the lines that only link this issue, such as `Closes #5`.
fn without_line(words: &str, reference: &str) -> String {
    let starts = ["related to", "relates to", "closes", "close", "fixes", "fix", "resolves", "resolve", "implements", "implement"];
    let links = |line: &str| {
        let line = line.trim().trim_end_matches('.').to_lowercase();
        let rest = line.strip_suffix(&reference.to_lowercase()).map(|r| r.trim_end().trim_end_matches(':').to_owned());
        rest.is_some_and(|start| starts.contains(&start.as_str()))
    };
    words.lines().filter(|l| !links(l)).collect::<Vec<_>>().join("\n").trim_end().to_owned()
}

fn is_linked(pen: &Desk, id: u32, spot: &Spot) -> Result<bool, WriteError> {
    let (closes, related) = linked_issues(pen, id)?;
    Ok(closes.iter().chain(&related).any(|i| i.id == spot.id && i.org.eq_ignore_ascii_case(&spot.place.org)))
}

/// GitLab links an issue that the description names.
pub(crate) fn link_items(pen: &Desk, key: &PrKey, add: &[Spot], remove: &[Spot], before: &[Row<u32>]) -> Result<Receipt, WriteError> {
    if add.is_empty() && remove.is_empty() {
        return Err(PlanError::NoChanges.into());
    }
    let work: Vec<(&Spot, bool)> = add.iter().map(|s| (s, true)).chain(remove.iter().map(|s| (s, false))).collect();
    let send = |(spot, add): &(&Spot, bool)| {
        let value = open_any(pen, key)?;
        let (old, name) = (text(&value, "/description"), reference(key, spot));
        let new = if *add { with_line(&old, &format!("{RELATED} {name}")) } else { without_line(&old, &name) };
        let linked = is_linked(pen, key.id, spot)?;
        if linked == *add {
            return Ok(spot.id);
        }
        if new.trim_end() == old.trim_end() {
            if *add {
                return Ok(spot.id);
            }
            let reason = format!("the text of the merge request names {name}. Edit the title, the description or the commits.");
            return Err(setup(reason));
        }
        let body = Map::from_iter([("description".to_owned(), json!(new))]);
        guarded(pen, key, &value, body, "link the issue").map(|_| spot.id)
    };
    // To read the description again shows whether an unsure try was saved.
    each(&work, before, |_| Ok(None), send).map(Receipt::Links)
}

/// The commit to merge, when the merge request is still what the user read.
fn ready(pen: &Desk, key: &PrKey, value: &Value, settings: &Value, seen: u32, wanted: &MergeOptions) -> Result<String, WriteError> {
    if flag(value, "/draft") {
        return Err(PlanError::PrDraft.into());
    }
    let all = same_push(pen, key.id, seen)?;
    if !strategies(settings).contains(&wanted.strategy) {
        return Err(PlanError::Strategy(wanted.strategy).into());
    }
    let (closes, related) = linked_issues(pen, key.id)?;
    let closing = settings.get("autoclose_referenced_issues").and_then(Value::as_bool).unwrap_or(true);
    let names = |items: Vec<crate::model::ItemRef>| {
        items.into_iter().filter(|i| i.state != CLOSED).map(|i| format!("#{}", i.id)).collect::<Vec<_>>().join(", ")
    };
    let (will, stay) = if closing { (names(closes), names(related)) } else { (String::new(), names([closes, related].concat())) };
    // The text decides which issues a merge closes, so a merge cannot do anything else.
    if !wanted.close_items && !will.is_empty() {
        return Err(setup(format!(
            "the merge closes {will}, because the text says so. Choose to complete the linked items, or edit the text."
        )));
    }
    if wanted.close_items && !stay.is_empty() {
        return Err(setup(format!(
            "the merge does not close {stay}. Write \"Closes #…\" in the description, or do not choose to complete the linked items."
        )));
    }
    all.last().map(|v| v.head.clone()).filter(|h| !h.is_empty()).ok_or_else(|| setup("GitLab gave no last commit. Read it again."))
}

fn merge(pen: &Desk, key: &PrKey, seen: u32, wanted: &MergeOptions, head: &str, auto: bool) -> Result<Receipt, WriteError> {
    let squash = wanted.strategy == MergeStrategy::Squash;
    let mut body = json!({"sha": head, "squash": squash, "should_remove_source_branch": wanted.delete_source});
    if auto {
        // The second name is for GitLab before 17.11.
        body["auto_merge"] = json!(true);
        body["merge_when_pipeline_succeeds"] = json!(true);
    }
    if let Some(message) = wanted.message.as_ref().filter(|m| !m.trim().is_empty()) {
        body[if squash { "squash_commit_message" } else { "merge_commit_message" }] = json!(message);
    }
    let path = pen.at(&format!("/merge_requests/{}/merge", key.id));
    let operation = if auto { "set auto-merge" } else { "merge" };
    match pen.rest.write(Method::Put, &path, Some(&body), operation) {
        Ok(saved) if number(&saved, "/iid") == Some(key.id) => Ok(Receipt::Pr(state(key, &saved))),
        Ok(_) => {
            let error = pen.rest.error(ErrorKind::Unexpected, operation, "sent, but the reply has no merge request. Read it again");
            Err(AdoError { unsure: true, ..error }.into())
        }
        Err(error) if error.status == Some(409) => Err(same_push(pen, key.id, seen).err().unwrap_or_else(|| error.into())),
        Err(error) => Err(error.into()),
    }
}

pub(crate) fn finish(pen: &Desk, key: &PrKey, how: &Finish) -> Result<Receipt, WriteError> {
    if let Finish::Reactivate = how {
        if status(&open_any(pen, key)?) != PrStatus::Abandoned {
            return Err(PlanError::PrClosed.into());
        }
        let saved = save(pen, key, &json!({"state_event": "reopen"}), "reopen the merge request")?;
        return Ok(Receipt::Pr(state(key, &saved)));
    }
    let value = open_active(pen, key)?;
    match how {
        Finish::Complete { seen, options } => {
            let settings = pen.get("", "read the project")?;
            let head = ready(pen, key, &value, &settings, *seen, options)?;
            if merge_state(&value) == "conflicts" {
                return Err(PlanError::PrConflict.into());
            }
            let approvals = approvals(pen, key.id).unwrap_or_default();
            let waiting: Vec<Check> = checks(&value, &settings, &approvals).into_iter().filter(|c| c.blocking && !c.passes()).collect();
            if !waiting.is_empty() {
                return Err(WriteError::Policy(waiting));
            }
            merge(pen, key, *seen, options, &head, false)
        }
        Finish::AutoComplete { seen, options } => {
            let settings = pen.get("", "read the project")?;
            let head = ready(pen, key, &value, &settings, *seen, options)?;
            merge(pen, key, *seen, options, &head, true)
        }
        Finish::CancelAutoComplete => {
            if !flag(&value, "/merge_when_pipeline_succeeds") {
                return Err(PlanError::NoChanges.into());
            }
            // GitLab 19.5 has a new name, but every version 4 of the API knows this one.
            let path = pen.at(&format!("/merge_requests/{}/cancel_merge_when_pipeline_succeeds", key.id));
            let reply = pen.rest.write(Method::Post, &path, None, "cancel auto-merge")?;
            if text(&reply, "/status") == "error" {
                return Err(setup(format!("GitLab did not cancel the auto-merge: {}.", text(&reply, "/message"))));
            }
            let now = raw_merge_request(pen, key.id).map_err(|error| {
                let hint = format!("the auto-merge is cancelled, but the merge request could not be read ({})", error.hint);
                WriteError::from(AdoError { hint, unsure: true, ..error })
            })?;
            Ok(Receipt::Pr(state(key, &now)))
        }
        Finish::Abandon | Finish::Reactivate => {
            let saved = save(pen, key, &json!({"state_event": "close"}), "close the merge request")?;
            Ok(Receipt::Pr(state(key, &saved)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_line_that_links_goes_away() {
        let words = "Fixes the login.\n\nCloses #5\nRelated to #51\nSee #5 for more";
        assert_eq!(without_line(words, "#5"), "Fixes the login.\n\nRelated to #51\nSee #5 for more");
        assert_eq!(with_line("Text\n", "Related to #5"), "Text\n\nRelated to #5");
        assert_eq!(with_line("related to #5", "Related to #5"), "related to #5");
    }

    #[test]
    fn a_draft_is_a_word_in_the_title() {
        assert_eq!(draft_title("[Draft] Draft: Login", true), "Draft: Login");
        assert_eq!(draft_title("Draft: Login", false), "Login");
    }
}
