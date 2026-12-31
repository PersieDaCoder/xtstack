//! Changes to issues of GitHub: fields, comments, new issues and sub-issues.
//!
//! GitHub takes no revision with a change. So the issue is read again just before, and a change by
//! somebody else in between stops the write.

use std::cell::RefCell;

use serde_json::{Map, Value, json};

use crate::accounts::credentials::Import;
use crate::ado_http::client::{AdoError, ErrorKind, Method, Transport, segment};
use crate::ado_http::read_helpers::{number, text};
use crate::connectors::github_client::{Hub, fold, login_of, pen, person, revision, second, whole};
use crate::connectors::github_forms::{PARENT, issue_types, milestones};
use crate::connectors::github_items::{
    CLOSED, ISSUE, NOT_PLANNED, OPEN, assignees, html_of, is_pull, issues, item_comment, labels, parent_of, raw_comments, raw_issue,
    shown_assignee, state_of, work_item,
};
use crate::connectors::github_text::{editable, to_markdown};
use crate::data::write_dispatch::{Receipt, Row, each};
use crate::data::write_edits::{FieldEdit, FieldValue, ItemPatch, ItemRel, LinkEdit, NewItem, Spot, check_text, field};
use crate::data::write_errors::{PlanError, ServerChange, Stale, WriteError};
use crate::dates::now;
use crate::html::edit_loses;
use crate::model::{ItemComment, Project, WorkItem};

/// The longest text of an issue or a comment.
pub(crate) const TEXT_LIMIT: usize = 65_536;
const DAY: i64 = 86_400_000;

pub(crate) fn refuse(why: impl Into<String>) -> WriteError {
    WriteError::Setup(why.into())
}

fn issue_of(hub: &Hub, id: u32) -> Result<Value, WriteError> {
    let issue = raw_issue(hub, id)?;
    if is_pull(&issue) {
        return Err(refuse(format!("{id} is a pull request, not an issue.")));
    }
    Ok(issue)
}

/// The Markdown of a text from the editor.
fn markdown(html: &str, what: &str) -> Result<String, WriteError> {
    let words =
        to_markdown(html).ok_or_else(|| refuse(format!("{what} holds formatting that Markdown does not have, such as a color.")))?;
    if words.chars().count() > TEXT_LIMIT {
        return Err(PlanError::LongText(TEXT_LIMIT).into());
    }
    Ok(words)
}

/// What the app calls a field, for the reason of a refusal.
fn no_field(name: &str) -> WriteError {
    let what = match name {
        field::AREA => "areas",
        field::PRIORITY => "a priority",
        field::SEVERITY => "a severity",
        field::ESTIMATE | field::REMAINING | field::COMPLETED => "hours",
        field::START | field::FINISH => "dates",
        field::CRITERIA => "a field for acceptance criteria. Write them in the description",
        _ => return PlanError::BadField(name.to_owned()).into(),
    };
    refuse(format!("an issue of GitHub has no {what}."))
}

/// The name of the project stands for "none" in the pickers of areas and iterations.
fn is_none(place: &Project, edit: &FieldEdit) -> bool {
    let shown = edit.shown();
    shown.trim().is_empty() || shown.trim().eq_ignore_ascii_case(&place.project)
}

fn milestone(hub: &Hub, edit: &FieldEdit) -> Result<Value, WriteError> {
    if is_none(&hub.place(), edit) {
        return Ok(Value::Null);
    }
    let wanted = edit.shown();
    let mut all = milestones(hub)?;
    // Two milestones can have one title.
    all.sort_by_key(|m| !m.open);
    let found = all.iter().find(|m| m.sprint.name.eq_ignore_ascii_case(wanted.trim()));
    found.map(|m| json!(m.number)).ok_or_else(|| refuse(format!("the repository has no milestone {}.", wanted.trim())))
}

fn login(edit: &FieldEdit) -> Result<Option<String>, WriteError> {
    let name = match &edit.value {
        Some(FieldValue::Person(person)) if person.unique.trim().is_empty() => {
            return Err(PlanError::UnknownPerson(person.name.clone()).into());
        }
        Some(FieldValue::Person(person)) => person.unique.clone(),
        _ => edit.shown(),
    };
    Ok(Some(name.trim().trim_start_matches('@').to_owned()).filter(|n| !n.is_empty()))
}

fn tags(edit: &FieldEdit) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for tag in edit.shown().split(';').map(str::trim).filter(|t| !t.is_empty()) {
        if !out.iter().any(|t| t.eq_ignore_ascii_case(tag)) {
            out.push(tag.to_owned());
        }
    }
    out
}

/// The body of the request for these edits. An edit that changes nothing is left out.
fn changes(hub: &Hub, place: &Project, issue: &Value, edits: &[FieldEdit]) -> Result<Map<String, Value>, WriteError> {
    let mut body = Map::new();
    for edit in edits {
        match edit.field.as_str() {
            field::TITLE => {
                let title = edit.shown().trim().to_owned();
                if title != text(issue, "/title") {
                    body.insert("title".into(), json!(title));
                }
            }
            field::STATE => {
                let wanted = edit.shown();
                let (state, reason) = match wanted.as_str() {
                    OPEN => ("open", "reopened"),
                    CLOSED => ("closed", "completed"),
                    NOT_PLANNED => ("closed", "not_planned"),
                    _ => return Err(refuse(format!("GitHub has no state {wanted} in XTStack. Use {OPEN}, {CLOSED} or {NOT_PLANNED}."))),
                };
                if wanted != state_of(issue) {
                    body.insert("state".into(), json!(state));
                    body.insert("state_reason".into(), json!(reason));
                }
            }
            field::ASSIGNEE => {
                let (old, new) = (shown_assignee(hub, issue), login(edit)?);
                if old.as_deref().map(str::to_lowercase) != new.as_deref().map(str::to_lowercase) {
                    // The other people of the issue stay.
                    let mut all = assignees(issue);
                    all.retain(|a| Some(a) != old.as_ref() && !new.as_ref().is_some_and(|n| n.eq_ignore_ascii_case(a)));
                    all.extend(new);
                    body.insert("assignees".into(), json!(all));
                }
            }
            field::ITERATION => {
                let wanted = milestone(hub, edit)?;
                if wanted.as_u64() != whole(issue, "/milestone/number") {
                    body.insert("milestone".into(), wanted);
                }
            }
            field::TAGS => {
                let sorted = |all: &[String]| {
                    let mut all: Vec<String> = all.iter().map(|t| t.to_lowercase()).collect();
                    all.sort();
                    all
                };
                let wanted = tags(edit);
                if sorted(&wanted) != sorted(&labels(issue)) {
                    body.insert("labels".into(), json!(wanted));
                }
            }
            field::DESCRIPTION => {
                let old = text(issue, "/body");
                let Some(before) = editable(&old) else {
                    return Err(refuse("the description holds Markdown that the editor cannot keep. Edit it on GitHub."));
                };
                let after = match &edit.value {
                    Some(FieldValue::Html(html)) => html.as_str(),
                    None => "",
                    Some(_) => return Err(PlanError::BadValue(edit.field.clone()).into()),
                };
                if edit_loses(&before, after) {
                    return Err(refuse("this change would lose formatting of the description. Edit it on GitHub."));
                }
                let new = markdown(after, "the description")?;
                if editable(&new).as_deref() != Some(&before) {
                    body.insert("body".into(), json!(new));
                }
            }
            field::AREA if is_none(place, edit) => {}
            other => return Err(no_field(other)),
        }
    }
    Ok(body)
}

/// Why the item is not the one that the user saw.
fn stale(hub: &Hub, issue: &Value, edits: &[FieldEdit]) -> WriteError {
    let Some(server) = work_item(hub, issue) else { return refuse("the issue could not be read again.") };
    // GitHub keeps no old revisions, so only the fields of this change can be compared.
    let now = |name: &str| match name {
        field::TITLE => server.title.clone(),
        field::STATE => server.state.clone(),
        field::ASSIGNEE => server.assigned_to.clone(),
        field::ITERATION => server.iteration.clone(),
        field::TAGS => server.tags.clone(),
        field::DESCRIPTION => server.description_html.clone(),
        _ => String::new(),
    };
    let changes = edits
        .iter()
        .map(|edit| ServerChange {
            field: edit.field.clone(),
            before: None,
            now: now(&edit.field),
            mine: Some(match &edit.value {
                Some(FieldValue::Html(html)) => html.clone(),
                _ => edit.shown(),
            }),
        })
        .collect();
    let path = hub.at(&format!("/issues/{}/timeline", server.id));
    let events = hub.client.list(&path, "read who changed the issue").unwrap_or_default();
    let actor = events.last().and_then(|e| e.get("actor").or(e.get("user"))).map(|a| person(&login_of(Some(a))));
    WriteError::Stale(Box::new(Stale {
        assignee: shown_assignee(hub, issue).map(|login| person(&login)),
        by: actor.unwrap_or_else(|| crate::model::Person { name: "Somebody".into(), ..Default::default() }),
        when: server.changed.clone(),
        changes,
        server,
    }))
}

/// One request of a change of links.
struct Step {
    method: Method,
    path: String,
    body: Value,
}

fn database_id(issue: &Value) -> Result<u64, WriteError> {
    whole(issue, "/id").ok_or_else(|| refuse("GitHub gave no number of the issue. Read it again."))
}

fn issue_number(hub: &Hub, url: &str) -> Result<u32, WriteError> {
    let page = format!("/{}/issues/", crate::connectors::provider::bare(&hub.connection.org)).to_lowercase();
    let id = url.to_lowercase().split_once(&page).and_then(|(_, id)| id.parse().ok());
    id.ok_or_else(|| refuse("the other issue is in another repository. Change this link on GitHub."))
}

/// The requests for the links. Everything is checked and read before the first change is sent.
fn steps(hub: &Hub, issue: &Value, id: u32, links: &[LinkEdit]) -> Result<Vec<Step>, WriteError> {
    let add = |parent: u32, child: u64| Step {
        method: Method::Post,
        path: hub.at(&format!("/issues/{parent}/sub_issues")),
        body: json!({"sub_issue_id": child, "replace_parent": true}),
    };
    let remove = |parent: u32, child: u64| Step {
        method: Method::Delete,
        path: hub.at(&format!("/issues/{parent}/sub_issue")),
        body: json!({"sub_issue_id": child}),
    };
    let mut out = Vec::new();
    for link in links {
        match link {
            LinkEdit::Parent(wanted) => {
                let old = parent_of(hub, id)?;
                let same = |p: &Value| number(p, "/number") == *wanted && issue_number(hub, &text(p, "/html_url")).is_ok();
                match (wanted, old) {
                    (Some(_), Some(old)) if same(&old) => {}
                    (Some(parent), _) => {
                        issue_of(hub, *parent)?;
                        out.push(add(*parent, database_id(issue)?));
                    }
                    (None, Some(old)) => out.push(remove(issue_number(hub, &text(&old, "/html_url"))?, database_id(issue)?)),
                    (None, None) => {}
                }
            }
            LinkEdit::Item { rel: ItemRel::Child, id: child } => out.push(add(id, database_id(&issue_of(hub, *child)?)?)),
            LinkEdit::Remove { rel, url } if rel == PARENT => out.push(remove(issue_number(hub, url)?, database_id(issue)?)),
            LinkEdit::Remove { rel, url } if rel == ItemRel::Child.name() => {
                out.push(remove(id, database_id(&issue_of(hub, issue_number(hub, url)?)?)?));
            }
            other => return Err(no_link(other)),
        }
    }
    Ok(out)
}

fn no_link(link: &LinkEdit) -> WriteError {
    refuse(match link {
        LinkEdit::PullRequest { .. } => "GitHub links an issue from the pull request. Open the pull request and link the issue there.",
        LinkEdit::Web { .. } => "an issue of GitHub has no list of web links. Write the address in the description or in a comment.",
        LinkEdit::File { .. } => "GitHub takes files only on its own page.",
        _ => "GitHub has only parent and child links between issues.",
    })
}

fn unread(hub: &Hub, operation: &'static str) -> WriteError {
    AdoError { unsure: true, ..hub.client.error(ErrorKind::Unexpected, operation, "saved, but the reply has no issue. Read it again") }
        .into()
}

/// The fields that GitHub saved in another way. Without the permission to write, it leaves out labels,
/// people and milestones and still says that all is well.
fn not_kept(item: &WorkItem, edits: &[FieldEdit], body: &Map<String, Value>) -> Vec<String> {
    let set = |all: Vec<&str>| {
        let mut all: Vec<String> = all.iter().map(|t| t.trim().to_lowercase()).filter(|t| !t.is_empty()).collect();
        all.sort();
        all
    };
    let check = |edit: &FieldEdit| {
        let shown = edit.shown();
        let (key, what, now, kept) = match edit.field.as_str() {
            field::STATE => ("state", "the state", &item.state, item.state == shown),
            field::ASSIGNEE => {
                let wanted = login(edit).ok().flatten().unwrap_or_default();
                let others = body.get("assignees").and_then(Value::as_array).is_some_and(|all| all.len() > 1);
                ("assignees", "the assignee", &item.assigned_to, others || item.assigned_to.eq_ignore_ascii_case(&wanted))
            }
            field::ITERATION => {
                let none = body.get("milestone").is_some_and(Value::is_null);
                (
                    "milestone",
                    "the milestone",
                    &item.iteration,
                    if none { item.iteration.is_empty() } else { item.iteration.eq_ignore_ascii_case(shown.trim()) },
                )
            }
            field::TAGS => ("labels", "the labels", &item.tags, set(shown.split(';').collect()) == set(item.tags.split(';').collect())),
            _ => return None,
        };
        let now = if now.is_empty() { "none" } else { now };
        (body.contains_key(key) && !kept)
            .then(|| format!("GitHub saved another value for {what}: {now}. The token may have no permission for it"))
    };
    edits.iter().filter_map(check).collect()
}

fn send(hub: &Hub, patch: &ItemPatch) -> Result<(WorkItem, Vec<String>), WriteError> {
    const SAVE: &str = "save issue";
    patch.check_shape()?;
    let issue = issue_of(hub, patch.id)?;
    if revision(&text(&issue, "/updated_at")) != patch.rev {
        return Err(stale(hub, &issue, &patch.edits));
    }
    let body = changes(hub, &patch.place, &issue, &patch.edits)?;
    let steps = steps(hub, &issue, patch.id, &patch.links)?;
    if body.is_empty() && steps.is_empty() {
        let item = work_item(hub, &issue).ok_or_else(|| unread(hub, SAVE))?;
        return Ok((item, vec!["the item already has these values".into()]));
    }
    let mut now = issue;
    let mut saved = false;
    if !body.is_empty() {
        let path = hub.at(&format!("/issues/{}", patch.id));
        now = match hub.full().write(Method::Patch, &path, Some(&Value::Object(body.clone())), SAVE) {
            Ok(now) => now,
            Err(error) if matches!(error.kind, ErrorKind::Rejected | ErrorKind::Conflict) => {
                return Err(match raw_issue(hub, patch.id) {
                    Ok(now) if revision(&text(&now, "/updated_at")) != patch.rev => stale(hub, &now, &patch.edits),
                    _ => error.into(),
                });
            }
            Err(error) => return Err(error.into()),
        };
        saved = true;
    }
    let linked = !steps.is_empty();
    for step in steps {
        if let Err(error) = hub.client.write(step.method, &step.path, Some(&step.body), "change sub-issues") {
            return Err(if saved { hub.half(error, "The first part of the change is saved.") } else { error.into() });
        }
        saved = true;
    }
    let mut item = work_item(hub, &now).ok_or_else(|| unread(hub, SAVE))?;
    let mut notes = not_kept(&item, &patch.edits, &body);
    if linked {
        // A new link gives the issue a new revision.
        match raw_issue(hub, patch.id).map(|issue| work_item(hub, &issue)) {
            Ok(Some(new)) => item = new,
            _ => notes.push("saved, but the issue could not be read again. Refresh before the next change".into()),
        }
    }
    Ok((item, notes))
}

pub(crate) fn update(web: &dyn Transport, found: &Import, patch: &ItemPatch) -> Result<Receipt, WriteError> {
    let (item, notes) = send(&pen(web, found, &patch.place, false)?, patch)?;
    Ok(Receipt::Item { item: Box::new(item), notes })
}

pub(crate) fn update_many(
    web: &dyn Transport,
    found: &Import,
    patches: &[ItemPatch],
    before: &[Row<WorkItem>],
) -> Result<Receipt, WriteError> {
    if patches.is_empty() {
        return Err(PlanError::NoChanges.into());
    }
    let holds = |pen: &Hub, place: &Project| pen.connection.org.eq_ignore_ascii_case(&place.org) && pen.is_me(&place.account);
    let mut pens: Vec<Hub> = Vec::new();
    for patch in patches {
        patch.check_shape()?;
        if !pens.iter().any(|p| holds(p, &patch.place)) {
            pens.push(pen(web, found, &patch.place, false)?);
        }
    }
    let pen = |patch: &ItemPatch| {
        let none = || WriteError::from(crate::data::write_dispatch::no_account(&patch.place));
        pens.iter().find(|p| holds(p, &patch.place)).ok_or_else(none)
    };
    let lost = |patch: &ItemPatch| {
        let hub = pen(patch)?;
        let issue = issue_of(hub, patch.id)?;
        let moved = revision(&text(&issue, "/updated_at")) != patch.rev;
        let done = moved && patch.links.is_empty() && changes(hub, &patch.place, &issue, &patch.edits)?.is_empty();
        Ok(if done { work_item(hub, &issue) } else { None })
    };
    each(patches, before, lost, |patch| send(pen(patch)?, patch).map(|r| r.0)).map(Receipt::Items)
}

/// The request for a new issue.
fn new_body(hub: &Hub, place: &Project, new: &NewItem) -> Result<Value, WriteError> {
    new.check()?;
    if let Some(link) = new.links.first() {
        return Err(no_link(link));
    }
    let mut words = markdown(&new.description, "the description")?;
    let mut body = json!({"title": new.title.trim()});
    for edit in new.edits.iter().filter(|e| e.value.is_some()) {
        match edit.field.as_str() {
            field::TITLE | field::DESCRIPTION | field::REPRO => {}
            field::STATE if edit.shown() == OPEN => {}
            field::STATE => return Err(refuse("a new issue of GitHub is always open.")),
            field::ASSIGNEE => body["assignees"] = json!(login(edit)?.into_iter().collect::<Vec<_>>()),
            field::ITERATION => {
                let milestone = milestone(hub, edit)?;
                if !milestone.is_null() {
                    body["milestone"] = milestone;
                }
            }
            field::TAGS => body["labels"] = json!(tags(edit)),
            field::CRITERIA => {
                let FieldValue::Html(html) = edit.value.clone().unwrap_or(FieldValue::Html(String::new())) else {
                    return Err(PlanError::BadValue(edit.field.clone()).into());
                };
                words.push_str(&format!("\n\n## Acceptance criteria\n\n{}", markdown(&html, "the acceptance criteria")?));
            }
            field::AREA if is_none(place, edit) => {}
            other => return Err(no_field(other)),
        }
    }
    body["body"] = json!(words);
    // Without issue types in the organization every kind becomes a plain issue.
    if !new.kind.eq_ignore_ascii_case(ISSUE)
        && let Some(kind) = issue_types(hub).into_iter().find(|k| k.eq_ignore_ascii_case(&new.kind))
    {
        body["type"] = json!(kind);
    }
    if let Some(parent) = new.parent {
        body["parent_issue_id"] = json!(database_id(&issue_of(hub, parent)?)?);
    }
    Ok(body)
}

pub(crate) fn create(
    web: &dyn Transport,
    found: &Import,
    place: &Project,
    items: &[NewItem],
    before: &[Row<WorkItem>],
) -> Result<Receipt, WriteError> {
    if items.is_empty() {
        return Err(PlanError::NoChanges.into());
    }
    let hub = &pen(web, found, place, false)?;
    // All of them are checked before the first one is sent.
    let bodies: Vec<Value> = items.iter().map(|new| new_body(hub, place, new)).collect::<Result<_, _>>()?;
    let made = RefCell::new(before.iter().filter_map(Row::done).map(|i| i.id).collect::<Vec<u32>>());
    let note = |item: WorkItem| {
        made.borrow_mut().push(item.id);
        item
    };
    let lost = |body: &Value| {
        let filter = format!("state=all&creator={}&since={}", segment(&hub.login), second(now() - DAY));
        let recent = issues(hub, &filter, "look for the new issue")?;
        let known = made.borrow().clone();
        let same = |issue: &&Value| {
            let new = crate::dates::millis(&text(issue, "/created_at")).is_some_and(|at| at >= now() - DAY);
            let words = |value: &Value| text(value, "/body").replace("\r\n", "\n").trim().to_owned();
            new && text(issue, "/title") == text(body, "/title")
                && words(issue) == words(body)
                && number(issue, "/number").is_some_and(|id| !known.contains(&id))
        };
        Ok(recent.iter().find(same).and_then(|issue| work_item(hub, issue)).map(note))
    };
    let send = |body: &Value| {
        let saved = hub.full().write(Method::Post, &hub.at("/issues"), Some(body), "create issue")?;
        work_item(hub, &saved).map(note).ok_or_else(|| unread(hub, "create issue"))
    };
    each(&bodies, before, lost, send).map(Receipt::Items)
}

pub(crate) fn comment(web: &dyn Transport, found: &Import, spot: &Spot, html: &str) -> Result<Receipt, WriteError> {
    check_text(html)?;
    let words = markdown(html, "the comment")?;
    let hub = pen(web, found, &spot.place, false)?;
    let path = hub.at(&format!("/issues/{}/comments", spot.id));
    let saved = hub.full().write(Method::Post, &path, Some(&json!({"body": words})), "add comment")?;
    Ok(Receipt::Comment(item_comment(&hub, &saved)))
}

/// A comment as it is now, with its whole number. It must be yours.
fn my_comment(hub: &Hub, spot: &Spot, id: u32) -> Result<(u64, Value, ItemComment), WriteError> {
    let count = number(&issue_of(hub, spot.id)?, "/comments").unwrap_or_default();
    let all = raw_comments(hub, spot.id, count)?;
    let mut same = all.iter().filter_map(|c| Some((whole(c, "/id").filter(|whole| fold(*whole) == id)?, c)));
    let (Some((whole, value)), None) = (same.next(), same.next()) else {
        return Err(refuse("the comment is not on the issue any more. Open it again."));
    };
    let old = item_comment(hub, value);
    if !old.mine {
        return Err(PlanError::NotYours.into());
    }
    Ok((whole, value.clone(), old))
}

pub(crate) fn edit_comment(
    web: &dyn Transport,
    found: &Import,
    spot: &Spot,
    (id, version): (u32, u32),
    html: &str,
) -> Result<Receipt, WriteError> {
    check_text(html)?;
    let words = markdown(html, "the comment")?;
    let hub = pen(web, found, &spot.place, false)?;
    let (whole, value, old) = my_comment(&hub, spot, id)?;
    if old.version != version {
        return Err(PlanError::Changed("comment").into());
    }
    if old.source.is_none() || edit_loses(&html_of(&value), html) {
        return Err(refuse("the comment holds Markdown that the editor cannot keep. Edit it on GitHub."));
    }
    let path = hub.at(&format!("/issues/comments/{whole}"));
    let saved = hub.full().write(Method::Patch, &path, Some(&json!({"body": words})), "edit comment")?;
    Ok(Receipt::Comment(item_comment(&hub, &saved)))
}

pub(crate) fn delete_comment(web: &dyn Transport, found: &Import, spot: &Spot, id: u32) -> Result<Receipt, WriteError> {
    let hub = pen(web, found, &spot.place, false)?;
    let (whole, ..) = my_comment(&hub, spot, id)?;
    hub.client.write(Method::Delete, &hub.at(&format!("/issues/comments/{whole}")), None, "delete comment")?;
    Ok(Receipt::Gone(id))
}
