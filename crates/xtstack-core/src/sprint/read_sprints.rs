use std::collections::{HashMap, HashSet};

use serde_json::{Value, json};

use crate::accounts::credentials::{Connection, Import};
use crate::accounts::session::{BASE, Session, one_per_pat, sessions};
use crate::ado_http::client::{AdoError, Transport, segment};
use crate::ado_http::read_helpers::{KINDS_KEPT, PAGE, WORK, list, number, text};
use crate::model::{ItemSet, KindStates, Project, Sprint, SprintPlan, Team, WorkItem};
use crate::work_items::read_item_lists::{FIELDS, batch, work_item};

pub(crate) const TEAMS: &str = "Project and Team (read)";
const PROJECT_SPRINT: &str = "project:";
pub(crate) const RESULT_LIMIT: usize = 1000;

pub(crate) struct Readers<'a> {
    pub(crate) sessions: Vec<Session<'a>>,
    pub(crate) failures: Vec<AdoError>,
}

impl<'a> Readers<'a> {
    pub(crate) fn open(transport: &'a dyn Transport, found: &'a Import, place: &Project) -> Result<Readers<'a>, String> {
        let connections: Vec<&Connection> = found.connections.iter().filter(|c| c.org.eq_ignore_ascii_case(&place.org)).collect();
        if connections.is_empty() {
            return Err(format!("no PAT for organization {}", place.org));
        }
        let mut failures = Vec::new();
        let mut sessions = sessions(transport, &connections, &mut failures);
        sessions.sort_by_key(|s| {
            let project = s.connection.project.eq_ignore_ascii_case(&place.project);
            (!s.identity.sign_in_name.eq_ignore_ascii_case(&place.account), !project)
        });
        one_per_pat(&mut sessions);
        if sessions.is_empty() {
            return Err(failures.iter().map(AdoError::to_string).collect::<Vec<_>>().join("; "));
        }
        Ok(Readers { sessions, failures })
    }

    pub(crate) fn first<T>(&self, read: impl Fn(&Session) -> Result<T, AdoError>) -> Result<(T, &Session<'a>), Vec<AdoError>> {
        let mut failures = Vec::new();
        for session in &self.sessions {
            match read(session) {
                Ok(value) => return Ok((value, session)),
                Err(error) if error.status == Some(400) => return Err(vec![error]),
                Err(error) => failures.push(error),
            }
        }
        Err(failures)
    }
}

pub(crate) fn notes(errors: &[AdoError]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for error in errors {
        let line = error.to_string();
        if !out.contains(&line) {
            out.push(line);
        }
    }
    out
}

pub(crate) fn base(place: &Project, team: Option<&str>) -> String {
    let team = team.map(|t| format!("/{}", segment(t))).unwrap_or_default();
    format!("{BASE}/{}/{}{team}", place.org, segment(&place.project))
}

pub(crate) fn read_teams(session: &Session, place: &Project, mine: bool) -> Result<Vec<Team>, AdoError> {
    let only = if mine { "&$mine=true" } else { "" };
    let url = format!("{BASE}/{}/_apis/projects/{}/teams?$top={PAGE}{only}&api-version=7.1", place.org, segment(&place.project));
    let reply = session.client.get_json(&url, "list teams", TEAMS)?;
    Ok(list(&reply, "value").iter().map(|t| Team { id: text(t, "/id"), name: text(t, "/name") }).filter(|t| !t.name.is_empty()).collect())
}

fn read_sprints(session: &Session, place: &Project, team: Option<&str>) -> Result<Vec<Sprint>, AdoError> {
    let url = format!("{}/_apis/work/teamsettings/iterations?api-version=7.1", base(place, team));
    let reply = session.client.get_json(&url, "list team sprints", WORK)?;
    let day = |value: &Value, name: &str| value.pointer(name).and_then(Value::as_str).map(str::to_owned);
    Ok(list(&reply, "value")
        .iter()
        .map(|s| Sprint {
            id: text(s, "/id"),
            name: text(s, "/name"),
            path: text(s, "/path"),
            start: day(s, "/attributes/startDate"),
            finish: day(s, "/attributes/finishDate"),
        })
        .collect())
}

fn read_sprint_nodes(session: &Session, place: &Project) -> Result<Vec<Sprint>, AdoError> {
    let url = format!("{}/_apis/wit/classificationnodes/Iterations?$depth=6&api-version=7.1", base(place, None));
    let reply = session.client.get_json(&url, "list project sprints", WORK)?;
    let mut out = Vec::new();
    walk(&reply, &text(&reply, "/name"), &mut out);
    Ok(out)
}

fn walk(node: &Value, path: &str, out: &mut Vec<Sprint>) {
    for child in list(node, "children") {
        let name = text(child, "/name");
        let path = format!("{path}\\{name}");
        let day = |field: &str| child.pointer(field).and_then(Value::as_str).map(str::to_owned);
        let (start, finish) = (day("/attributes/startDate"), day("/attributes/finishDate"));
        if start.is_some() || list(child, "children").is_empty() {
            out.push(Sprint { id: text(child, "/identifier"), name, path: path.clone(), start, finish });
        }
        walk(child, &path, out);
    }
}

/// Work item types and states. The reply is large and rarely changes, so only the names are kept for a while.
pub(crate) fn read_kinds(session: &Session, place: &Project) -> Result<Vec<KindStates>, AdoError> {
    session.client.remembered("kinds", &place.project, KINDS_KEPT, || {
        let url = format!("{}/_apis/wit/workitemtypes?api-version=7.1", base(place, None));
        let reply = session.client.get_json(&url, "read work item types", WORK)?;
        Ok(list(&reply, "value")
            .iter()
            .map(|kind| KindStates {
                kind: text(kind, "/name"),
                states: list(kind, "states").iter().map(|s| (text(s, "/name"), text(s, "/category"))).collect(),
            })
            .collect())
    })
}

pub fn load_sprints_with(transport: &dyn Transport, found: Import, place: &Project, team: Option<&str>) -> Result<SprintPlan, String> {
    let readers = Readers::open(transport, &found, place)?;
    let mut errors = readers.failures.clone();
    let mut plan = SprintPlan::default();
    let mut chosen = team.map(str::to_owned);
    match readers.first(|s| Ok((read_teams(s, place, false)?, read_teams(s, place, true).unwrap_or_default()))) {
        Ok(((teams, mine), _)) => {
            plan.teams = teams;
            let default = format!("{} Team", place.project);
            let fallback = || plan.teams.iter().find(|t| t.name.eq_ignore_ascii_case(&default)).or(plan.teams.first());
            chosen = chosen.or_else(|| mine.first().or_else(fallback).map(|t| t.name.clone()));
        }
        Err(failed) => errors.extend(failed),
    }
    match readers.first(|s| read_sprints(s, place, chosen.as_deref())) {
        Ok((sprints, session)) => {
            plan.sprints = sprints;
            plan.reader = session.identity.sign_in_name.clone();
            if plan.sprints.is_empty()
                && let Ok((mut nodes, _)) = readers.first(|s| read_sprint_nodes(s, place))
                && !nodes.is_empty()
            {
                nodes.iter_mut().for_each(|s| s.id.insert_str(0, PROJECT_SPRINT));
                plan.sprints = nodes;
                let team = chosen.as_deref().unwrap_or("The team");
                plan.notes.push(format!("{team} has no sprints, so these are the sprints of the project."));
            }
        }
        Err(failed) => {
            errors.extend(failed);
            match readers.first(|s| read_sprint_nodes(s, place)) {
                Ok((sprints, session)) => {
                    plan.sprints = sprints;
                    plan.reader = session.identity.sign_in_name.clone();
                }
                Err(failed) => {
                    errors.extend(failed);
                    return Err(notes(&errors).join("; "));
                }
            }
        }
    }
    match readers.first(|s| read_kinds(s, place)) {
        Ok((kinds, _)) => plan.kinds = kinds,
        Err(failed) => errors.extend(failed),
    }
    plan.team = chosen;
    plan.notes.extend(notes(&errors));
    Ok(plan)
}

pub(crate) fn links(reply: &Value) -> Vec<(u32, Option<u32>)> {
    let mut rows: Vec<(u32, Option<u32>)> = Vec::new();
    for link in list(reply, "workItemRelations") {
        let Some(id) = number(link, "/target/id") else { continue };
        let row = (id, number(link, "/source/id"));
        if !rows.contains(&row) {
            rows.push(row);
        }
    }
    rows
}

pub(crate) fn read_items(session: &Session, ids: &[u32]) -> Result<(Vec<WorkItem>, HashMap<u32, u32>), AdoError> {
    let mut wanted: Vec<u64> = ids.iter().map(|&id| u64::from(id)).collect();
    wanted.sort_unstable();
    wanted.dedup();
    let mut fields = FIELDS.to_vec();
    fields.push("System.Parent");
    let values = batch(session, &wanted, &fields, "read work items")?;
    let parents = values
        .iter()
        .filter_map(|v| Some((number(v, "/id")?, v.get("fields")?.get("System.Parent")?.as_u64()?.try_into().ok()?)))
        .collect();
    Ok((values.iter().filter_map(|v| work_item(session, v)).collect(), parents))
}

fn read_team_items(session: &Session, place: &Project, team: Option<&str>, sprint: &Sprint) -> Result<Vec<(u32, Option<u32>)>, AdoError> {
    let url = format!("{}/_apis/work/teamsettings/iterations/{}/workitems?api-version=7.1", base(place, team), segment(&sprint.id));
    Ok(links(&session.client.get_json(&url, "read sprint items", WORK)?))
}

fn read_path_items(session: &Session, place: &Project, sprint: &Sprint) -> Result<Vec<(u32, Option<u32>)>, AdoError> {
    let query = format!(
        "SELECT [System.Id] FROM WorkItems WHERE [System.TeamProject] = @project AND [System.IterationPath] = '{}' ORDER BY [System.Id]",
        sprint.path.replace('\'', "''")
    );
    let url = format!("{}/_apis/wit/wiql?$top={RESULT_LIMIT}&api-version=7.1", base(place, None));
    let reply = session.client.post_read(&url, &json!({ "query": query }), "query sprint items", WORK)?;
    Ok(list(&reply, "workItems").iter().filter_map(|w| Some((number(w, "/id")?, None))).collect())
}

pub fn load_sprint_items_with(
    transport: &dyn Transport,
    found: Import,
    place: &Project,
    team: Option<&str>,
    sprint: &Sprint,
) -> Result<ItemSet, String> {
    let readers = Readers::open(transport, &found, place)?;
    let mut errors = readers.failures.clone();
    let by_team = if sprint.id.starts_with(PROJECT_SPRINT) {
        None
    } else {
        readers.first(|s| read_team_items(s, place, team, sprint)).map_err(|failed| errors.extend(failed)).ok()
    };
    let rows = match by_team {
        Some((rows, _)) => rows,
        None => readers.first(|s| read_path_items(s, place, sprint)).map(|found| found.0).map_err(|failed| {
            errors.extend(failed);
            notes(&errors).join("; ")
        })?,
    };
    let ids: Vec<u32> = rows.iter().map(|row| row.0).collect();
    let read = readers.first(|session| {
        let (mut items, mut parents) = read_items(session, &ids)?;
        let have: HashSet<u32> = items.iter().map(|i| i.id).collect();
        let above: Vec<u32> = parents.values().copied().filter(|id| !have.contains(id)).collect();
        if !above.is_empty() {
            let (more, up) = read_items(session, &above)?;
            items.extend(more);
            parents.extend(up);
        }
        Ok((items, parents))
    });
    let ((items, parents), session) = read.map_err(|failed| {
        errors.extend(failed);
        notes(&errors).join("; ")
    })?;
    let known: HashSet<u32> = items.iter().map(|i| i.id).collect();
    let rows = items.iter().map(|item| (item.id, parents.get(&item.id).copied().filter(|p| known.contains(p)))).collect();
    Ok(ItemSet { rows, reader: session.identity.sign_in_name.clone(), notes: notes(&errors), items })
}
