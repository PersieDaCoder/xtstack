//! Sprints. In Jira a sprint belongs to a board, so a board is the team of the common types.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::ado_http::client::{AdoError, segment};
use crate::ado_http::read_helpers::{PROJECTS_KEPT, list, number, par_map, text};
use crate::connectors::jira_client::{Site, moment};
use crate::connectors::jira_fields::{parent_of, work_item};
use crate::connectors::jira_form::is_number;
use crate::connectors::provider::org_name;
use crate::model::{Board, BoardColumn, ItemSet, KindStates, Sprint, SprintPlan, Team, TreeNode};

/// How many sprints that are over the list shows.
const PAST: usize = 20;
pub(crate) const RESULTS: usize = 500;

#[derive(Clone, Debug)]
pub(crate) struct Desk {
    pub(crate) id: String,
    pub(crate) name: String,
    /// A Kanban board has no sprints, and Jira refuses the question.
    pub(crate) sprints: bool,
}

pub(crate) fn boards(site: &Site) -> Result<Vec<Desk>, AdoError> {
    site.client.remembered("jira boards", "", PROJECTS_KEPT, || {
        let rows = site.rows(&format!("/rest/agile/1.0/board?projectKeyOrId={}", segment(site.key)), "values", "read boards")?;
        let id = |b: &Value| b.get("id").and_then(Value::as_u64).map(|id| id.to_string());
        let desk = |b: &Value| Some(Desk { id: id(b)?, name: text(b, "/name"), sprints: text(b, "/type") != "kanban" });
        Ok(rows.iter().filter_map(desk).collect())
    })
}

fn sprint(value: &Value) -> Option<Sprint> {
    let day = |path: &str| value.pointer(path).and_then(Value::as_str).map(moment);
    let name = text(value, "/name");
    Some(Sprint { id: value.get("id")?.as_u64()?.to_string(), path: name.clone(), name, start: day("/startDate"), finish: day("/endDate") })
}

/// The sprints of a board in these states. A board of a small project can be without sprints: Jira then answers with 400.
pub(crate) fn sprints(site: &Site, board: &Desk, states: &str) -> Result<Vec<Sprint>, AdoError> {
    if !board.sprints {
        return Ok(Vec::new());
    }
    let path = format!("/rest/agile/1.0/board/{}/sprint?state={states}", segment(&board.id));
    match site.rows(&path, "values", "read sprints") {
        Ok(rows) => Ok(rows.iter().filter_map(sprint).collect()),
        Err(error) if error.status == Some(400) => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

/// The sprints of all boards of the project, each one once.
pub(crate) fn project_sprints(site: &Site, states: &str) -> Result<Vec<Sprint>, AdoError> {
    let boards = boards(site)?;
    let mut out: Vec<Sprint> = Vec::new();
    for read in par_map(&boards, |board| sprints(site, board, states)) {
        for sprint in read? {
            if !out.iter().any(|s| s.id == sprint.id) {
                out.push(sprint);
            }
        }
    }
    Ok(out)
}

pub(crate) fn plan(site: &Site, team: Option<&str>) -> Result<SprintPlan, AdoError> {
    let boards = boards(site)?;
    let mut plan = SprintPlan { reader: site.account.clone(), ..SprintPlan::default() };
    plan.teams = boards.iter().map(|b| Team { id: b.id.clone(), name: b.name.clone() }).collect();
    let named = |name: &str| boards.iter().find(|b| b.name.eq_ignore_ascii_case(name) || b.id == name);
    let board = team.and_then(named).or_else(|| boards.iter().find(|b| b.sprints)).or(boards.first());
    match board {
        Some(board) => {
            plan.team = Some(board.name.clone());
            let mut past = sprints(site, board, "closed")?;
            past.drain(..past.len().saturating_sub(PAST));
            plan.sprints = past.into_iter().chain(sprints(site, board, "active,future")?).collect();
            if plan.sprints.is_empty() {
                plan.notes.push(format!("The board {} has no sprints.", board.name));
            }
        }
        None => plan.notes.push(format!("{} has no board in Jira, so it has no sprints.", org_name(&site.connection.org))),
    }
    let states = |k: &crate::connectors::jira_client::Kind| k.states.iter().map(|s| (s.1.clone(), s.2.clone())).collect();
    match site.kinds() {
        Ok(kinds) => plan.kinds = kinds.iter().map(|k| KindStates { kind: k.name.clone(), states: states(k) }).collect(),
        Err(error) => plan.notes.push(error.to_string()),
    }
    Ok(plan)
}

pub(crate) fn sprint_items(site: &Site, sprint: &Sprint) -> Result<ItemSet, AdoError> {
    if !is_number(&sprint.id) {
        let hint = format!("{} is not a sprint of Jira", sprint.name);
        return Err(site.client.error(crate::ado_http::client::ErrorKind::Rejected, "read the sprint", hint));
    }
    let jql = format!("{} AND sprint = {} ORDER BY updated DESC", site.in_project(), sprint.id);
    let mut set = item_set(site, &jql, RESULTS, "read the sprint")?;
    // A sprint that is over still lists what moved on to the next one.
    let before = set.items.len();
    set.items.retain(|i| i.iteration.is_empty() || i.iteration == sprint.path);
    let moved = before - set.items.len();
    if moved > 0 {
        set.rows.retain(|row| set.items.iter().any(|i| i.id == row.0));
        set.notes.push(format!("{moved} issues of this sprint are in another sprint now."));
    }
    Ok(set)
}

/// The issues for a query as a list of the app.
pub(crate) fn item_set(site: &Site, jql: &str, limit: usize, operation: &'static str) -> Result<ItemSet, AdoError> {
    let shape = site.shape()?;
    let found = site.sure(site.search(jql, &shape.fields(&[]), limit, operation)?)?;
    let mut set = ItemSet { reader: site.account.clone(), ..ItemSet::default() };
    for issue in &found.issues {
        if let Some(item) = work_item(site, &shape, issue) {
            set.rows.push((item.id, parent_of(site, issue)));
            set.items.push(item);
        }
    }
    if found.cut {
        set.notes.push(format!("Jira has more than {limit} issues here. The app shows the first ones."));
    }
    Ok(set)
}

/// The open sprints below the project. The project itself is the backlog.
pub(crate) fn iterations(site: &Site) -> Result<TreeNode, AdoError> {
    let children = project_sprints(site, "active,future")?;
    let node = |s: Sprint| TreeNode { id: s.id, name: s.name, path: s.path, start: s.start, finish: s.finish, children: Vec::new() };
    Ok(TreeNode {
        name: site.key.to_owned(),
        path: site.key.to_owned(),
        children: children.into_iter().map(node).collect(),
        ..TreeNode::default()
    })
}

/// The columns of the boards. A column of Jira can hold more than one state of a type; the common type keeps the first.
pub(crate) fn columns(site: &Site, team: Option<&str>) -> Result<Vec<Board>, AdoError> {
    let kinds = site.kinds()?;
    let boards = boards(site)?;
    let wanted: Vec<&Desk> = boards.iter().filter(|b| team.is_none_or(|t| b.name.eq_ignore_ascii_case(t) || b.id == t)).collect();
    let read = par_map(&wanted, |board| {
        let path = format!("/rest/agile/1.0/board/{}/configuration", segment(&board.id));
        let value = site.client.get(&path, "read board")?;
        let columns = value.pointer("/columnConfig").map(|c| list(c, "columns")).unwrap_or_default();
        let states = |column: &Value| -> BTreeMap<String, String> {
            let ids: Vec<String> = list(column, "statuses").iter().map(|s| text(s, "/id")).collect();
            let state = |k: &crate::connectors::jira_client::Kind| {
                ids.iter().find_map(|id| k.states.iter().find(|s| s.0 == *id)).map(|s| (k.name.clone(), s.1.clone()))
            };
            kinds.iter().filter_map(state).collect()
        };
        let column = |c: &Value| BoardColumn { name: text(c, "/name"), limit: number(c, "/max").unwrap_or_default(), states: states(c) };
        Ok(Board { name: board.name.clone(), columns: columns.iter().map(column).collect() })
    });
    read.into_iter().collect()
}
