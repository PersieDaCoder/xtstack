//! What the forms, the pickers, the search and the sprints of GitLab offer. A sprint is a milestone.

use std::collections::{BTreeMap, HashSet};
use std::time::Duration;

use serde_json::Value;

use crate::accounts::credentials::Import;
use crate::ado_http::client::{AdoError, ErrorKind, Transport, segment};
use crate::ado_http::read_helpers::{is_expected, list, number, par_map, text};
use crate::connectors::gitlab_client::{Desk, day, first, host_client, person, short};
use crate::connectors::gitlab_issues::{CLOSED, KINDS, OPEN, category, item_comment, raw_issue, work_item, work_items};
use crate::connectors::gitlab_merge_requests::{my_vote, pull_request, raw_merge_request};
use crate::connectors::provider::{host_and_path, org_name};
use crate::data::write_edits::field;
use crate::dates::{iso, millis, now};
use crate::model::{
    FieldRule, ItemComment, ItemRef, ItemSet, KindInfo, KindStates, Person, Project, Sprint, SprintPlan, TreeNode, WorkItem,
};
use crate::work_items::read_item_lists::TaskFilter;
use crate::work_items::search_items::{Link, Matches};

const MILESTONES_KEPT: Duration = Duration::from_secs(5 * 60);
/// The largest number of rows that a list reads.
const CUT: usize = 500;
const DAY: i64 = 86_400_000;

fn states() -> Vec<(String, String)> {
    [OPEN, CLOSED].iter().map(|s| ((*s).to_owned(), category(s).to_owned())).collect()
}

/// GitLab keeps the types and fields fixed, so nothing is read.
pub(crate) fn kinds() -> Vec<KindInfo> {
    let rule = |field: &str, name: &str, allowed: &[&str]| FieldRule {
        field: field.to_owned(),
        name: name.to_owned(),
        required: field == field::TITLE,
        allowed: allowed.iter().map(|v| (*v).to_owned()).collect(),
        default: None,
        help: String::new(),
    };
    let moves: BTreeMap<String, Vec<String>> =
        [("", OPEN), (OPEN, CLOSED), (CLOSED, OPEN)].into_iter().map(|(from, to)| (from.to_owned(), vec![to.to_owned()])).collect();
    KINDS
        .iter()
        .map(|(name, key)| {
            let mut fields = vec![
                rule(field::TITLE, "Title", &[]),
                rule(field::STATE, "State", &[OPEN, CLOSED]),
                rule(field::ASSIGNEE, "Assignee", &[]),
                rule(field::ITERATION, "Milestone", &[]),
                rule(field::TAGS, "Labels", &[]),
                rule(field::DESCRIPTION, "Description", &[]),
                rule(field::START, "Start date", &[]),
                rule(field::FINISH, "Due date", &[]),
            ];
            if *key == "incident" {
                fields.push(rule(field::SEVERITY, "Severity", &SEVERITIES));
            }
            KindInfo { name: (*name).to_owned(), states: states(), moves: moves.clone(), fields }
        })
        .collect()
}

pub(crate) const SEVERITIES: [&str; 5] = ["unknown", "low", "medium", "high", "critical"];

/// The milestones of the project and of the groups above it.
pub(crate) fn raw_milestones(desk: &Desk) -> Result<Vec<Value>, AdoError> {
    // Older versions know only the second name.
    desk.list("/milestones?include_ancestors=true&include_parent_milestones=true", "read the milestones")
}

pub(crate) fn milestones(desk: &Desk) -> Result<Vec<Value>, AdoError> {
    desk.rest.remembered("gitlab milestones", "", MILESTONES_KEPT, || raw_milestones(desk))
}

pub(crate) fn sprint(value: &Value) -> Sprint {
    let title = text(value, "/title");
    Sprint {
        id: value.get("id").and_then(Value::as_u64).unwrap_or_default().to_string(),
        name: title.clone(),
        path: title,
        start: day(value, "/start_date"),
        finish: day(value, "/due_date"),
    }
}

fn sprints(values: &[Value]) -> Vec<Sprint> {
    let mut all: Vec<Sprint> = values.iter().map(sprint).collect();
    all.sort_by_key(|s| (s.start.clone().or_else(|| s.finish.clone()).unwrap_or_else(|| "9999".into()), s.name.clone()));
    all
}

/// The active milestones that hold today.
pub(crate) fn current_sprints(desk: &Desk) -> Result<Vec<Sprint>, AdoError> {
    let today = crate::dates::day_at(now()).to_string();
    let holds = |v: &&Value| {
        let (from, to) = (text(v, "/start_date"), text(v, "/due_date"));
        text(v, "/state") == "active" && !from.is_empty() && !to.is_empty() && from <= today && today <= to
    };
    Ok(milestones(desk)?.iter().filter(holds).map(sprint).collect())
}

pub(crate) fn sprint_plan(desk: &Desk) -> Result<SprintPlan, AdoError> {
    let sprints = sprints(&milestones(desk)?);
    let notes =
        if sprints.is_empty() { vec!["This project has no milestones. A sprint is a milestone in GitLab.".into()] } else { Vec::new() };
    let kinds = KINDS.iter().map(|k| KindStates { kind: k.0.to_owned(), states: states() }).collect();
    Ok(SprintPlan { team: None, teams: Vec::new(), sprints, kinds, reader: desk.me.username.clone(), notes })
}

pub(crate) fn milestone_tree(desk: &Desk) -> Result<TreeNode, AdoError> {
    let node = |s: Sprint| TreeNode { id: s.id, name: s.name, path: s.path, start: s.start, finish: s.finish, children: Vec::new() };
    let children = sprints(&milestones(desk)?).into_iter().map(node).collect();
    Ok(TreeNode { name: "No milestone".into(), children, ..TreeNode::default() })
}

fn set(desk: &Desk, items: Vec<WorkItem>) -> ItemSet {
    let notes =
        if items.len() >= CUT { vec![format!("Only the first {CUT} issues were read. Use a more exact filter.")] } else { Vec::new() };
    ItemSet { rows: items.iter().map(|i| (i.id, None)).collect(), items, reader: desk.me.username.clone(), notes }
}

pub(crate) fn sprint_items(desk: &Desk, sprint: &Sprint) -> Result<ItemSet, AdoError> {
    let path = format!("/issues?scope=all&state=all&order_by=updated_at&milestone={}", segment(&sprint.path));
    Ok(set(desk, work_items(desk, &desk.list(&path, "read the issues of the milestone")?)))
}

pub(crate) fn labels(desk: &Desk) -> Result<Vec<String>, AdoError> {
    let mut names: Vec<String> = desk.list("/labels", "read the labels")?.iter().map(|l| text(l, "/name")).collect();
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup();
    Ok(names)
}

fn members(desk: &Desk, wanted: &str) -> Result<Vec<Value>, AdoError> {
    let query = if wanted.trim().is_empty() { String::new() } else { format!("?query={}", segment(wanted.trim())) };
    let mut all = desk.list(&format!("/members/all{query}"), "read the people")?;
    // A person can be a member of the project and of the group.
    let mut seen = HashSet::new();
    all.retain(|m| ["", "active"].contains(&text(m, "/state").as_str()) && seen.insert(m.get("id").and_then(Value::as_u64)));
    Ok(all)
}

pub(crate) fn people(desk: &Desk, wanted: &str) -> Result<Vec<Person>, AdoError> {
    let mut all: Vec<Person> = members(desk, wanted)?.iter().map(person).collect();
    all.sort_by_key(|p| p.name.to_lowercase());
    Ok(all)
}

/// The picture of a person. The token goes only to its own host, so a picture on another host stays empty.
pub(crate) fn avatar(web: &dyn Transport, desk: &Desk, wanted: &str) -> Result<Vec<u8>, AdoError> {
    let same = |m: &&Value| ["/username", "/name"].iter().any(|p| text(m, p).eq_ignore_ascii_case(wanted));
    let id = |m: &&Value| m.get("id").and_then(Value::as_u64).is_some_and(|id| id.to_string() == wanted);
    let found = if wanted.bytes().all(|b| b.is_ascii_digit()) { members(desk, "")? } else { members(desk, wanted)? };
    let address = found.iter().find(|m| same(m) || id(m)).map(|m| text(m, "/avatar_url")).unwrap_or_default();
    let root = format!("https://{}", host_and_path(desk.org()).0);
    match address.strip_prefix(&root).filter(|path| path.starts_with('/') && !path.starts_with("//")) {
        Some(path) => Ok(host_client(web, desk.connection).bytes(path, 1024 * 1024, "read a picture")?.unwrap_or_default()),
        None => Ok(Vec::new()),
    }
}

/// A file that was uploaded to this project, by the address in a text.
pub(crate) fn file(desk: &Desk, url: &str, max_bytes: u64) -> Result<Vec<u8>, AdoError> {
    let refuse = |hint: &str| desk.rest.error(ErrorKind::Blocked, "read a file", hint);
    let root = format!("https://{}/-/project/", host_and_path(desk.org()).0);
    let below = match url.strip_prefix(&root).and_then(|rest| rest.split_once('/')) {
        Some((id, rest)) => {
            let own = desk.settings()?.get("id").and_then(Value::as_u64).is_some_and(|own| own.to_string() == id);
            own.then(|| format!("/{rest}"))
        }
        None if url.starts_with("/uploads/") => Some(url.to_owned()),
        None => url.strip_prefix(&desk.page()).map(str::to_owned),
    };
    let below = below.ok_or_else(|| refuse("this file is not in the project"))?;
    let parts: Vec<&str> = below.trim_start_matches('/').split('/').collect();
    let ["uploads", secret, name] = parts[..] else { return Err(refuse("this is not an uploaded file")) };
    if secret.is_empty() || !secret.bytes().all(|b| b.is_ascii_hexdigit()) || name.is_empty() || name == ".." {
        return Err(refuse("this is not an uploaded file"));
    }
    // The name in an address can be encoded already.
    let name = if name.contains('%') { name.to_owned() } else { segment(name) };
    desk.rest
        .bytes(&desk.at(&format!("/uploads/{secret}/{name}")), max_bytes, "read a file")?
        .ok_or_else(|| refuse("the file is too large to show"))
}

pub(crate) fn search(desk: &Desk, words: &str) -> Result<ItemSet, AdoError> {
    let words = words.trim();
    let path = format!("/issues?scope=all&state=all&order_by=updated_at&search={}", segment(words));
    let mut found = desk.list(&path, "search issues")?;
    if let Ok(id) = words.trim_start_matches('#').parse::<u32>() {
        match raw_issue(desk, id) {
            Ok(value) if !found.iter().any(|v| number(v, "/iid") == Some(id)) => found.insert(0, value),
            Ok(_) => {}
            Err(error) if is_expected(&error) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(set(desk, work_items(desk, &found)))
}

/// The issues that changed after `since` and are yours or known.
pub(crate) fn changed(desk: &Desk, since: &str, known: &[u32]) -> Result<ItemSet, AdoError> {
    let path = format!("/issues?scope=all&state=all&order_by=updated_at&updated_after={}", segment(since));
    let mine =
        |v: &&Value| list(v, "assignees").iter().any(|a| desk.is_me(Some(a))) || number(v, "/iid").is_some_and(|id| known.contains(&id));
    let found = desk.list(&path, "read changed issues")?;
    Ok(set(desk, found.iter().filter(mine).filter_map(|v| work_item(desk, v)).collect()))
}

/// Where somebody mentioned you in an issue of this project: the to-do items of GitLab, also those that are done.
pub(crate) fn mentions(desk: &Desk, since: i64) -> Result<Vec<(WorkItem, ItemComment)>, AdoError> {
    let asks: Vec<(&str, &str)> =
        ["mentioned", "directly_addressed"].into_iter().flat_map(|a| ["pending", "done"].map(|s| (a, s))).collect();
    // The list is for the account, so it serves all its projects.
    let read = |(action, state): &(&str, &str)| {
        let path = format!("/todos?type=Issue&action={action}&state={state}&per_page=100");
        desk.rest.get(&path, "read mentions").map(|v| v.as_array().cloned().unwrap_or_default())
    };
    let mut out: Vec<(WorkItem, ItemComment)> = Vec::new();
    let path = host_and_path(desk.org()).1;
    for todos in par_map(&asks, read) {
        for todo in todos? {
            let when = text(&todo, "/created_at");
            let here = text(&todo, "/project/path_with_namespace").eq_ignore_ascii_case(path);
            if !here || millis(&when).unwrap_or_default() < since || desk.is_me(todo.get("author")) {
                continue;
            }
            let Some(item) = todo.get("target").and_then(|t| work_item(desk, t)) else { continue };
            let note: u64 = text(&todo, "/target_url").rsplit_once("#note_").and_then(|(_, id)| id.parse().ok()).unwrap_or_default();
            let said = ItemComment { id: short(note), when, mine: false, source: None, ..item_comment(desk, &todo) };
            out.push((item, said));
        }
    }
    out.sort_by_key(|(_, c)| std::cmp::Reverse(millis(&c.when)));
    Ok(out)
}

pub(crate) fn mentions_of_days(desk: &Desk, days: u32) -> Result<Vec<(ItemRef, ItemComment)>, AdoError> {
    Ok(mentions(desk, now() - i64::from(days) * DAY)?.into_iter().map(|(item, said)| (item.reference(), said)).collect())
}

fn one(values: &[String]) -> Option<&str> {
    let mut all = values.iter().map(|v| v.trim()).filter(|v| !v.is_empty());
    all.next().filter(|_| all.next().is_none())
}

pub(crate) fn filter_place(desk: &Desk, filter: &TaskFilter) -> Result<ItemSet, AdoError> {
    // GitLab narrows the list where it can. The filter then decides, because it matches parts of a word.
    let lower = |v: &str| v.to_lowercase();
    let state = match one(&filter.states).map(lower) {
        Some(state) if lower(OPEN).contains(&state) && !lower(CLOSED).contains(&state) => "opened",
        Some(state) if lower(CLOSED).contains(&state) && !lower(OPEN).contains(&state) => "closed",
        _ => "all",
    };
    let mut path = format!("/issues?scope=all&state={state}&order_by=updated_at");
    if !filter.text.trim().is_empty() {
        path.push_str(&format!("&in=title&search={}", segment(filter.text.trim())));
    }
    if let Some(kind) = one(&filter.kinds).and_then(|k| KINDS.iter().find(|(name, _)| name.eq_ignore_ascii_case(k))) {
        path.push_str(&format!("&issue_type={}", kind.1));
    }
    let found = desk.list(&path, "filter issues")?;
    let cut = found.len() >= CUT;
    let mut out = set(desk, work_items(desk, &found).into_iter().filter(|item| filter.matches(item)).collect());
    out.notes.clear();
    if cut {
        out.notes.push(format!("{}: only the last {CUT} changed issues were read, so there can be more.", org_name(desk.org())));
    }
    Ok(out)
}

pub(crate) fn filter_tasks(web: &dyn Transport, found: &Import, places: &[Project], filter: &TaskFilter) -> Result<ItemSet, String> {
    if filter.is_empty() {
        return Err("Enter an assignee, tag, state, type or title word.".into());
    }
    let read = par_map(places, |place| first(web, found, place, false, |desk| filter_place(desk, filter)).map(|r| r.0));
    let (mut out, mut failed) = (ItemSet::default(), Vec::new());
    let count = read.len();
    for part in read {
        match part {
            Ok(part) => {
                out.items.extend(part.items);
                out.rows.extend(part.rows);
                out.notes.extend(part.notes);
                out.reader = part.reader;
            }
            Err(error) => failed.push(error),
        }
    }
    if count > 0 && failed.len() == count {
        return Err(failed.join("; "));
    }
    out.notes.extend(failed);
    Ok(out)
}

/// An issue or merge request by its number, in one project or in all of them.
pub(crate) fn any(web: &dyn Transport, found: &Import, link: &Link) -> Matches {
    let (only, id, item, pull) = match link {
        Link::Item { org, id } => (Some(org), *id, true, false),
        Link::Pr { org, id } => (Some(org), *id, false, true),
        Link::Bare(id) => (None, *id, true, true),
    };
    let mut orgs: Vec<&str> = Vec::new();
    for connection in &found.connections {
        let wanted = only.is_none_or(|o| o.eq_ignore_ascii_case(&connection.org));
        if wanted && !orgs.iter().any(|o| o.eq_ignore_ascii_case(&connection.org)) {
            orgs.push(&connection.org);
        }
    }
    let mut out = Matches::default();
    if orgs.is_empty() {
        out.notes.push(format!("no token for {}. Add it in Accounts.", only.map_or("GitLab", |o| org_name(o))));
    }
    let gone = |result: Result<Value, AdoError>| match result {
        Ok(value) => Ok(Some(value)),
        Err(error) if error.kind == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    };
    for (org, part) in orgs.iter().zip(par_map(&orgs, |org| {
        let place = Project { org: (*org).to_owned(), ..Project::default() };
        let items = if item {
            first(web, found, &place, false, |desk| Ok(gone(raw_issue(desk, id))?.and_then(|v| work_item(desk, &v)))).map(|r| r.0)
        } else {
            Ok(None)
        };
        let prs = if pull {
            let read = |desk: &Desk| {
                let Some(value) = gone(raw_merge_request(desk, id))? else { return Ok(None) };
                let vote = my_vote(desk, &value);
                Ok(pull_request(desk, &value, vote))
            };
            first(web, found, &place, true, read).map(|r| r.0)
        } else {
            Ok(None)
        };
        (items, prs)
    })) {
        let mut empty = true;
        match part.0 {
            Ok(item) => {
                empty &= item.is_none();
                out.items.extend(item);
            }
            Err(error) => out.notes.push(error),
        }
        match part.1 {
            Ok(pr) => {
                empty &= pr.is_none();
                out.prs.extend(pr);
            }
            Err(error) => out.notes.push(error),
        }
        if empty && out.notes.is_empty() {
            out.notes.push(format!("{} has no {id}, or it is hidden from your accounts", org_name(org)));
        }
    }
    if only.is_none() && (!out.items.is_empty() || !out.prs.is_empty()) {
        out.notes.clear();
    }
    out
}

pub(crate) fn since_days(days: i64) -> String {
    iso(now() - days * DAY)
}
