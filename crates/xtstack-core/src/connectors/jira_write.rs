//! Changes in Jira. Each one reads the issue again first, and sends every request once.
//!
//! Jira has no single request for fields, state and sprint. The fields go first. When a later request
//! fails, the error says what is saved already, and counts as not certain, so nobody sends it all again.

use std::cell::RefCell;
use std::time::SystemTime;

use serde_json::{Value, json};

use crate::accounts::credentials::{Connection, Import};
use crate::ado_http::client::{AdoError, ErrorKind, Method, Transport, segment};
use crate::ado_http::read_helpers::{list, text};
use crate::connectors::connector::Connector;
use crate::connectors::jira::Jira;
use crate::connectors::jira_client::{Shape, Site, moment, plain_words, quoted, revision};
use crate::connectors::jira_fields::{named_fields, parent_of, work_item};
use crate::connectors::jira_form::{comment, raw_history};
use crate::connectors::jira_plan::{Before, Plan, Step, document, has, setup, step_to, takes_html};
use crate::connectors::provider::org_name;
use crate::data::write_dispatch::{REVIEW_LIFETIME, Receipt, Row, Write, each, no_account};
use crate::data::write_edits::{FieldEdit, FieldValue, ItemPatch, LinkEdit, NewItem, Spot, check_text, field};
use crate::data::write_errors::{PlanError, ServerChange, Stale, WriteError};
use crate::html::{can_write, to_text};
use crate::model::{Person, Project, WorkItem};

const NOTHING: &str = ". Nothing was written";
const LOOKED: usize = 50;

pub(crate) fn write(web: &dyn Transport, found: &Import, write: &Write, reviewed: SystemTime) -> Result<Receipt, WriteError> {
    if SystemTime::now().duration_since(reviewed).is_ok_and(|age| age > REVIEW_LIFETIME) {
        return Err(WriteError::Expired);
    }
    let pen = |place: &Project| pen(web, found, place);
    match write {
        Write::Update(patch) => {
            patch.check_shape()?;
            send(&pen(&patch.place)?, patch).map(|(item, notes)| Receipt::Item { item: Box::new(item), notes })
        }
        Write::UpdateMany { patches, before } => update_many(web, found, patches, before),
        Write::Create { place, items, before } => create(&pen(place)?, items, before),
        Write::Comment { spot, html } => add_comment(&pen(&spot.place)?, spot, html),
        Write::EditComment { spot, comment, version, html } => edit_comment(&pen(&spot.place)?, spot, *comment, *version, html),
        Write::DeleteComment { spot, comment } => {
            let site = pen(&spot.place)?;
            my_comment(&site, spot, *comment)?;
            site.client.write(Method::Delete, &comment_path(&site, spot, *comment), None, "delete comment")?;
            Ok(Receipt::Gone(*comment))
        }
        // The app promises that a deleted item can come back. In Jira it is gone for good.
        Write::Delete { .. } | Write::Restore(_) => {
            Err(setup("Jira has no Recycle Bin: a deleted issue cannot come back. Delete it in Jira if you are sure."))
        }
        Write::UploadFile { .. } | Write::AttachFiles { .. } => Err(setup(Jira.has_no("file upload"))),
        _ => Err(setup(Jira.has_no("pull requests"))),
    }
}

/// The site with the account of the place. No other account writes instead.
fn pen<'a>(web: &'a dyn Transport, found: &'a Import, place: &Project) -> Result<Site<'a>, WriteError> {
    if let Some(acting) = found.writer(&place.org, &place.project, false).filter(|a| !a.account.eq_ignore_ascii_case(&place.account)) {
        return Err(PlanError::WrongAccount { project: place.project.clone(), account: acting.account }.into());
    }
    let mine = |c: &&Connection| {
        c.org.eq_ignore_ascii_case(&place.org) && c.account.as_deref().is_some_and(|a| a.eq_ignore_ascii_case(&place.account))
    };
    let Some(connection) = found.connections.iter().find(mine) else {
        let error = AdoError {
            org: org_name(&place.org).into(),
            operation: "find the token",
            hint: "this account has no token for this project. Add it in Accounts. Nothing was written".into(),
            ..no_account(place)
        };
        return Err(error.into());
    };
    Ok(Site::open(web, connection)?)
}

fn unreadable(site: &Site, operation: &'static str, hint: &str) -> WriteError {
    site.client.error(ErrorKind::Unexpected, operation, hint).into()
}

fn read(site: &Site, shape: &Shape, id: u32) -> Result<(Value, WorkItem), WriteError> {
    let issue = site.issue(id)?;
    let item = work_item(site, shape, &issue).ok_or_else(|| unreadable(site, "read issue", "the reply has no issue"))?;
    Ok((issue, item))
}

/// Sends the steps in their order. `done` names what is saved already.
fn run(site: &Site, steps: &[Step], mut done: Vec<&'static str>) -> Result<(), WriteError> {
    for step in steps {
        if let Err(error) = site.client.write(step.method, &step.path, step.body.as_ref(), "save issue") {
            return Err(partly(error, &done, step.name));
        }
        if !done.contains(&step.name) {
            done.push(step.name);
        }
    }
    Ok(())
}

fn partly(error: AdoError, done: &[&str], failed: &str) -> WriteError {
    if done.is_empty() {
        return error.into();
    }
    let hint = error.hint.trim_end_matches(NOTHING);
    let hint = format!("Jira saved {}, but not {failed}: {hint}. Read the issue again", done.join(" and "));
    AdoError { hint, unsure: true, ..error }.into()
}

fn send(site: &Site, patch: &ItemPatch) -> Result<(WorkItem, Vec<String>), WriteError> {
    let shape = site.shape()?;
    let (issue, item) = read(site, &shape, patch.id)?;
    if item.rev != patch.rev {
        return Err(stale(site, &shape, &issue, item, patch.rev, &patch.edits));
    }
    let before = Before { fields: named_fields(&shape, &item, &issue), issue: &issue };
    let plan = Plan::new(site, &shape, &before, &patch.edits, &patch.links)?;
    if plan.is_empty() {
        return Ok((item, vec!["the issue already has these values".into()]));
    }
    let step = plan.state.as_ref().map(|state| step_to(site, &issue, state)).transpose()?;
    let key = text(&issue, "/key");
    let path = format!("/rest/api/3/issue/{}", segment(&key));
    let first = plan.body().map(|body| Step { name: "the fields", method: Method::Put, path, body: Some(body) });
    let steps: Vec<Step> = first.into_iter().chain(plan.rest(site, &key, step.as_deref())).collect();
    if let Err(error) = run(site, &steps, Vec::new()) {
        // Somebody can save between the read and the write.
        let refused = matches!(&error, WriteError::Ado(e) if !e.unsure && matches!(e.kind, ErrorKind::Rejected | ErrorKind::Conflict));
        return Err(match refused.then(|| read(site, &shape, patch.id)) {
            Some(Ok((now, item))) if item.rev != patch.rev => stale(site, &shape, &now, item, patch.rev, &patch.edits),
            _ => error,
        });
    }
    let (now, item) = reread(site, &shape, patch.id)?;
    let after = Before { fields: named_fields(&shape, &item, &now), issue: &now };
    let lost = patch.edits.iter().filter(|edit| !kept(site, &shape, &before, &after, edit));
    let note = |edit: &FieldEdit| {
        let shown: String = to_text(after.fields.get(&edit.field).map(String::as_str).unwrap_or_default()).chars().take(80).collect();
        format!("Jira saved another value for {}: {shown}", edit.field)
    };
    let notes = lost.map(note).collect();
    Ok((item, notes))
}

/// The issue after a change. The change is there, so an error here is not a refusal.
fn reread(site: &Site, shape: &Shape, id: u32) -> Result<(Value, WorkItem), WriteError> {
    read(site, shape, id).map_err(|error| match error {
        WriteError::Ado(error) => {
            let hint = format!("saved, but the issue could not be read after it: {}", error.hint);
            AdoError { hint, unsure: true, ..*error }.into()
        }
        other => other,
    })
}

/// The parts that the app keeps as they are have their originals in the text from before the change.
fn kept(site: &Site, shape: &Shape, before: &Before, after: &Before, edit: &FieldEdit) -> bool {
    match &edit.value {
        Some(FieldValue::Html(html)) => {
            let old = if edit.field == field::DESCRIPTION { "/fields/description".to_owned() } else { format!("/fields/{}", edit.field) };
            let doc = |issue: &Value| issue.pointer(&old).cloned().unwrap_or_default();
            document(html, &doc(before.issue)).is_ok_and(|new| {
                let now = doc(after.issue);
                new.is_null() && now.is_null() || crate::connectors::jira_text::same(&new, &now)
            })
        }
        _ => has(site, shape, after, edit),
    }
}

/// The names of the history, for the fields that the app can change.
const MOVED: [(&str, &str); 11] = [
    ("status", field::STATE),
    ("assignee", field::ASSIGNEE),
    ("summary", field::TITLE),
    ("Sprint", field::ITERATION),
    ("Component", field::AREA),
    ("labels", field::TAGS),
    ("priority", field::PRIORITY),
    ("timeestimate", field::REMAINING),
    ("timeoriginalestimate", field::ESTIMATE),
    ("duedate", field::FINISH),
    ("description", field::DESCRIPTION),
];

/// What somebody saved after the user opened the issue. The history tells it, because Jira keeps no old versions.
fn stale(site: &Site, shape: &Shape, issue: &Value, server: WorkItem, rev: u32, edits: &[FieldEdit]) -> WriteError {
    let when = |entry: &Value| moment(&text(entry, "/created"));
    let mut history = raw_history(site, server.id).unwrap_or_default();
    history.retain(|entry| revision(&text(entry, "/created")) > rev);
    history.sort_by_key(when);
    let now = named_fields(shape, &server, issue);
    let mine = |name: &str| {
        edits.iter().find(|e| e.field.eq_ignore_ascii_case(name)).map(|e| match &e.value {
            Some(FieldValue::Html(html)) => html.clone(),
            _ => e.shown(),
        })
    };
    let mut changes: Vec<ServerChange> = Vec::new();
    let mut add = |name: &str, before: Option<String>| {
        if !changes.iter().any(|c| c.field == name) {
            changes.push(ServerChange {
                field: name.to_owned(),
                before,
                now: now.get(name).cloned().unwrap_or_default(),
                mine: mine(name),
            });
        }
    };
    for change in history.iter().flat_map(|entry| list(entry, "items")) {
        let (named, id) = (text(change, "/field"), text(change, "/fieldId"));
        let old = text(change, "/fromString");
        match MOVED.iter().find(|m| m.0.eq_ignore_ascii_case(&named)).map(|m| m.1) {
            Some(name @ (field::REMAINING | field::ESTIMATE)) => {
                add(name, Some(text(change, "/from").parse::<f64>().map_or(String::new(), |s| (s / 3600.0).to_string())));
            }
            Some(name @ field::PRIORITY) => {
                let rank = shape.priorities.iter().position(|p| p.0 == text(change, "/from")).map(|at| (at + 1).to_string());
                add(name, Some(rank.unwrap_or(old)));
            }
            Some(name @ field::TAGS) => add(name, Some(old.split_whitespace().collect::<Vec<_>>().join("; "))),
            Some(name @ field::FINISH) => add(name, Some(text(change, "/from"))),
            Some(name) => add(name, Some(old)),
            None if shape.start.as_deref() == Some(id.as_str()) => add(field::START, Some(text(change, "/from"))),
            None if shape.customs.iter().any(|c| c.id == id) => add(&id, Some(old)),
            None => {}
        }
    }
    edits.iter().for_each(|edit| add(&edit.field, None));
    let by = history.last().and_then(|entry| entry.get("author")).map(crate::connectors::jira_fields::person);
    WriteError::Stale(Box::new(Stale {
        assignee: issue.pointer("/fields/assignee").filter(|a| a.is_object()).map(crate::connectors::jira_fields::person),
        // A comment is not in the history, but it does change the time of the issue.
        by: by.unwrap_or_else(|| Person { name: "Somebody".into(), ..Person::default() }),
        when: server.changed.clone(),
        server,
        changes,
    }))
}

fn update_many(web: &dyn Transport, found: &Import, patches: &[ItemPatch], before: &[Row<WorkItem>]) -> Result<Receipt, WriteError> {
    if patches.is_empty() {
        return Err(PlanError::NoChanges.into());
    }
    let mut sites: Vec<(&Project, Site)> = Vec::new();
    for patch in patches {
        patch.check_shape()?;
        if !sites.iter().any(|(place, _)| **place == patch.place) {
            sites.push((&patch.place, pen(web, found, &patch.place)?));
        }
    }
    let site = |patch: &ItemPatch| sites.iter().find(|(place, _)| **place == patch.place).map(|s| &s.1);
    let of = |patch: &ItemPatch| site(patch).ok_or_else(|| WriteError::from(no_account(&patch.place)));
    let lost = |patch: &ItemPatch| {
        let site = of(patch)?;
        let shape = site.shape()?;
        let (issue, item) = read(site, &shape, patch.id)?;
        let now = Before { fields: named_fields(&shape, &item, &issue), issue: &issue };
        let done = item.rev != patch.rev && patch.links.is_empty() && patch.edits.iter().all(|e| has(site, &shape, &now, e));
        Ok(done.then_some(item))
    };
    each(patches, before, lost, |patch| send(of(patch)?, patch).map(|r| r.0)).map(Receipt::Items)
}

fn check_new(shape: &Shape, new: &NewItem) -> Result<(), WriteError> {
    if !can_write(&new.description) {
        return Err(setup("the description holds formatting that Jira cannot save from XTStack."));
    }
    new.check()?;
    match new.edits.iter().find(|edit| !takes_html(shape, edit)) {
        Some(edit) => Err(PlanError::BadField(edit.field.clone()).into()),
        None => Ok(()),
    }
}

fn create(site: &Site, items: &[NewItem], before: &[Row<WorkItem>]) -> Result<Receipt, WriteError> {
    if items.is_empty() {
        return Err(PlanError::NoChanges.into());
    }
    let shape = site.shape()?;
    items.iter().try_for_each(|new| check_new(&shape, new))?;
    let made = RefCell::new(before.iter().filter_map(Row::done).map(|i| i.id).collect::<Vec<u32>>());
    let note = |item: WorkItem| {
        made.borrow_mut().push(item.id);
        item
    };
    let lost = |new: &NewItem| {
        let known = made.borrow().clone();
        Ok(find_made(site, &shape, new, &known)?.map(note))
    };
    each(items, before, lost, |new| create_one(site, &shape, new).map(note)).map(Receipt::Items)
}

fn create_one(site: &Site, shape: &Shape, new: &NewItem) -> Result<WorkItem, WriteError> {
    let kinds = site.kinds()?;
    let Some(kind) = kinds.iter().find(|k| k.name.eq_ignore_ascii_case(new.kind.trim())) else {
        let names: Vec<&str> = kinds.iter().map(|k| k.name.as_str()).collect();
        return Err(setup(format!("{} has no issue type {}. It has: {}.", site.key, new.kind, names.join(", "))));
    };
    let nothing = Before { issue: &Value::Null, fields: Default::default() };
    // The app gives the text of a bug as its steps. Jira has one description for all types.
    let edits: Vec<FieldEdit> =
        new.edits.iter().filter(|e| ![field::TITLE, field::DESCRIPTION].contains(&e.field.as_str())).cloned().collect();
    let parent = new.parent.map(|id| LinkEdit::Parent(Some(id)));
    let links: Vec<LinkEdit> = parent.into_iter().chain(new.links.iter().cloned()).collect();
    let mut plan = Plan::new(site, shape, &nothing, &edits, &links)?;
    plan.fields.insert("project".into(), json!({"key": site.key}));
    plan.fields.insert("issuetype".into(), json!({"id": kind.id}));
    plan.fields.insert("summary".into(), json!(new.title.trim()));
    plan.fields.insert("description".into(), document(&new.description, &Value::Null)?);

    let saved = site.client.write(Method::Post, "/rest/api/3/issue", plan.body().as_ref(), "create issue")?;
    let key = text(&saved, "/key");
    let Some(id) = key.rsplit_once('-').and_then(|(_, id)| id.parse::<u32>().ok()) else {
        let hint = "the reply has no issue. Look for it before you send it again";
        return Err(AdoError { unsure: true, ..site.client.error(ErrorKind::Unexpected, "create issue", hint) }.into());
    };
    let name = format!("{key} is made. ");
    let step = match &plan.state {
        Some(state) => {
            let (issue, item) = reread(site, shape, id)?;
            let there = item.state.eq_ignore_ascii_case(state);
            // Nothing after this point may look as if the issue is not there.
            (!there).then(|| step_to(site, &issue, state)).transpose().map_err(|error| {
                let hint = format!("{name}{}", error.to_string().replace("Nothing was written: ", "Its state is not changed: "));
                AdoError { unsure: true, ..site.client.error(ErrorKind::Rejected, "create issue", hint) }
            })?
        }
        None => None,
    };
    run(site, &plan.rest(site, &key, step.as_deref()), vec!["the new issue"])?;
    reread(site, shape, id).map(|(_, item)| item)
}

/// The issue of a create whose answer got lost.
fn find_made(site: &Site, shape: &Shape, new: &NewItem, made: &[u32]) -> Result<Option<WorkItem>, WriteError> {
    let title = plain_words(&new.title);
    let words = if title.is_empty() { String::new() } else { format!(" AND summary ~ {}", quoted(&title)) };
    let jql = format!("{} AND reporter = currentUser() AND created >= -1d{words} ORDER BY created DESC", site.in_project());
    let found = site.sure(site.search(&jql, &shape.fields(&[]), LOOKED, "look for the new issue")?)?;
    let same = |issue: &&Value| {
        parent_of(site, issue) == new.parent
            && text(issue, "/fields/summary") == new.title.trim()
            && text(issue, "/fields/issuetype/name").eq_ignore_ascii_case(new.kind.trim())
    };
    Ok(found.issues.iter().filter(same).filter_map(|issue| work_item(site, shape, issue)).find(|item| !made.contains(&item.id)))
}

fn comment_path(site: &Site, spot: &Spot, id: u32) -> String {
    format!("/rest/api/3/issue/{}/comment/{id}", segment(&site.issue_key(spot.id)))
}

fn check_comment(html: &str) -> Result<(), WriteError> {
    if !can_write(html) {
        return Err(setup("the comment holds formatting that Jira cannot save from XTStack."));
    }
    Ok(check_text(html)?)
}

fn add_comment(site: &Site, spot: &Spot, html: &str) -> Result<Receipt, WriteError> {
    check_comment(html)?;
    let body = json!({"body": document(html, &Value::Null)?});
    let path = format!("/rest/api/3/issue/{}/comment", segment(&site.issue_key(spot.id)));
    let saved = site.client.write(Method::Post, &path, Some(&body), "add comment")?;
    Ok(Receipt::Comment(comment(site, &saved)))
}

fn my_comment(site: &Site, spot: &Spot, id: u32) -> Result<Value, WriteError> {
    let value = site.client.get(&comment_path(site, spot, id), "read comment")?;
    if comment(site, &value).mine { Ok(value) } else { Err(PlanError::NotYours.into()) }
}

fn edit_comment(site: &Site, spot: &Spot, id: u32, version: u32, html: &str) -> Result<Receipt, WriteError> {
    check_comment(html)?;
    let value = my_comment(site, spot, id)?;
    if comment(site, &value).version != version {
        return Err(PlanError::Changed("comment").into());
    }
    let mut body = json!({"body": document(html, value.get("body").unwrap_or(&Value::Null))?});
    // Without this, a comment for one group would show to everybody. An answer has the group of its first comment.
    if let Some(group) = value.get("visibility").filter(|v| v.is_object() && value.get("parentId").is_none()) {
        body["visibility"] = group.clone();
    }
    let saved = site.client.write(Method::Put, &comment_path(site, spot, id), Some(&body), "edit comment")?;
    Ok(Receipt::Comment(comment(site, &saved)))
}
