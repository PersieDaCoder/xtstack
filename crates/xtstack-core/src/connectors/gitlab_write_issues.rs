//! Changes to issues of GitLab. Each one reads the issue again first and is sent once.

use std::cell::RefCell;
use std::collections::BTreeSet;

use serde_json::{Map, Value, json};

use crate::accounts::credentials::Import;
use crate::ado_http::client::{AdoError, ErrorKind, Method, Transport, segment};
use crate::ado_http::read_helpers::{list, number, text};
use crate::connectors::gitlab_client::{Desk, pen, person, seconds, short};
use crate::connectors::gitlab_issues::{
    CLOSED, KINDS, OPEN, assignee, fields, is_system, item_comment, last_actor, link_kind, link_type, note_id, raw_issue, raw_links,
    raw_notes, state_name, work_item,
};
use crate::connectors::gitlab_merge_requests::without_addresses;
use crate::connectors::gitlab_pickers::{SEVERITIES, raw_milestones, since_days};
use crate::connectors::gitlab_text::{no_commands, to_html, to_markdown};
use crate::data::write_dispatch::{Receipt, Row, each, no_account};
use crate::data::write_edits::{FieldEdit, FieldValue, ItemPatch, LinkEdit, NewItem, Spot, Upload, check_rich, check_text, field};
use crate::data::write_errors::{PlanError, ServerChange, Stale, WriteError};
use crate::dates::Day;
use crate::html::{edit_loses, to_text};
use crate::model::{FileRef, Person, Project, WorkItem};
use crate::work_items::write_item::check_file;

fn setup(reason: impl Into<String>) -> WriteError {
    WriteError::Setup(reason.into())
}

/// GitLab does not keep the old values, so only the edited fields are compared.
fn stale(pen: &Desk, value: &Value, edits: &[FieldEdit]) -> WriteError {
    let Some(server) = work_item(pen, value) else { return setup("the issue could not be read again.") };
    let now = fields(&server, value);
    let changes = edits.iter().map(|edit| ServerChange {
        field: edit.field.clone(),
        before: None,
        now: now.get(&edit.field).cloned().unwrap_or_default(),
        mine: Some(match &edit.value {
            Some(FieldValue::Html(html)) => html.clone(),
            _ => edit.shown(),
        }),
    });
    let nobody = || Person { name: "Another person".into(), ..Person::default() };
    WriteError::Stale(Box::new(Stale {
        changes: changes.collect(),
        assignee: assignee(pen, value).map(person),
        by: last_actor(pen, server.id).map_or_else(nobody, |a| a.0),
        when: server.changed.clone(),
        server,
    }))
}

fn rev(value: &Value) -> u32 {
    seconds(&text(value, "/updated_at"))
}

fn markdown(pen: &Desk, html: &str, before: &str) -> Result<String, WriteError> {
    to_markdown(html, before, &pen.page(), &|id| pen.username(id)).map(|text| no_commands(&text)).map_err(setup)
}

/// Shows an uploaded file in a text.
fn file_line(pen: &Desk, url: &str, name: &str) -> Result<String, WriteError> {
    if !url.starts_with(&format!("{}/uploads/", pen.page())) || url.contains([' ', ')', '<', '>']) {
        return Err(PlanError::BadLink(url.to_owned()).into());
    }
    let ending = name.rsplit('.').next().unwrap_or_default().to_lowercase();
    let picture = ["png", "jpg", "jpeg", "gif", "webp", "svg", "bmp"].contains(&ending.as_str());
    let name: String = name.chars().map(|c| if "[]()\\`<>".contains(c) || c.is_control() { '_' } else { c }).collect();
    Ok(without_addresses(pen, &format!("{}[{name}]({url})", if picture { "!" } else { "" })))
}

fn milestone(pen: &Desk, title: &str) -> Result<u64, WriteError> {
    if title.trim().is_empty() {
        return Ok(0);
    }
    let all = raw_milestones(pen)?;
    let mut same: Vec<&Value> = all.iter().filter(|m| text(m, "/title") == title).collect();
    same.sort_by_key(|m| text(m, "/state") != "active");
    let id = same.first().and_then(|m| m.get("id")).and_then(Value::as_u64);
    id.ok_or_else(|| setup(format!("the project has no milestone \"{title}\".")))
}

fn user_id(person: &Person) -> Result<u64, PlanError> {
    person.id.parse().map_err(|_| PlanError::UnknownPerson(person.name.clone()))
}

fn labels(value: &Value) -> BTreeSet<String> {
    list(value, "labels").iter().filter_map(Value::as_str).map(str::to_owned).collect()
}

fn tags(edit: &FieldEdit) -> Result<BTreeSet<String>, PlanError> {
    let bad = || PlanError::BadValue(edit.field.clone());
    let all: Vec<&str> = match &edit.value {
        None => Vec::new(),
        Some(FieldValue::Tags(tags)) => tags.iter().map(String::as_str).collect(),
        Some(FieldValue::Text(text)) => text.split(';').collect(),
        Some(_) => return Err(bad()),
    };
    let all: BTreeSet<String> = all.into_iter().map(|t| t.trim().to_owned()).filter(|t| !t.is_empty()).collect();
    // GitLab takes labels as one text with commas.
    if all.iter().any(|t| t.contains([',', ';'])) { Err(bad()) } else { Ok(all) }
}

fn day(edit: &FieldEdit) -> Result<Value, PlanError> {
    let text = match &edit.value {
        None => return Ok(json!("")),
        Some(FieldValue::Date(text) | FieldValue::Text(text)) => text,
        Some(_) => return Err(PlanError::BadValue(edit.field.clone())),
    };
    let day = Day::from_iso(text).ok_or_else(|| PlanError::BadValue(edit.field.clone()))?;
    Ok(json!(day.to_string()))
}

fn severity(edit: &FieldEdit) -> Result<Value, PlanError> {
    let wanted = edit.shown().to_lowercase();
    SEVERITIES.iter().find(|s| **s == wanted).map(|s| json!(s)).ok_or_else(|| PlanError::BadValue(edit.field.clone()))
}

/// Checks everything that needs no server.
fn check(patch: &ItemPatch) -> Result<(), WriteError> {
    if patch.edits.is_empty() && patch.links.is_empty() {
        return Err(PlanError::NoChanges.into());
    }
    patch.edits.iter().try_for_each(FieldEdit::check)?;
    if patch.edits.iter().any(|e| [field::TITLE, field::STATE].contains(&e.field.as_str()) && e.value.is_none()) {
        return Err(PlanError::EmptyTitle.into());
    }
    patch.links.iter().try_for_each(check_link)
}

fn check_link(link: &LinkEdit) -> Result<(), WriteError> {
    let no = |what: &str, instead: &str| Err(setup(format!("GitLab has no {what} in XTStack. {instead}")));
    match link {
        LinkEdit::Parent(_) => no("parents of an issue", "Change it on the page of GitLab."),
        LinkEdit::Item { rel, .. } if link_type(*rel).is_none() => no("link of this type", "Use Related, Predecessor or Successor."),
        LinkEdit::Web { .. } => no("web links", "Put the address in the description."),
        LinkEdit::PullRequest { .. } => no("links from an issue to a merge request", "Link the issue from the merge request."),
        LinkEdit::Item { .. } | LinkEdit::File { .. } | LinkEdit::Remove { .. } => Ok(()),
    }
}

/// What the edits change on the issue. Values that it already has are left out.
fn body(pen: &Desk, value: &Value, patch: &ItemPatch) -> Result<Map<String, Value>, WriteError> {
    let mut out = Map::new();
    let before = text(value, "/description");
    let mut words: Option<String> = None;
    for edit in &patch.edits {
        match edit.field.as_str() {
            field::TITLE => {
                let title = edit.shown().trim().to_owned();
                if title != text(value, "/title") {
                    out.insert("title".into(), json!(title));
                }
            }
            field::STATE => {
                let wanted = edit.shown();
                let event = match wanted.as_str() {
                    CLOSED => "close",
                    OPEN => "reopen",
                    _ => return Err(PlanError::BadValue(edit.field.clone()).into()),
                };
                if wanted != state_name(value) {
                    out.insert("state_event".into(), json!(event));
                }
            }
            field::ASSIGNEE => {
                let new = match &edit.value {
                    None => None,
                    Some(FieldValue::Person(person)) => Some(user_id(person)?),
                    Some(_) => return Err(PlanError::BadValue(edit.field.clone()).into()),
                };
                let id = |v: &Value| v.get("id").and_then(Value::as_u64);
                let shown = assignee(pen, value).and_then(id);
                if new == shown {
                    continue;
                }
                // The other assignees stay.
                let others = list(value, "assignees").iter().filter_map(id).filter(|id| Some(*id) != shown && Some(*id) != new);
                let all: Vec<u64> = new.into_iter().chain(others).collect();
                out.insert("assignee_ids".into(), if all.is_empty() { json!([0]) } else { json!(all) });
            }
            field::ITERATION => {
                let title = edit.shown();
                if title != text(value, "/milestone/title") {
                    out.insert("milestone_id".into(), json!(milestone(pen, &title)?));
                }
            }
            field::TAGS => {
                let (old, new) = (labels(value), tags(edit)?);
                if old.iter().any(|l| l.contains(';')) {
                    return Err(setup("a label of this issue holds a semicolon. Change the labels on the page of GitLab."));
                }
                let join = |a: &BTreeSet<String>, b: &BTreeSet<String>| a.difference(b).cloned().collect::<Vec<_>>().join(",");
                for (name, labels) in [("add_labels", join(&new, &old)), ("remove_labels", join(&old, &new))] {
                    if !labels.is_empty() {
                        out.insert(name.into(), json!(labels));
                    }
                }
            }
            field::DESCRIPTION => {
                check_rich(edit, &to_html(&before, &pen.page()), false)?;
                words = Some(match &edit.value {
                    Some(FieldValue::Html(html)) => markdown(pen, html, &before)?,
                    _ => String::new(),
                });
            }
            field::START | field::FINISH => {
                let name = if edit.field == field::START { "start_date" } else { "due_date" };
                let day = day(edit)?;
                if day != json!(text(value, &format!("/{name}"))) {
                    out.insert(name.into(), day);
                }
            }
            field::SEVERITY if text(value, "/issue_type") == "incident" => {
                let new = severity(edit)?;
                if new != json!(text(value, "/severity").to_lowercase()) {
                    out.insert("severity".into(), new);
                }
            }
            _ => return Err(PlanError::BadField(edit.field.clone()).into()),
        }
    }
    for link in &patch.links {
        if let LinkEdit::File { url, name } = link {
            let line = file_line(pen, url, name)?;
            let text = words.get_or_insert_with(|| before.clone());
            *text = [text.trim_end(), &line].into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join("\n\n");
        }
    }
    if let Some(words) = words.filter(|w| *w != before) {
        out.insert("description".into(), json!(words));
    }
    Ok(out)
}

fn kept(pen: &Desk, saved: &Value, edit: &FieldEdit) -> bool {
    let Some(item) = work_item(pen, saved) else { return false };
    let all = fields(&item, saved);
    let now = all.get(&edit.field).map(String::as_str).unwrap_or_default();
    match &edit.value {
        _ if edit.field == field::TAGS => tags(edit).is_ok_and(|tags| tags == labels(saved)),
        None => now.is_empty(),
        Some(FieldValue::Person(p)) => list(saved, "assignees").iter().any(|a| person(a).id == p.id),
        Some(FieldValue::Date(day)) => now.get(..10) == day.get(..10),
        Some(FieldValue::Html(html)) => to_text(html).split_whitespace().eq(to_text(now).split_whitespace()),
        Some(_) => now.trim().eq_ignore_ascii_case(edit.shown().trim()),
    }
}

fn not_kept(pen: &Desk, saved: &Value, edit: &FieldEdit) -> String {
    let now = work_item(pen, saved).and_then(|item| fields(&item, saved).remove(&edit.field)).unwrap_or_default();
    let now: String = to_text(&now).chars().take(80).collect();
    format!("GitLab saved another value for {}: {now}", edit.field)
}

/// The change of one link: the method, the path and the body. `None`: it is there already.
fn link_change(value: &Value, old: &[Value], id: u32, link: &LinkEdit) -> Result<Option<(Method, String, Option<Value>)>, WriteError> {
    match link {
        LinkEdit::Item { rel, id: target } => {
            let kind = link_type(*rel).unwrap_or("relates_to");
            let same = |l: &&Value| number(l, "/iid") == Some(*target) && l.get("project_id") == value.get("project_id");
            match old.iter().find(same) {
                Some(l) if link_kind(l).1 == *rel => return Ok(None),
                Some(_) => return Err(setup(format!("#{target} has a link of another type. Remove that one first."))),
                None => {}
            }
            let body = json!({"target_project_id": value.get("project_id"), "target_issue_iid": target, "link_type": kind});
            Ok(Some((Method::Post, format!("/issues/{id}/links"), Some(body))))
        }
        LinkEdit::Remove { rel, url } => {
            let same = |l: &&Value| link_kind(l).1.name() == rel && text(l, "/web_url").eq_ignore_ascii_case(url);
            let link = old.iter().find(same).and_then(|l| l.get("issue_link_id")).and_then(Value::as_u64);
            let link = link.ok_or_else(|| setup("the link is not on the issue any more. Open it again."))?;
            Ok(Some((Method::Delete, format!("/issues/{id}/links/{link}"), None)))
        }
        _ => Ok(None),
    }
}

fn saved_item(pen: &Desk, value: &Value) -> Result<WorkItem, WriteError> {
    work_item(pen, value).ok_or_else(|| {
        let error = pen.rest.error(ErrorKind::Unexpected, "save the issue", "saved, but the reply has no issue. Read it again");
        AdoError { unsure: true, ..error }.into()
    })
}

fn send(pen: &Desk, patch: &ItemPatch) -> Result<(WorkItem, Vec<String>), WriteError> {
    check(patch)?;
    let mut value = raw_issue(pen, patch.id)?;
    if rev(&value) != patch.rev {
        return Err(stale(pen, &value, &patch.edits));
    }
    let mut change = body(pen, &value, patch)?;
    let named = patch.links.iter().any(|l| matches!(l, LinkEdit::Item { .. } | LinkEdit::Remove { .. }));
    let old = if named { raw_links(pen, patch.id)? } else { Vec::new() };
    let mut links = Vec::new();
    for link in &patch.links {
        links.extend(link_change(&value, &old, patch.id, link)?);
    }
    if change.is_empty() && links.is_empty() {
        return Ok((saved_item(pen, &value)?, vec!["the item already has these values".into()]));
    }
    let mut notes = Vec::new();
    let mut wrote = false;
    if !change.is_empty() {
        let guarded = ["title", "description"].iter().any(|name| change.contains_key(*name));
        let first = ["state_event", "add_labels", "remove_labels"].iter().any(|name| change.contains_key(*name));
        if let Some(version) = value.get("lock_version").filter(|v| guarded && v.is_u64()) {
            change.insert("lock_version".into(), version.clone());
        }
        let path = pen.at(&format!("/issues/{}", patch.id));
        value = match pen.rest.write(Method::Put, &path, Some(&Value::Object(change)), "save the issue") {
            Ok(saved) => saved,
            Err(error) if error.status == Some(409) && first => {
                let hint = "the text changed at the same moment, so it was not saved. The state or the labels may be saved. Read it again";
                return Err(AdoError { hint: hint.into(), unsure: true, ..error }.into());
            }
            Err(error) if error.status == Some(409) => {
                return Err(raw_issue(pen, patch.id).map_or_else(|_| error.into(), |now| stale(pen, &now, &patch.edits)));
            }
            Err(error) => return Err(error.into()),
        };
        saved_item(pen, &value)?;
        wrote = true;
        notes.extend(patch.edits.iter().filter(|e| !kept(pen, &value, e)).map(|e| not_kept(pen, &value, e)));
    }
    let linked = !links.is_empty();
    for (method, path, body) in links {
        match pen.rest.write(method, &pen.at(&path), body.as_ref(), "change the links") {
            Ok(_) => wrote = true,
            // What is saved cannot be taken back, so the answer says which part is missing.
            Err(error) if wrote => notes.push(format!("A link was not changed: {error}")),
            Err(error) => return Err(error.into()),
        }
    }
    if linked && let Ok(now) = raw_issue(pen, patch.id) {
        value = now;
    }
    Ok((saved_item(pen, &value)?, notes))
}

pub(crate) fn update(pen: &Desk, patch: &ItemPatch) -> Result<Receipt, WriteError> {
    send(pen, patch).map(|(item, notes)| Receipt::Item { item: Box::new(item), notes })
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
    let holds = |p: &Desk, place: &Project| p.org().eq_ignore_ascii_case(&place.org) && p.me.username.eq_ignore_ascii_case(&place.account);
    let mut pens: Vec<Desk> = Vec::new();
    for patch in patches {
        check(patch)?;
        if !pens.iter().any(|p| holds(p, &patch.place)) {
            pens.push(pen(web, found, &patch.place, false)?);
        }
    }
    let pen = |patch: &ItemPatch| pens.iter().find(|p| holds(p, &patch.place)).ok_or_else(|| WriteError::from(no_account(&patch.place)));
    let lost = |patch: &ItemPatch| {
        let pen = pen(patch)?;
        let value = raw_issue(pen, patch.id)?;
        let done = rev(&value) != patch.rev && patch.links.is_empty() && patch.edits.iter().all(|e| kept(pen, &value, e));
        Ok(if done { work_item(pen, &value) } else { None })
    };
    each(patches, before, lost, |patch| send(pen(patch)?, patch).map(|r| r.0)).map(Receipt::Items)
}

fn new_body(pen: &Desk, new: &NewItem) -> Result<Value, WriteError> {
    let kind = KINDS.iter().find(|k| k.0.eq_ignore_ascii_case(new.kind.trim()));
    let kind = kind.ok_or_else(|| setup(format!("GitLab has no issue type {}.", new.kind)))?;
    let mut words = markdown(pen, &new.description, "")?;
    for link in &new.links {
        if let LinkEdit::File { url, name } = link {
            words = format!("{words}\n\n{}", file_line(pen, url, name)?);
        }
    }
    let mut out = json!({"title": new.title.trim(), "issue_type": kind.1, "description": words});
    for edit in new.edits.iter().filter(|e| e.value.is_some()) {
        match edit.field.as_str() {
            field::TITLE | field::DESCRIPTION => {}
            field::STATE if edit.shown() == OPEN => {}
            field::STATE => return Err(setup("a new issue is open. Close it after you create it.")),
            field::ASSIGNEE => {
                let Some(FieldValue::Person(person)) = &edit.value else { return Err(PlanError::BadValue(edit.field.clone()).into()) };
                out["assignee_id"] = json!(user_id(person)?);
            }
            field::ITERATION => match milestone(pen, &edit.shown())? {
                0 => {}
                id => out["milestone_id"] = json!(id),
            },
            field::TAGS => out["labels"] = json!(tags(edit)?.into_iter().collect::<Vec<_>>().join(",")),
            field::START => out["start_date"] = day(edit)?,
            field::FINISH => out["due_date"] = day(edit)?,
            field::SEVERITY if kind.1 == "incident" => out["severity"] = severity(edit)?,
            _ => return Err(PlanError::BadField(edit.field.clone()).into()),
        }
    }
    Ok(out)
}

fn check_new(new: &NewItem) -> Result<(), WriteError> {
    // The links of GitLab have rules of their own.
    NewItem { links: Vec::new(), ..new.clone() }.check()?;
    if new.parent.is_some() {
        check_link(&LinkEdit::Parent(new.parent))?;
    }
    if new.links.iter().any(|l| matches!(l, LinkEdit::Remove { .. })) {
        return Err(PlanError::BadLink("a new item has no links to change".into()).into());
    }
    new.links.iter().try_for_each(check_link)
}

pub(crate) fn create(pen: &Desk, items: &[NewItem], before: &[Row<WorkItem>]) -> Result<Receipt, WriteError> {
    if items.is_empty() {
        return Err(PlanError::NoChanges.into());
    }
    items.iter().try_for_each(check_new)?;
    // All of them are ready before the first one is sent.
    let mut work = Vec::new();
    for new in items {
        work.push((new, new_body(pen, new)?));
    }
    let made = RefCell::new(before.iter().filter_map(Row::done).map(|i| i.id).collect::<Vec<u32>>());
    let note = |item: WorkItem| {
        made.borrow_mut().push(item.id);
        item
    };
    let lost = |(new, body): &(&NewItem, Value)| {
        let known = made.borrow().clone();
        Ok(find_made(pen, new, body, &known)?.map(note))
    };
    each(&work, before, lost, |(new, body)| create_one(pen, new, body).map(note)).map(Receipt::Items)
}

fn create_one(pen: &Desk, new: &NewItem, body: &Value) -> Result<WorkItem, WriteError> {
    let saved = pen.rest.write(Method::Post, &pen.at("/issues"), Some(body), "create the issue")?;
    let item = saved_item(pen, &saved)?;
    for link in &new.links {
        let Some((method, path, body)) = link_change(&saved, &[], item.id, link)? else { continue };
        if let Err(error) = pen.rest.write(method, &pen.at(&path), body.as_ref(), "link the new issue") {
            // The issue is there. To send all of it again would make a second one.
            let hint = format!("#{} was created, but not its link ({}). Add the link on the issue", item.id, error.hint);
            return Err(AdoError { hint, unsure: true, ..error }.into());
        }
    }
    Ok(item)
}

/// An issue that you made a short time ago with the same title and type.
fn find_made(pen: &Desk, new: &NewItem, body: &Value, made: &[u32]) -> Result<Option<WorkItem>, WriteError> {
    let title = new.title.trim();
    let path = format!(
        "/issues?scope=all&state=all&author_id={}&created_after={}&in=title&search={}",
        pen.me.id,
        segment(&since_days(1)),
        segment(title)
    );
    let same = |v: &&Value| {
        text(v, "/title") == title
            && text(v, "/issue_type") == text(body, "/issue_type")
            && number(v, "/iid").is_some_and(|id| !made.contains(&id))
    };
    Ok(pen.list(&path, "look for the new issue")?.iter().find(same).and_then(|v| work_item(pen, v)))
}

pub(crate) fn comment(pen: &Desk, spot: &Spot, html: &str) -> Result<Receipt, WriteError> {
    check_text(html)?;
    let body = json!({ "body": markdown(pen, html, "")? });
    let path = pen.at(&format!("/issues/{}/notes", spot.id));
    let saved = pen.rest.write(Method::Post, &path, Some(&body), "add the comment")?;
    Ok(Receipt::Comment(item_comment(pen, &saved)))
}

/// Your comment, with its long number.
fn my_note(pen: &Desk, spot: &Spot, id: u32) -> Result<(Value, String), WriteError> {
    let notes = raw_notes(pen, spot.id)?;
    let mut same = notes.into_iter().filter(|n| !is_system(n) && short(note_id(n)) == id);
    let note = same.next().filter(|_| same.next().is_none());
    let note = note.ok_or_else(|| setup("the comment is not on the issue any more. Open it again."))?;
    if !pen.is_me(note.get("author")) {
        return Err(PlanError::NotYours.into());
    }
    let path = pen.at(&format!("/issues/{}/notes/{}", spot.id, note_id(&note)));
    Ok((note, path))
}

pub(crate) fn edit_comment(pen: &Desk, spot: &Spot, id: u32, version: u32, html: &str) -> Result<Receipt, WriteError> {
    check_text(html)?;
    let (note, path) = my_note(pen, spot, id)?;
    let old = item_comment(pen, &note);
    if old.version != version {
        return Err(PlanError::Changed("comment").into());
    }
    if edit_loses(&old.html, html) {
        return Err(PlanError::Lossy("the comment".into()).into());
    }
    let body = json!({ "body": markdown(pen, html, &text(&note, "/body"))? });
    let saved = pen.rest.write(Method::Put, &path, Some(&body), "edit the comment")?;
    Ok(Receipt::Comment(item_comment(pen, &saved)))
}

pub(crate) fn delete_comment(pen: &Desk, spot: &Spot, id: u32) -> Result<Receipt, WriteError> {
    let (_, path) = my_note(pen, spot, id)?;
    pen.rest.write(Method::Delete, &path, None, "delete the comment")?;
    Ok(Receipt::Gone(id))
}

pub(crate) fn upload(pen: &Desk, file: &Upload) -> Result<FileRef, WriteError> {
    check_file(file)?;
    let size = file.bytes.len() as u64;
    if let Some(url) = &file.url {
        return Ok(FileRef { url: url.clone(), name: file.name.clone(), size });
    }
    let saved = pen.rest.upload(&pen.at("/uploads"), &file.name, &file.bytes, "upload the file")?;
    let url = text(&saved, "/url");
    if !url.starts_with("/uploads/") {
        let error = pen.rest.error(ErrorKind::Unexpected, "upload the file", "the reply has no address of the file. Upload it again");
        return Err(AdoError { unsure: true, ..error }.into());
    }
    Ok(FileRef { url: format!("{}{url}", pen.page()), name: file.name.clone(), size })
}

pub(crate) fn attach(pen: &Desk, spot: &Spot, rev: u32, files: &[Upload]) -> Result<Receipt, WriteError> {
    if files.is_empty() {
        return Err(PlanError::NoChanges.into());
    }
    files.iter().try_for_each(check_file)?;
    let mut files = files.to_vec();
    for at in 0..files.len() {
        match upload(pen, &files[at]) {
            Ok(saved) => files[at].url = Some(saved.url),
            Err(cause) => return Err(WriteError::NotAttached { files, cause: Box::new(cause) }),
        }
    }
    let links = files.iter().filter_map(|f| Some(LinkEdit::File { url: f.url.clone()?, name: f.name.clone() })).collect();
    let patch = ItemPatch { place: spot.place.clone(), id: spot.id, rev, edits: Vec::new(), links };
    update(pen, &patch).map_err(|cause| WriteError::NotAttached { files, cause: Box::new(cause) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::write_edits::ItemRel;

    #[test]
    fn only_links_that_gitlab_has_pass() {
        assert!(check_link(&LinkEdit::Item { rel: ItemRel::Related, id: 4 }).is_ok());
        for link in [
            LinkEdit::Parent(Some(1)),
            LinkEdit::Item { rel: ItemRel::Child, id: 4 },
            LinkEdit::Web { url: "https://example.org".into(), comment: String::new() },
        ] {
            assert!(matches!(check_link(&link), Err(WriteError::Setup(_))), "{link:?}");
        }
    }
}
