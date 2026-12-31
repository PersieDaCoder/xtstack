use std::cell::RefCell;

use serde_json::{Value, json};

use crate::accounts::session::{BASE, Session};
use crate::ado_http::client::{AdoError, ErrorKind, Method, Payload, segment};
use crate::ado_http::read_helpers::{WORK, list, number, text};
use crate::data::write_dispatch::{Pens, Receipt, Row, each, no_account};
use crate::data::write_edits::{
    FILE_LIMIT, FieldEdit, FieldValue, ItemPatch, LinkEdit, NewItem, Spot, Upload, check_rich, check_text, field,
};
use crate::data::write_errors::{PlanError, ServerChange, Stale, WriteError};
use crate::html::{edit_loses, to_text};
use crate::model::{FileRef, ItemComment, Project, WorkItem};
use crate::work_items::read_item_form::{item_comment, person, plain, raw_item, stored_as_markdown};
use crate::work_items::read_item_lists::{batch, work_item};

const WRITE: &str = "Work Items (read & write)";

const NOISE: [&str; 14] = [
    "System.Rev",
    "System.ChangedDate",
    "System.ChangedBy",
    "System.AuthorizedDate",
    "System.AuthorizedAs",
    "System.RevisedDate",
    "System.Watermark",
    "System.PersonId",
    "System.CommentCount",
    "System.History",
    "System.AreaId",
    "System.IterationId",
    "System.NodeName",
    "System.Id",
];

fn item_url(org: &str, project: &str, id: u32) -> String {
    format!("{BASE}/{org}/{}/_apis/wit/workitems/{id}?api-version=7.1", segment(project))
}

fn link_url(org: &str, id: u32) -> String {
    format!("{BASE}/{org}/_apis/wit/workItems/{id}")
}

fn same_place(value: &Value, place: &Project, id: u32) -> Result<(), WriteError> {
    let now = text(value, "/fields/System.TeamProject");
    if now.eq_ignore_ascii_case(&place.project) {
        return Ok(());
    }
    Err(WriteError::Setup(format!("item {id} is in project {now}, not in {}. Open it again.", place.project)))
}

fn stale(pen: &Session, value: &Value, rev: u32, edits: &[FieldEdit]) -> WriteError {
    let id = number(value, "/id").unwrap_or_default();
    let url = format!("{BASE}/{}/_apis/wit/workItems/{id}/revisions/{rev}?api-version=7.1", pen.connection.org);
    let base = pen.client.get_json(&url, "read the revision you opened", WORK).ok();
    let empty = serde_json::Map::new();
    let fields = |v: &'_ Value| v.get("fields").and_then(Value::as_object).cloned().unwrap_or_default();
    let now = fields(value);
    let before = base.as_ref().map(fields);
    let mine = |name: &str| edits.iter().find(|e| e.field.eq_ignore_ascii_case(name));
    let mut names: Vec<&String> =
        now.keys().chain(before.as_ref().unwrap_or(&empty).keys()).chain(edits.iter().map(|e| &e.field)).collect();
    names.sort();
    names.dedup();
    let changes = names
        .into_iter()
        .filter(|n| !NOISE.contains(&n.as_str()))
        .filter_map(|name| {
            let show = |fields: &serde_json::Map<String, Value>| fields.get(name).map(plain).unwrap_or_default();
            let (old, new) = (before.as_ref().map(show), show(&now));
            let edit = mine(name);
            let moved = old.as_ref().is_some_and(|old| *old != new);
            (moved || edit.is_some()).then(|| ServerChange {
                field: name.clone(),
                before: old,
                now: new,
                mine: edit.map(|e| match &e.value {
                    Some(FieldValue::Html(html)) => html.clone(),
                    _ => e.shown(),
                }),
            })
        })
        .collect();
    let Some(server) = work_item(pen, value) else {
        return WriteError::Setup("the item could not be read again".into());
    };
    WriteError::Stale(Box::new(Stale {
        server,
        assignee: value.pointer("/fields/System.AssignedTo").filter(|a| a.is_object()).map(person),
        by: value.pointer("/fields/System.ChangedBy").map(person).unwrap_or_default(),
        when: text(value, "/fields/System.ChangedDate"),
        changes,
    }))
}

fn same_link(a: &str, b: &str) -> bool {
    let plain = |url: &str| url.to_lowercase().replace("%2f", "/");
    plain(a) == plain(b)
}

fn relation(org: &str, link: &LinkEdit) -> Option<Value> {
    Some(match link {
        LinkEdit::Parent(id) => json!({"rel": "System.LinkTypes.Hierarchy-Reverse", "url": link_url(org, (*id)?)}),
        LinkEdit::Item { rel, id } => json!({"rel": rel.name(), "url": link_url(org, *id)}),
        LinkEdit::Web { url, comment } => json!({"rel": "Hyperlink", "url": url, "attributes": {"comment": comment}}),
        LinkEdit::File { url, name } => json!({"rel": "AttachedFile", "url": url, "attributes": {"name": name}}),
        LinkEdit::PullRequest { project_id, repo_id, id } => json!({
            "rel": "ArtifactLink",
            "url": format!("vstfs:///Git/PullRequestId/{project_id}%2F{repo_id}%2F{id}"),
            "attributes": {"name": "Pull Request"}
        }),
        LinkEdit::Remove { .. } => return None,
    })
}

fn link_ops(org: &str, value: &Value, links: &[LinkEdit]) -> Result<Vec<Value>, WriteError> {
    let old = list(value, "relations");
    let mut gone: Vec<usize> = Vec::new();
    let mut added: Vec<Value> = Vec::new();
    for link in links {
        let new = relation(org, link);
        let same = |r: &Value, new: &Value| text(r, "/rel") == text(new, "/rel") && linked(&text(r, "/url"), &text(new, "/url"));
        let there = new.as_ref().is_some_and(|new| old.iter().any(|r| same(r, new)));
        match link {
            LinkEdit::Parent(_) if there => continue,
            LinkEdit::Parent(_) => gone
                .extend(old.iter().enumerate().filter(|(_, r)| text(r, "/rel") == "System.LinkTypes.Hierarchy-Reverse").map(|(at, _)| at)),
            LinkEdit::Remove { rel, url } => {
                let at = old.iter().position(|r| text(r, "/rel") == *rel && same_link(&text(r, "/url"), url));
                gone.push(at.ok_or_else(|| WriteError::Setup("the link is not on the item any more. Open it again.".into()))?);
            }
            _ => {}
        }
        added.extend(new.filter(|_| !there).map(|new| json!({"op": "add", "path": "/relations/-", "value": new})));
    }
    gone.sort_unstable();
    gone.dedup();
    let removed = gone.iter().rev().map(|at| json!({"op": "remove", "path": format!("/relations/{at}")}));
    Ok(removed.chain(added).collect())
}

fn linked(a: &str, b: &str) -> bool {
    let id = |url: &str| url.to_lowercase().rsplit_once("/_apis/wit/workitems/").map(|(_, id)| id.to_string());
    match (id(a), id(b)) {
        (Some(a), Some(b)) => a == b,
        _ => same_link(a, b),
    }
}

fn send(pen: &Session, patch: &ItemPatch) -> Result<(WorkItem, Vec<String>), WriteError> {
    patch.check_shape()?;
    let value = raw_item(pen, patch.id)?;
    same_place(&value, &patch.place, patch.id)?;
    if number(&value, "/rev") != Some(patch.rev) {
        return Err(stale(pen, &value, patch.rev, &patch.edits));
    }
    let markdown = stored_as_markdown(&value);
    let rich = value.get("multilineFieldsFormat").and_then(Value::as_object);
    let old = |name: &str| value.get("fields").and_then(|f| f.get(name)).filter(|v| !v.is_null());
    let mut ops = vec![json!({"op": "test", "path": "/rev", "value": patch.rev})];
    for edit in &patch.edits {
        let before = old(&edit.field);
        check_rich(edit, &before.map(plain).unwrap_or_default(), markdown.contains(&edit.field))?;
        if matches!(edit.value, Some(FieldValue::Text(_))) && rich.is_some_and(|r| r.contains_key(&edit.field)) {
            return Err(PlanError::Lossy(edit.field.clone()).into());
        }
        let path = format!("/fields/{}", edit.field);
        match (edit.json()?, before) {
            (Some(new), Some(_)) if edit.field == field::TAGS => ops.push(json!({"op": "replace", "path": path, "value": new})),
            (Some(new), _) => ops.push(json!({"op": "add", "path": path, "value": new})),
            (None, Some(_)) => ops.push(json!({"op": "remove", "path": path})),
            (None, None) => {}
        }
    }
    ops.extend(link_ops(&pen.connection.org, &value, &patch.links)?);
    let read = |value: &Value| {
        let failed =
            || pen.client.error(ErrorKind::Unexpected, "save work item", "saved, but the reply has no work item. Read it again".into());
        work_item(pen, value).ok_or_else(|| WriteError::from(AdoError { unsure: true, ..failed() }))
    };
    if ops.len() == 1 {
        return Ok((read(&value)?, vec!["the item already has these values".into()]));
    }
    let url = item_url(&pen.connection.org, &patch.place.project, patch.id);
    let saved = match pen.client.write(Method::Patch, &url, Payload::Patch(Value::Array(ops)), "save work item", WRITE) {
        Ok(saved) => saved,
        Err(error) if matches!(error.kind, ErrorKind::Rejected | ErrorKind::Conflict) => {
            return Err(match raw_item(pen, patch.id) {
                Ok(now) if number(&now, "/rev") != Some(patch.rev) => stale(pen, &now, patch.rev, &patch.edits),
                _ => error.into(),
            });
        }
        Err(error) => return Err(error.into()),
    };
    let item = read(&saved)?;
    Ok((item, patch.edits.iter().filter(|e| !kept(&saved, e)).map(|e| not_kept(&saved, e)).collect()))
}

fn not_kept(saved: &Value, edit: &FieldEdit) -> String {
    let now = saved.get("fields").and_then(|f| f.get(&edit.field)).map(plain).unwrap_or_default();
    let now: String = to_text(&now).chars().take(80).collect();
    format!("Azure DevOps saved another value for {}: {now}", edit.field)
}

fn kept(saved: &Value, edit: &FieldEdit) -> bool {
    let now = saved.get("fields").and_then(|f| f.get(&edit.field));
    let shown = now.map(plain).unwrap_or_default();
    match &edit.value {
        None => shown.is_empty(),
        Some(FieldValue::Person(p)) => now.is_some_and(|n| n.is_string() || person(n).unique.eq_ignore_ascii_case(&p.unique)),
        Some(FieldValue::Date(day)) => shown.get(..10) == day.get(..10),
        Some(FieldValue::Html(html)) => to_text(html).trim() == to_text(&shown).trim(),
        Some(FieldValue::Tags(tags)) => {
            let set = |all: Vec<&str>| {
                all.iter().map(|t| t.trim().to_lowercase()).filter(|t| !t.is_empty()).collect::<std::collections::BTreeSet<_>>()
            };
            set(tags.iter().map(String::as_str).collect()) == set(shown.split(';').collect())
        }
        Some(_) => shown == edit.shown(),
    }
}

pub(crate) fn update(pen: &Session, patch: &ItemPatch) -> Result<Receipt, WriteError> {
    send(pen, patch).map(|(item, notes)| Receipt::Item { item: Box::new(item), notes })
}

pub(crate) fn update_many(desk: &Pens, patches: &[ItemPatch], before: &[Row<WorkItem>]) -> Result<Receipt, WriteError> {
    if patches.is_empty() {
        return Err(PlanError::NoChanges.into());
    }
    let mut pens: Vec<Session> = Vec::new();
    for patch in patches {
        patch.check_shape()?;
        desk.allowed(&patch.place, false)?;
        if !pens.iter().any(|p| holds(p, &patch.place)) {
            pens.push(desk.pen(&patch.place, false)?);
        }
    }
    let pen = |patch: &ItemPatch| pens.iter().find(|p| holds(p, &patch.place)).ok_or_else(|| WriteError::from(no_account(&patch.place)));
    let lost = |patch: &ItemPatch| {
        let value = raw_item(pen(patch)?, patch.id)?;
        let done = number(&value, "/rev") != Some(patch.rev) && patch.links.is_empty() && patch.edits.iter().all(|e| kept(&value, e));
        Ok(if done { work_item(pen(patch)?, &value) } else { None })
    };
    each(patches, before, lost, |patch| send(pen(patch)?, patch).map(|r| r.0)).map(Receipt::Items)
}

fn holds(pen: &Session, place: &Project) -> bool {
    pen.connection.org.eq_ignore_ascii_case(&place.org) && pen.identity.sign_in_name.eq_ignore_ascii_case(&place.account)
}

pub(crate) fn create(pen: &Session, place: &Project, items: &[NewItem], before: &[Row<WorkItem>]) -> Result<Receipt, WriteError> {
    if items.is_empty() {
        return Err(PlanError::NoChanges.into());
    }
    items.iter().try_for_each(NewItem::check)?;
    let made = RefCell::new(before.iter().filter_map(Row::done).map(|i| i.id).collect::<Vec<u32>>());
    let note = |item: WorkItem| {
        made.borrow_mut().push(item.id);
        item
    };
    let lost = |new: &NewItem| {
        let known = made.borrow().clone();
        Ok(find_made(pen, place, new, &known)?.map(note))
    };
    each(items, before, lost, |new| create_one(pen, place, new).map(note)).map(Receipt::Items)
}

fn create_one(pen: &Session, place: &Project, new: &NewItem) -> Result<WorkItem, WriteError> {
    let org = &pen.connection.org;
    let url = format!("{BASE}/{org}/{}/_apis/wit/workitems/${}?api-version=7.1", segment(&place.project), segment(&new.kind));
    let field = |name: &str, value: Value| json!({"op": "add", "path": format!("/fields/{name}"), "value": value});
    let mut ops = vec![field(field::TITLE, json!(new.title.trim())), field(new.body_field(), json!(new.description))];
    for edit in new.edits.iter().filter(|e| ![field::TITLE, new.body_field()].contains(&e.field.as_str())) {
        ops.extend(edit.json()?.map(|value| field(&edit.field, value)));
    }
    let parent = new.parent.map(|id| LinkEdit::Parent(Some(id)));
    let links = parent.iter().chain(&new.links).filter_map(|link| relation(org, link));
    ops.extend(links.map(|value| json!({"op": "add", "path": "/relations/-", "value": value})));
    let saved = pen.client.write(Method::Post, &url, Payload::Patch(Value::Array(ops)), "create work item", WRITE)?;
    work_item(pen, &saved).ok_or_else(|| {
        let error = pen.client.error(
            ErrorKind::Unexpected,
            "create work item",
            "the reply has no work item. Look for it before you send it again".into(),
        );
        AdoError { unsure: true, ..error }.into()
    })
}

fn find_made(pen: &Session, place: &Project, new: &NewItem, made: &[u32]) -> Result<Option<WorkItem>, WriteError> {
    let quoted = |text: &str| text.replace('\'', "''");
    let query = format!(
        "SELECT [System.Id] FROM WorkItems WHERE [System.TeamProject] = @project AND [System.WorkItemType] = '{}' AND [System.Title] = '{}' \
         AND [System.CreatedBy] = @Me AND [System.CreatedDate] >= @Today - 1 ORDER BY [System.Id] DESC",
        quoted(&new.kind),
        quoted(new.title.trim())
    );
    let url = format!("{BASE}/{}/{}/_apis/wit/wiql?$top=20&api-version=7.1", pen.connection.org, segment(&place.project));
    let reply = pen.client.post_read(&url, &json!({ "query": query }), "look for the new item", WORK)?;
    let ids: Vec<u64> =
        list(&reply, "workItems").iter().filter_map(|w| number(w, "/id")).filter(|id| !made.contains(id)).map(u64::from).collect();
    if ids.is_empty() {
        return Ok(None);
    }
    let fields = [
        "System.WorkItemType",
        "System.Title",
        "System.State",
        "System.TeamProject",
        "System.AssignedTo",
        "System.AreaPath",
        "System.IterationPath",
        "System.Tags",
        "System.Parent",
        "System.CreatedDate",
        "System.ChangedDate",
    ];
    let values = batch(pen, &ids, &fields, "look for the new item")?;
    let same = |v: &&Value| v.get("fields").and_then(|f| f.get("System.Parent")).and_then(Value::as_u64) == new.parent.map(u64::from);
    Ok(values.iter().find(same).and_then(|v| work_item(pen, v)))
}

pub(crate) fn delete(pen: &Session, spot: &Spot, rev: u32, typed: u32) -> Result<Receipt, WriteError> {
    if typed != spot.id {
        return Err(PlanError::WrongId.into());
    }
    let value = raw_item(pen, spot.id)?;
    same_place(&value, &spot.place, spot.id)?;
    if number(&value, "/rev") != Some(rev) {
        return Err(stale(pen, &value, rev, &[]));
    }
    let url = item_url(&pen.connection.org, &spot.place.project, spot.id);
    pen.client.write(Method::Delete, &url, Payload::Nothing, "delete work item to the Recycle Bin", WRITE)?;
    Ok(Receipt::Gone(spot.id))
}

pub(crate) fn restore(pen: &Session, spot: &Spot) -> Result<Receipt, WriteError> {
    let url = format!("{BASE}/{}/{}/_apis/wit/recyclebin/{}?api-version=7.1", pen.connection.org, segment(&spot.place.project), spot.id);
    pen.client.write(Method::Patch, &url, Payload::Json(json!({"isDeleted": false})), "restore work item", WRITE)?;
    Ok(Receipt::Restored(spot.id))
}

fn comment_url(pen: &Session, spot: &Spot, comment: Option<u32>) -> String {
    let comment = comment.map(|id| format!("/{id}")).unwrap_or_default();
    format!(
        "{BASE}/{}/{}/_apis/wit/workItems/{}/comments{comment}?api-version=7.1-preview.4",
        pen.connection.org,
        segment(&spot.place.project),
        spot.id
    )
}

pub(crate) fn comment(pen: &Session, spot: &Spot, html: &str) -> Result<Receipt, WriteError> {
    check_text(html)?;
    let saved =
        pen.client.write(Method::Post, &comment_url(pen, spot, None), Payload::Json(json!({ "text": html })), "add comment", WRITE)?;
    Ok(Receipt::Comment(item_comment(&saved, &pen.identity.id, &pen.connection.org, &spot.place.project)))
}

fn my_comment(pen: &Session, spot: &Spot, id: u32) -> Result<(Value, ItemComment), WriteError> {
    let value = pen.client.get_json(&comment_url(pen, spot, Some(id)), "read comment", WORK)?;
    let old = item_comment(&value, &pen.identity.id, &pen.connection.org, &spot.place.project);
    if !old.mine {
        return Err(PlanError::NotYours.into());
    }
    Ok((value, old))
}

pub(crate) fn edit_comment(pen: &Session, spot: &Spot, id: u32, version: u32, html: &str) -> Result<Receipt, WriteError> {
    check_text(html)?;
    let (value, old) = my_comment(pen, spot, id)?;
    if old.version != version {
        return Err(PlanError::Changed("comment").into());
    }
    if text(&value, "/format").eq_ignore_ascii_case("markdown") {
        return Err(PlanError::Markdown("the comment".into()).into());
    }
    if edit_loses(&text(&value, "/text"), html) {
        return Err(PlanError::Lossy("the comment".into()).into());
    }
    let saved = pen.client.write(
        Method::Patch,
        &comment_url(pen, spot, Some(id)),
        Payload::Json(json!({ "text": html })),
        "edit comment",
        WRITE,
    )?;
    Ok(Receipt::Comment(item_comment(&saved, &pen.identity.id, &pen.connection.org, &spot.place.project)))
}

pub(crate) fn delete_comment(pen: &Session, spot: &Spot, id: u32) -> Result<Receipt, WriteError> {
    my_comment(pen, spot, id)?;
    pen.client.write(Method::Delete, &comment_url(pen, spot, Some(id)), Payload::Nothing, "delete comment", WRITE)?;
    Ok(Receipt::Gone(id))
}

pub(crate) fn check_file(file: &Upload) -> Result<(), PlanError> {
    if file.name.trim().is_empty() || file.name.contains(['/', '\\']) {
        return Err(PlanError::BadValue("the file name".into()));
    }
    if file.bytes.len() > FILE_LIMIT {
        return Err(PlanError::TooLarge(file.name.clone()));
    }
    Ok(())
}

pub(crate) fn upload(pen: &Session, place: &Project, file: &Upload) -> Result<FileRef, WriteError> {
    check_file(file)?;
    let size = file.bytes.len() as u64;
    if let Some(url) = &file.url {
        return Ok(FileRef { url: url.clone(), name: file.name.clone(), size });
    }
    let url = format!(
        "{BASE}/{}/{}/_apis/wit/attachments?fileName={}&api-version=7.1",
        pen.connection.org,
        segment(&place.project),
        segment(&file.name)
    );
    let saved = pen.client.write(Method::Post, &url, Payload::Bytes(file.bytes.to_vec()), "upload attachment", WRITE)?;
    Ok(FileRef { url: text(&saved, "/url"), name: file.name.clone(), size })
}

pub(crate) fn attach(pen: &Session, spot: &Spot, rev: u32, files: &[Upload]) -> Result<Receipt, WriteError> {
    if files.is_empty() {
        return Err(PlanError::NoChanges.into());
    }
    files.iter().try_for_each(check_file)?;
    let mut files = files.to_vec();
    for at in 0..files.len() {
        match upload(pen, &spot.place, &files[at]) {
            Ok(saved) => files[at].url = Some(saved.url),
            Err(cause) => return Err(WriteError::NotAttached { files, cause: Box::new(cause) }),
        }
    }
    let links = files.iter().filter_map(|f| Some(LinkEdit::File { url: f.url.clone()?, name: f.name.clone() })).collect();
    let patch = ItemPatch { place: spot.place.clone(), id: spot.id, rev, edits: Vec::new(), links };
    update(pen, &patch).map_err(|cause| WriteError::NotAttached { files, cause: Box::new(cause) })
}

pub(crate) fn relink(pen: &Session, spot: &Spot, link: &LinkEdit, add: bool) -> Result<u32, WriteError> {
    let value = raw_item(pen, spot.id)?;
    let Some(new) = relation(&pen.connection.org, link) else { return Err(PlanError::NoChanges.into()) };
    let (rel, url) = (text(&new, "/rel"), text(&new, "/url"));
    let old = list(&value, "relations").iter().find(|r| text(r, "/rel") == rel && same_link(&text(r, "/url"), &url));
    let link = match (old, add) {
        (Some(_), true) | (None, false) => return Ok(spot.id),
        (None, true) => link.clone(),
        (Some(old), false) => LinkEdit::Remove { rel, url: text(old, "/url") },
    };
    let rev = number(&value, "/rev").unwrap_or_default();
    let patch = ItemPatch { place: spot.place.clone(), id: spot.id, rev, edits: Vec::new(), links: vec![link] };
    send(pen, &patch).map(|_| spot.id)
}
