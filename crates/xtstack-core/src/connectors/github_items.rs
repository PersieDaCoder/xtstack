//! Issues of GitHub as work items: the lists, one issue, and its history.
//!
//! The issue lists of GitHub hold the pull requests too. `work_item` leaves them out.

use std::collections::HashSet;

use serde_json::Value;

use crate::accounts::credentials::{Connection, Import};
use crate::ado_http::client::{AdoError, Transport, segment};
use crate::ado_http::read_helpers::{is_expected, is_refused, list, number, par_map, text};
use crate::connectors::github_client::{
    Hub, first, fold, is_chosen, login_of, person, readers, revision, sign_in_all, switched_off, wait, whole,
};
use crate::connectors::github_text::{editable, shown};
use crate::connectors::rest_client::PER_PAGE;
use crate::data::live_pulse::reader;
use crate::html::sanitize;
use crate::model::{
    Comment, FieldChange, HistoryEntry, ItemComment, ItemDetail, ItemLink, ItemRef, KindInfo, KindStates, LinkTarget, Project, WorkItem,
};
use crate::work_items::read_item_lists::ItemLists;

pub(crate) const OPEN: &str = "Open";
pub(crate) const CLOSED: &str = "Closed";
pub(crate) const NOT_PLANNED: &str = "Closed as not planned";
pub(crate) const DUPLICATE: &str = "Closed as duplicate";
pub(crate) const ISSUE: &str = "Issue";

const COMMENT_PAGES: usize = 5;

pub(crate) fn state_of(issue: &Value) -> &'static str {
    match (text(issue, "/state").as_str(), text(issue, "/state_reason").as_str()) {
        ("closed", "not_planned") => NOT_PLANNED,
        ("closed", "duplicate") => DUPLICATE,
        ("closed", _) => CLOSED,
        _ => OPEN,
    }
}

pub(crate) fn category(state: &str) -> &'static str {
    match state {
        OPEN => "InProgress",
        CLOSED => "Completed",
        _ => "Removed",
    }
}

pub(crate) fn kind_info(name: &str) -> KindInfo {
    let all = [OPEN, CLOSED, NOT_PLANNED, DUPLICATE];
    // To close as a duplicate GitHub wants the other issue, and the app has no place to ask for it.
    let to = |from: &str| [OPEN, CLOSED, NOT_PLANNED].into_iter().filter(|s| *s != from).map(str::to_owned).collect::<Vec<_>>();
    let mut moves: std::collections::BTreeMap<String, Vec<String>> = all.iter().map(|s| ((*s).to_owned(), to(s))).collect();
    moves.insert(String::new(), vec![OPEN.to_owned()]);
    let states = all.iter().map(|s| ((*s).to_owned(), category(s).to_owned())).collect();
    KindInfo { name: name.to_owned(), states, moves, fields: Vec::new() }
}

pub(crate) fn kind_states(name: &str) -> KindStates {
    KindStates { kind: name.to_owned(), states: kind_info(name).states }
}

pub(crate) fn is_pull(issue: &Value) -> bool {
    issue.get("pull_request").is_some_and(|p| !p.is_null())
}

/// The HTML of a Markdown text. What the editor cannot keep shows as GitHub shows it.
pub(crate) fn html_of(value: &Value) -> String {
    let markdown = text(value, "/body");
    editable(&markdown).unwrap_or_else(|| {
        let made = text(value, "/body_html");
        sanitize(&if made.is_empty() { shown(&markdown) } else { made })
    })
}

pub(crate) fn assignees(issue: &Value) -> Vec<String> {
    list(issue, "assignees").iter().map(|a| text(a, "/login")).filter(|l| !l.is_empty()).collect()
}

/// An issue can have ten people. The app shows one: you, or else the first.
pub(crate) fn shown_assignee(hub: &Hub, issue: &Value) -> Option<String> {
    let all = assignees(issue);
    all.iter().find(|a| hub.is_me(a)).or(all.first()).cloned()
}

pub(crate) fn labels(issue: &Value) -> Vec<String> {
    // A label of a list is an object, and in old replies only a name.
    let name = |l: &Value| l.as_str().map_or_else(|| text(l, "/name"), str::to_owned);
    list(issue, "labels").iter().map(name).filter(|l| !l.is_empty()).collect()
}

pub(crate) fn work_item(hub: &Hub, issue: &Value) -> Option<WorkItem> {
    if is_pull(issue) {
        return None;
    }
    let kind = text(issue, "/type/name");
    let changed = text(issue, "/updated_at");
    Some(WorkItem {
        org: hub.connection.org.clone(),
        project: hub.connection.project.clone(),
        account: hub.login.clone(),
        id: number(issue, "/number")?,
        rev: revision(&changed),
        kind: if kind.is_empty() { ISSUE.to_owned() } else { kind },
        title: text(issue, "/title"),
        state: state_of(issue).to_owned(),
        assigned_to: shown_assignee(hub, issue).unwrap_or_default(),
        iteration: text(issue, "/milestone/title"),
        area: String::new(),
        tags: labels(issue).join("; "),
        priority: None,
        created: text(issue, "/created_at"),
        changed,
        description_html: html_of(issue),
        acceptance_html: String::new(),
        remaining_work: None,
        original_estimate: None,
        start_date: None,
        finish_date: None,
    })
}

/// A list of issues without the pull requests. `filter` is the query of the address.
pub(crate) fn issues(hub: &Hub, filter: &str, operation: &'static str) -> Result<Vec<Value>, AdoError> {
    let path = hub.at(&format!("/issues?{filter}&sort=updated&direction=desc"));
    let mut all = switched_off(hub.client.list(&path, operation))?;
    all.retain(|issue| !is_pull(issue));
    Ok(all)
}

pub(crate) fn my_open_issues(hub: &Hub) -> Result<Vec<Value>, AdoError> {
    issues(hub, &format!("state=open&assignee={}", segment(&hub.login)), "list your issues")
}

pub(crate) fn my_items(hub: &Hub) -> Result<Vec<WorkItem>, AdoError> {
    Ok(my_open_issues(hub)?.iter().filter_map(|issue| work_item(hub, issue)).collect())
}

pub(crate) fn raw_issue(hub: &Hub, id: u32) -> Result<Value, AdoError> {
    hub.full().get(&hub.at(&format!("/issues/{id}")), "read issue")
}

pub(crate) fn load_items(web: &dyn Transport, found: &Import, skip: &[String]) -> ItemLists {
    let mut out = ItemLists::default();
    let place = |c: &Connection| (c.org.clone(), c.project.clone());
    let (held, wanted): (Vec<&Connection>, Vec<&Connection>) =
        found.connections.iter().partition(|c| skip.contains(&reader(&c.org, &c.key)));
    out.missing.extend(held.into_iter().map(place));
    let (hubs, failed) = sign_in_all(web, &wanted);
    for (connection, error) in &failed {
        out.missing.push(place(connection));
        out.again |= !is_refused(error);
    }
    let mut seen = HashSet::new();
    for (hub, items) in hubs.iter().zip(par_map(&hubs, my_items)) {
        match items {
            Ok(items) => out.items.extend(items.into_iter().filter(|i| seen.insert((i.org.to_lowercase(), i.id)))),
            Err(error) if is_expected(&error) && !is_chosen(found, hub, false) => {}
            Err(error) => {
                out.missing.push(place(hub.connection));
                out.again |= !is_refused(&error);
            }
        }
    }
    out.items.sort_by(|a, b| b.changed.cmp(&a.changed));
    out
}

pub(crate) fn item_comment(hub: &Hub, value: &Value) -> ItemComment {
    let markdown = text(value, "/body");
    let author = login_of(value.get("user"));
    ItemComment {
        id: fold(whole(value, "/id").unwrap_or_default()),
        version: revision(&text(value, "/updated_at")),
        mine: hub.is_me(&author),
        author: person(&author),
        html: html_of(value),
        source: editable(&markdown),
        when: text(value, "/created_at"),
    }
}

/// The comments of an issue or of a pull request, the oldest first, with their whole numbers.
/// `count` is how many there are: of a long conversation only the end is read.
pub(crate) fn raw_comments(hub: &Hub, id: u32, count: u32) -> Result<Vec<Value>, AdoError> {
    let last = (count as usize).div_ceil(PER_PAGE).max(1);
    let mut out = Vec::new();
    let mut page = last.saturating_sub(COMMENT_PAGES - 1).max(1);
    loop {
        let path = hub.at(&format!("/issues/{id}/comments?per_page={PER_PAGE}&page={page}"));
        let reply = hub.full().get(&path, "read comments")?;
        let rows = reply.as_array().map(Vec::as_slice).unwrap_or_default();
        out.extend_from_slice(rows);
        // Somebody can have written since the count was read.
        if rows.len() < PER_PAGE || page > last {
            return Ok(out);
        }
        page += 1;
    }
}

/// The newest first, as the app shows them.
pub(crate) fn item_comments(hub: &Hub, id: u32, count: u32) -> Result<Vec<ItemComment>, AdoError> {
    Ok(raw_comments(hub, id, count)?.iter().rev().map(|c| item_comment(hub, c)).collect())
}

/// The number of the parent issue, when it is in the same repository.
pub(crate) fn parent_id(hub: &Hub, issue: &Value) -> Option<u32> {
    let url = text(issue, "/parent_issue_url").to_lowercase();
    let (place, id) = url.rsplit_once("/issues/")?;
    place.ends_with(&hub.at("").to_lowercase()).then(|| id.parse().ok())?
}

/// An issue that another reply names. It can be in another repository.
pub(crate) fn reference(hub: &Hub, issue: &Value) -> Option<ItemRef> {
    let url = text(issue, "/repository_url");
    let place = url.split("/repos/").nth(1).filter(|p| !p.is_empty());
    let org = place.map_or_else(|| hub.connection.org.clone(), |p| format!("github:{p}"));
    let project = place.and_then(|p| p.split('/').nth(1)).unwrap_or(&hub.connection.project).to_owned();
    let same = org.eq_ignore_ascii_case(&hub.connection.org);
    let item = work_item(hub, issue)?;
    Some(ItemRef {
        org: if same { hub.connection.org.clone() } else { org },
        project: if same { hub.connection.project.clone() } else { project },
        ..item.reference()
    })
}

pub(crate) fn parent_of(hub: &Hub, id: u32) -> Result<Option<Value>, AdoError> {
    match hub.client.get(&hub.at(&format!("/issues/{id}/parent")), "read parent issue") {
        Ok(parent) => Ok(Some(parent).filter(Value::is_object)),
        Err(error) if matches!(error.status, Some(404 | 410)) => Ok(None),
        Err(error) => Err(error),
    }
}

pub(crate) fn children_of(hub: &Hub, id: u32) -> Result<Vec<Value>, AdoError> {
    match hub.client.list(&hub.at(&format!("/issues/{id}/sub_issues")), "read sub-issues") {
        Err(error) if matches!(error.status, Some(404 | 410)) => Ok(Vec::new()),
        other => other,
    }
}

fn change(event: &Value) -> Option<FieldChange> {
    let row = |field: &str, old: String, new: String| Some(FieldChange { field: field.to_owned(), old, new });
    let none = String::new;
    match text(event, "/event").as_str() {
        "closed" => {
            let state = match text(event, "/state_reason").as_str() {
                "not_planned" => NOT_PLANNED,
                "duplicate" => DUPLICATE,
                _ => CLOSED,
            };
            row("State", OPEN.to_owned(), state.to_owned())
        }
        "reopened" => row("State", CLOSED.to_owned(), OPEN.to_owned()),
        "renamed" => row("Title", text(event, "/rename/from"), text(event, "/rename/to")),
        "labeled" => row("Tags", none(), text(event, "/label/name")),
        "unlabeled" => row("Tags", text(event, "/label/name"), none()),
        "assigned" => row("Assignee", none(), text(event, "/assignee/login")),
        "unassigned" => row("Assignee", text(event, "/assignee/login"), none()),
        "milestoned" => row("Sprint", none(), text(event, "/milestone/title")),
        "demilestoned" => row("Sprint", text(event, "/milestone/title"), none()),
        _ => None,
    }
}

/// What happened to the issue, the newest first, and the issues and pull requests that name it.
fn timeline(hub: &Hub, id: u32) -> Result<(Vec<HistoryEntry>, Vec<ItemLink>), AdoError> {
    let events = hub.client.list(&hub.at(&format!("/issues/{id}/timeline")), "read the history")?;
    let (mut history, mut links): (Vec<HistoryEntry>, Vec<ItemLink>) = (Vec::new(), Vec::new());
    for event in &events {
        if let Some(change) = change(event) {
            let (author, when) = (login_of(event.get("actor")), text(event, "/created_at"));
            match history.last_mut().filter(|h| h.author == author && h.when == when) {
                Some(entry) => entry.changes.push(change),
                None => history.push(HistoryEntry { author, when, changes: vec![change] }),
            }
        }
        let Some(source) = event.pointer("/source/issue").filter(|_| text(event, "/event") == "cross-referenced") else { continue };
        let target = if is_pull(source) {
            let repo = text(source, "/repository/name");
            let name = if repo.is_empty() { hub.connection.project.clone() } else { repo };
            number(source, "/number").map(|id| LinkTarget::PullRequest { project: name.clone(), repo: name, id })
        } else {
            reference(hub, source).map(LinkTarget::Item)
        };
        let link = target.map(|target| ItemLink { relation: "Mentioned in".to_owned(), target });
        links.extend(link.filter(|link| !links.contains(link)));
    }
    history.reverse();
    Ok((history, links))
}

pub(crate) fn load_detail(web: &dyn Transport, found: &Import, wanted: &ItemRef) -> Result<ItemDetail, String> {
    let place = Project { org: wanted.org.clone(), project: wanted.project.clone(), account: wanted.account.clone() };
    let hubs = readers(web, found, &place)?;
    let (issue, hub) = first(&hubs, |hub| raw_issue(hub, wanted.id))?;
    let Some(item) = work_item(hub, &issue) else { return Err(format!("{} is a pull request, not an issue.", wanted.id)) };
    let count = number(&issue, "/comments").unwrap_or_default();
    let has_children = issue.pointer("/sub_issues_summary/total").and_then(Value::as_u64) != Some(0);
    let (comments, parent, children, past) = std::thread::scope(|scope| {
        let comments = scope.spawn(|| item_comments(hub, item.id, count));
        let parent = scope.spawn(|| parent_of(hub, item.id));
        let children = scope.spawn(|| if has_children { children_of(hub, item.id) } else { Ok(Vec::new()) });
        let past = timeline(hub, item.id);
        (wait(comments), wait(parent), wait(children), past)
    });
    let mut errors = Vec::new();
    if !hub.is_me(&wanted.account) && !wanted.account.is_empty() {
        errors.push(format!("read with {}; {} could not read it", hub.login, wanted.account));
    }
    let (history, links) = keep(past, &mut errors);
    let comments = keep(comments, &mut errors);
    Ok(ItemDetail {
        parent: keep(parent, &mut errors).and_then(|p| reference(hub, &p)),
        children: keep(children, &mut errors).iter().filter_map(|c| reference(hub, c)).collect(),
        links,
        comments: comments.into_iter().map(|c| Comment { author: c.author.name, body: c.html, when: c.when }).collect(),
        history,
        errors,
        item,
    })
}

/// The value, or its default and a line for the user.
pub(crate) fn keep<T: Default>(result: Result<T, AdoError>, problems: &mut Vec<String>) -> T {
    result.unwrap_or_else(|error| {
        let line = error.to_string();
        if !problems.contains(&line) {
            problems.push(line);
        }
        T::default()
    })
}
