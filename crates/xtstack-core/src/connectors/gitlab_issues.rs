//! Issues of GitLab as work items: the lists, one issue with its comments and history, and the form.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::ado_http::client::{AdoError, ErrorKind};
use crate::ado_http::read_helpers::{is_expected, list, number, par_map, text};
use crate::connectors::gitlab_client::{Desk, day, person, seconds, short};
use crate::connectors::gitlab_text::to_html;
use crate::connectors::provider::host_and_path;
use crate::data::write_edits::{ItemRel, field};
use crate::html::{can_write, to_text};
use crate::model::{
    Comment, FieldChange, FileRef, HistoryEntry, Hours, ItemComment, ItemDetail, ItemForm, ItemLink, ItemRef, LinkTarget, Person, Relation,
    WorkItem,
};

pub(crate) const OPEN: &str = "Open";
pub(crate) const CLOSED: &str = "Closed";
const HISTORY: usize = 200;

/// The types of GitLab, by the name that XTStack shows.
pub(crate) const KINDS: [(&str, &str); 4] = [("Issue", "issue"), ("Task", "task"), ("Incident", "incident"), ("Test case", "test_case")];

pub(crate) fn category(state: &str) -> &'static str {
    if state == CLOSED { "Completed" } else { "InProgress" }
}

pub(crate) fn state_name(value: &Value) -> &'static str {
    if text(value, "/state") == "closed" { CLOSED } else { OPEN }
}

/// The place of an issue or merge request, which can be another project than the one that was asked.
pub(crate) fn org_of(desk: &Desk, value: &Value) -> String {
    let full = text(value, "/references/full");
    match full.rsplit_once(['#', '!']) {
        Some((path, _)) if !path.is_empty() && !host_and_path(desk.org()).1.eq_ignore_ascii_case(path) => {
            format!("gitlab:{}/{path}", host_and_path(desk.org()).0)
        }
        _ => desk.org().to_owned(),
    }
}

/// The person that a work item shows. You come first when an issue has more people.
pub(crate) fn assignee<'v>(desk: &Desk, value: &'v Value) -> Option<&'v Value> {
    let all = list(value, "assignees");
    all.iter().find(|a| desk.is_me(Some(a))).or_else(|| all.first())
}

fn hours(value: &Value, path: &str) -> Option<f64> {
    value.pointer(path).and_then(Value::as_f64).map(|seconds| seconds / 3600.0)
}

pub(crate) fn work_item(desk: &Desk, value: &Value) -> Option<WorkItem> {
    let org = org_of(desk, value);
    let project = if org == desk.org() { desk.project().to_owned() } else { org.rsplit('/').next().unwrap_or_default().to_owned() };
    let key = text(value, "/issue_type");
    let kind = KINDS.iter().find(|k| k.1 == key).map_or("Issue", |k| k.0);
    let labels: Vec<&str> = list(value, "labels").iter().filter_map(Value::as_str).collect();
    let estimate = hours(value, "/time_stats/time_estimate").filter(|h| *h > 0.0);
    let spent = hours(value, "/time_stats/total_time_spent").unwrap_or_default();
    let changed = text(value, "/updated_at");
    let base = format!("https://{}/{}", host_and_path(&org).0, host_and_path(&org).1);
    Some(WorkItem {
        project,
        account: desk.me.username.clone(),
        id: number(value, "/iid")?,
        rev: seconds(&changed),
        kind: kind.to_owned(),
        title: text(value, "/title"),
        state: state_name(value).to_owned(),
        assigned_to: assignee(desk, value).map(|a| text(a, "/name")).unwrap_or_default(),
        iteration: text(value, "/milestone/title"),
        area: String::new(),
        tags: labels.join("; "),
        priority: None,
        created: text(value, "/created_at"),
        changed,
        description_html: to_html(&text(value, "/description"), &base),
        acceptance_html: String::new(),
        remaining_work: estimate.and_then(|h| Hours::new((h - spent).max(0.0))),
        original_estimate: estimate.and_then(Hours::new),
        start_date: day(value, "/start_date"),
        finish_date: day(value, "/due_date"),
        org,
    })
}

pub(crate) fn work_items(desk: &Desk, values: &[Value]) -> Vec<WorkItem> {
    values.iter().filter_map(|v| work_item(desk, v)).collect()
}

/// The open issues that are assigned to you.
pub(crate) fn my_issues(desk: &Desk) -> Result<Vec<Value>, AdoError> {
    let path = format!("/issues?scope=all&state=opened&assignee_id={}&order_by=updated_at", desk.me.id);
    desk.list(&path, "list your issues")
}

pub(crate) fn raw_issue(desk: &Desk, id: u32) -> Result<Value, AdoError> {
    let value = desk.get(&format!("/issues/{id}"), "read the issue")?;
    if number(&value, "/iid") != Some(id) {
        return Err(desk.rest.error(ErrorKind::Unexpected, "read the issue", "the reply has no issue"));
    }
    Ok(value)
}

/// Comments and what GitLab noted itself, the newest first.
pub(crate) fn raw_notes(desk: &Desk, id: u32) -> Result<Vec<Value>, AdoError> {
    desk.list(&format!("/issues/{id}/notes?sort=desc&order_by=created_at"), "read comments")
}

pub(crate) fn is_system(note: &Value) -> bool {
    note.get("system").and_then(Value::as_bool).unwrap_or_default()
}

pub(crate) fn note_id(note: &Value) -> u64 {
    note.get("id").and_then(Value::as_u64).unwrap_or_default()
}

pub(crate) fn item_comment(desk: &Desk, note: &Value) -> ItemComment {
    let html = to_html(&text(note, "/body"), &desk.page());
    let mine = desk.is_me(note.get("author"));
    ItemComment {
        id: short(note_id(note)),
        version: seconds(&text(note, "/updated_at")),
        author: note.get("author").map(person).unwrap_or_default(),
        source: can_write(&html).then(|| html.clone()),
        html,
        mine,
        when: text(note, "/created_at"),
    }
}

pub(crate) fn item_comments(desk: &Desk, notes: &[Value]) -> Vec<ItemComment> {
    notes.iter().filter(|n| !is_system(n)).map(|n| item_comment(desk, n)).collect()
}

/// `@name` as a word of its own.
pub(crate) fn names(body: &str, username: &str) -> bool {
    let (body, name) = (body.to_lowercase(), format!("@{}", username.to_lowercase()));
    let part = |c: char| c.is_alphanumeric() || "_-.".contains(c);
    body.match_indices(&name).any(|(at, _)| {
        let mut after = body[at + name.len()..].chars();
        let next = after.next();
        // A dot ends a sentence, or goes on with the name.
        let goes_on = next.is_some_and(|c| part(c) && c != '.') || next == Some('.') && after.next().is_some_and(part);
        !body[..at].ends_with(part) && !goes_on
    })
}

fn event(value: &Value, field: &str, old: String, new: String) -> HistoryEntry {
    HistoryEntry {
        author: text(value, "/user/name"),
        when: text(value, "/created_at"),
        changes: vec![FieldChange { field: field.to_owned(), old, new }],
    }
}

/// Labels, milestones and states have lists of their own. The rest is in the notes.
fn read_history(desk: &Desk, id: u32) -> (Vec<HistoryEntry>, Vec<AdoError>) {
    let lists = ["resource_label_events", "resource_milestone_events", "resource_state_events"];
    let read = par_map(&lists, |name| desk.list(&format!("/issues/{id}/{name}"), "read the history"));
    let (mut out, mut failed) = (Vec::new(), Vec::new());
    for (name, events) in lists.iter().zip(read) {
        let events = match events {
            Ok(events) => events,
            Err(error) => {
                if !is_expected(&error) {
                    failed.push(error);
                }
                continue;
            }
        };
        out.extend(events.iter().map(|e| {
            let (label, value) = match *name {
                "resource_label_events" => ("Tags", text(e, "/label/name")),
                "resource_milestone_events" => ("Sprint", text(e, "/milestone/title")),
                _ if text(e, "/state") == "closed" => return event(e, "State", OPEN.into(), CLOSED.into()),
                _ => return event(e, "State", CLOSED.into(), OPEN.into()),
            };
            let (old, new) = if text(e, "/action") == "remove" { (value, String::new()) } else { (String::new(), value) };
            event(e, label, old, new)
        }));
    }
    (out, failed)
}

fn noted(desk: &Desk, note: &Value) -> HistoryEntry {
    let words = to_text(&to_html(&text(note, "/body"), &desk.page()));
    HistoryEntry {
        author: text(note, "/author/name"),
        when: text(note, "/created_at"),
        changes: vec![FieldChange { field: "Activity".into(), old: String::new(), new: words }],
    }
}

const LINKS: [(&str, &str, ItemRel); 3] = [
    ("relates_to", "Related", ItemRel::Related),
    ("blocks", "Blocks", ItemRel::Successor),
    ("is_blocked_by", "Blocked by", ItemRel::Predecessor),
];

/// The name of a link type, and the same type in the words of an edit.
pub(crate) fn link_kind(value: &Value) -> (&'static str, ItemRel) {
    let key = text(value, "/link_type");
    LINKS.iter().find(|l| l.0 == key).map_or(("Related", ItemRel::Related), |l| (l.1, l.2))
}

pub(crate) fn link_type(rel: ItemRel) -> Option<&'static str> {
    LINKS.iter().find(|l| l.2 == rel).map(|l| l.0)
}

pub(crate) fn raw_links(desk: &Desk, id: u32) -> Result<Vec<Value>, AdoError> {
    let reply = desk.get(&format!("/issues/{id}/links"), "read the links")?;
    Ok(reply.as_array().cloned().unwrap_or_default())
}

fn merge_requests(desk: &Desk, id: u32) -> Result<Vec<ItemLink>, AdoError> {
    let found = desk.list(&format!("/issues/{id}/related_merge_requests"), "read the merge requests")?;
    Ok(found
        .iter()
        .filter_map(|m| {
            let own = org_of(desk, m) == desk.org();
            let (project, repo) = (desk.project().to_owned(), desk.project().to_owned());
            let target = if own {
                LinkTarget::PullRequest { project, repo, id: number(m, "/iid")? }
            } else {
                LinkTarget::Address(text(m, "/web_url"))
            };
            Some(ItemLink { relation: "Merge request".into(), target })
        })
        .collect())
}

pub(crate) fn item_detail(desk: &Desk, id: u32) -> Result<ItemDetail, AdoError> {
    let value = raw_issue(desk, id)?;
    let item = work_item(desk, &value).ok_or_else(|| desk.rest.error(ErrorKind::Unexpected, "read the issue", "the reply has no issue"))?;
    let (notes, (events, failed), links, merges) = std::thread::scope(|scope| {
        let notes = scope.spawn(|| raw_notes(desk, id));
        let events = scope.spawn(|| read_history(desk, id));
        let links = scope.spawn(|| raw_links(desk, id));
        let merges = merge_requests(desk, id);
        let wait = "a read ended early";
        (notes.join().expect(wait), events.join().expect(wait), links.join().expect(wait), merges)
    });
    let mut errors: Vec<String> = failed.iter().map(AdoError::to_string).collect();
    let mut keep = |error: AdoError| errors.push(error.to_string());
    let notes = notes.unwrap_or_else(|error| {
        keep(error);
        Vec::new()
    });
    let mut shown: Vec<ItemLink> = Vec::new();
    let epic = text(&value, "/epic/url");
    if !epic.is_empty() {
        let address = format!("https://{}{epic}", host_and_path(desk.org()).0);
        shown.push(ItemLink { relation: "Epic".into(), target: LinkTarget::Address(address) });
    }
    match links {
        Ok(links) => {
            shown.extend(links.iter().filter_map(|l| {
                Some(ItemLink { relation: link_kind(l).0.into(), target: LinkTarget::Item(work_item(desk, l)?.reference()) })
            }))
        }
        Err(error) => keep(error),
    }
    match merges {
        Ok(merges) => shown.extend(merges),
        // Merge requests can be off in the project.
        Err(error) if is_expected(&error) => {}
        Err(error) => keep(error),
    }
    let mut history: Vec<HistoryEntry> = notes.iter().filter(|n| is_system(n)).map(|n| noted(desk, n)).chain(events).collect();
    history.sort_by(|a, b| b.when.cmp(&a.when));
    history.truncate(HISTORY);
    let comments = item_comments(desk, &notes).into_iter().map(|c| Comment { author: c.author.name, body: c.html, when: c.when });
    Ok(ItemDetail { item, parent: None, children: Vec::new(), links: shown, comments: comments.collect(), history, errors })
}

/// The files that a text shows or links.
fn files(html: &str, out: &mut Vec<FileRef>) {
    for part in html.split(['"', ' ']).filter(|p| p.starts_with("https://") && p.contains("/uploads/")) {
        if !out.iter().any(|f| f.url == part) {
            out.push(FileRef { url: part.to_owned(), name: part.rsplit('/').next().unwrap_or_default().to_owned(), size: 0 });
        }
    }
}

pub(crate) fn item_form(desk: &Desk, wanted: &ItemRef) -> Result<ItemForm, AdoError> {
    let value = raw_issue(desk, wanted.id)?;
    let item = work_item(desk, &value).ok_or_else(|| desk.rest.error(ErrorKind::Unexpected, "read the issue", "the reply has no issue"))?;
    let mut notes = Vec::new();
    let (said, links) = std::thread::scope(|scope| {
        let links = scope.spawn(|| raw_links(desk, wanted.id));
        (raw_notes(desk, wanted.id), links.join().expect("a read ended early"))
    });
    let said = said.unwrap_or_else(|error| {
        notes.push(error.to_string());
        Vec::new()
    });
    let links = links.unwrap_or_else(|error| {
        notes.push(error.to_string());
        Vec::new()
    });
    let more = list(&value, "assignees").len().saturating_sub(1);
    if more > 0 {
        notes.push(format!("This issue has {more} more assignees. A new assignee replaces only the one that you see."));
    }
    let relation = |l: &Value| {
        let (name, rel) = link_kind(l);
        let item = (org_of(desk, l) == desk.org()).then(|| number(l, "/iid")).flatten();
        Relation { rel: rel.name().into(), url: text(l, "/web_url"), name: name.into(), comment: text(l, "/title"), item }
    };
    let comments = item_comments(desk, &said);
    let mut found = Vec::new();
    files(&item.description_html, &mut found);
    comments.iter().for_each(|c| files(&c.html, &mut found));
    Ok(ItemForm {
        assignee: assignee(desk, &value).map(person),
        fields: fields(&item, &value),
        // The text comes as HTML, and the parts that HTML cannot hold are locked in it.
        markdown: Vec::new(),
        relations: links.iter().map(relation).collect(),
        files: found,
        comments,
        notes,
        item,
    })
}

/// The values of an issue under the names of an edit.
pub(crate) fn fields(item: &WorkItem, value: &Value) -> BTreeMap<String, String> {
    let severity = text(value, "/severity").to_lowercase();
    let all = [
        (field::TITLE, item.title.clone()),
        (field::STATE, item.state.clone()),
        (field::ASSIGNEE, item.assigned_to.clone()),
        (field::ITERATION, item.iteration.clone()),
        (field::TAGS, item.tags.clone()),
        (field::DESCRIPTION, item.description_html.clone()),
        (field::START, item.start_date.clone().unwrap_or_default()),
        (field::FINISH, item.finish_date.clone().unwrap_or_default()),
        (field::SEVERITY, if item.kind == "Incident" { severity } else { String::new() }),
        ("System.WorkItemType", item.kind.clone()),
    ];
    all.into_iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| (k.to_owned(), v)).collect()
}

/// Who did the last thing on an issue. GitLab does not say who changed it.
pub(crate) fn last_actor(desk: &Desk, id: u32) -> Option<(Person, String)> {
    let newest = |path: String, who: &str| {
        let all = desk.get(&path, "read who changed it").ok()?;
        let last = all.as_array()?.iter().max_by_key(|v| crate::dates::millis(&text(v, "/created_at")))?.clone();
        Some((last.get(who).map(person)?, text(&last, "/created_at")))
    };
    let note = newest(format!("/issues/{id}/notes?sort=desc&order_by=created_at&per_page=5"), "author");
    let state = newest(format!("/issues/{id}/resource_state_events?per_page=100"), "user");
    note.into_iter().chain(state).max_by_key(|(_, when)| crate::dates::millis(when))
}
