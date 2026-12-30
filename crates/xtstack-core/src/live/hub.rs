use super::*;
use crate::model::{ItemSet, KindStates, QueryTree, SavedQuery, Sprint, SprintPlan, Team};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    Sprints { place: Project, team: Option<String> },
    SprintItems { place: Project, team: Option<String>, sprint: Sprint },
    Queries { place: Project },
    Run { place: Project, team: Option<String>, text: String },
    FilterTasks { places: Vec<Project>, filter: TaskFilter },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    Sprints(SprintPlan),
    Items(ItemSet),
    Queries(QueryTree),
}

pub fn answer_with(transport: &dyn Transport, found: Import, request: &Request) -> Result<Reply, String> {
    match request {
        Request::Sprints { place, team } => load_sprints_with(transport, found, place, team.as_deref()).map(Reply::Sprints),
        Request::SprintItems { place, team, sprint } => load_sprint_items_with(transport, found, place, team.as_deref(), sprint).map(Reply::Items),
        Request::Queries { place } => load_queries_with(transport, found, place).map(Reply::Queries),
        Request::Run { place, team, text } => run_query_with(transport, found, place, team.as_deref(), text).map(Reply::Items),
        Request::FilterTasks { places, filter } => load_filter_tasks_with(transport, found, places, filter).map(Reply::Items),
    }
}

pub(super) const TEAMS: &str = "Project and Team (read)";
const PROJECT_SPRINT: &str = "project:";
pub(super) const RESULT_LIMIT: usize = 1000;
const FOLDER_READS: usize = 40;
const RUN: &str = "run query";

pub(super) struct Readers<'a> {
    pub(super) sessions: Vec<Session<'a>>,
    pub(super) failures: Vec<AdoError>,
}

impl<'a> Readers<'a> {
    pub(super) fn open(transport: &'a dyn Transport, found: &'a Import, place: &Project) -> Result<Readers<'a>, String> {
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

    pub(super) fn first<T>(&self, read: impl Fn(&Session) -> Result<T, AdoError>) -> Result<(T, &Session<'a>), Vec<AdoError>> {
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

pub(super) fn notes(errors: &[AdoError]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for error in errors {
        let line = error.to_string();
        if !out.contains(&line) {
            out.push(line);
        }
    }
    out
}

pub(super) fn base(place: &Project, team: Option<&str>) -> String {
    let team = team.map(|t| format!("/{}", segment(t))).unwrap_or_default();
    format!("{BASE}/{}/{}{team}", place.org, segment(&place.project))
}

pub(super) fn read_teams(session: &Session, place: &Project, mine: bool) -> Result<Vec<Team>, AdoError> {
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
pub(super) fn read_kinds(session: &Session, place: &Project) -> Result<Vec<KindStates>, AdoError> {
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

fn links(reply: &Value) -> Vec<(u32, Option<u32>)> {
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

pub(super) fn read_items(session: &Session, ids: &[u32]) -> Result<(Vec<WorkItem>, HashMap<u32, u32>), AdoError> {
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

fn saved(value: &Value) -> SavedQuery {
    SavedQuery {
        id: text(value, "/id"),
        name: text(value, "/name"),
        folder: value.get("isFolder").and_then(Value::as_bool).unwrap_or_default(),
        wiql: text(value, "/wiql"),
        children: list(value, "children").iter().map(saved).collect(),
    }
}

fn unread(value: &Value, out: &mut Vec<String>) {
    let folder = value.get("isFolder").and_then(Value::as_bool).unwrap_or_default();
    let has = value.get("hasChildren").and_then(Value::as_bool).unwrap_or_default();
    if folder && has && list(value, "children").is_empty() {
        out.push(text(value, "/id"));
    }
    list(value, "children").iter().for_each(|child| unread(child, out));
}

fn put(roots: &mut [SavedQuery], folder: &SavedQuery) -> bool {
    roots.iter_mut().any(|node| {
        if node.id == folder.id {
            node.children.clone_from(&folder.children);
            true
        } else {
            put(&mut node.children, folder)
        }
    })
}

fn read_queries(session: &Session, place: &Project) -> Result<(Vec<SavedQuery>, bool), AdoError> {
    let url = |id: &str| format!("{}/_apis/wit/queries{id}?$depth=2&$expand=wiql&api-version=7.1", base(place, None));
    let reply = session.client.get_json(&url(""), "read saved queries", WORK)?;
    let mut roots: Vec<SavedQuery> = list(&reply, "value").iter().map(saved).collect();
    let mut left = Vec::new();
    list(&reply, "value").iter().for_each(|v| unread(v, &mut left));
    let mut reads = 0;
    while let Some(id) = left.pop() {
        if reads == FOLDER_READS {
            return Ok((roots, true));
        }
        reads += 1;
        let folder = session.client.get_json(&url(&format!("/{}", segment(&id))), "read saved queries", WORK)?;
        put(&mut roots, &saved(&folder));
        list(&folder, "children").iter().for_each(|v| unread(v, &mut left));
    }
    Ok((roots, false))
}

pub fn load_queries_with(transport: &dyn Transport, found: Import, place: &Project) -> Result<QueryTree, String> {
    let readers = Readers::open(transport, &found, place)?;
    let mut errors = readers.failures.clone();
    match readers.first(|s| read_queries(s, place)) {
        Ok(((roots, cut), session)) => {
            let mut notes = notes(&errors);
            if cut {
                notes.push(format!("only the first {FOLDER_READS} query folders were read"));
            }
            Ok(QueryTree { roots, reader: session.identity.sign_in_name.clone(), notes })
        }
        Err(failed) => {
            errors.extend(failed);
            Err(notes(&errors).join("; "))
        }
    }
}

pub fn run_query_with(transport: &dyn Transport, found: Import, place: &Project, team: Option<&str>, query: &str) -> Result<ItemSet, String> {
    let readers = Readers::open(transport, &found, place)?;
    let mut errors = readers.failures.clone();
    let mut team = team.map(str::to_owned);
    if team.is_none() && query.to_lowercase().contains("@currentiteration") {
        match readers.first(|s| read_teams(s, place, true)) {
            Ok((mine, _)) => team = mine.first().map(|t| t.name.clone()),
            Err(failed) => errors.extend(failed),
        }
        team = team.or_else(|| Some(format!("{} Team", place.project)));
    }
    let url = format!("{}/_apis/wit/wiql?$top={RESULT_LIMIT}&api-version=7.1", base(place, team.as_deref()));
    let read = readers.first(|session| {
        let reply = session.client.post_read(&url, &json!({ "query": query }), RUN, WORK)?;
        let rows = if reply.get("workItemRelations").is_some() {
            links(&reply)
        } else {
            list(&reply, "workItems").iter().filter_map(|w| Some((number(w, "/id")?, None))).collect()
        };
        let ids: Vec<u32> = rows.iter().map(|row: &(u32, Option<u32>)| row.0).collect();
        Ok((read_items(session, &ids)?.0, rows))
    });
    match read {
        Ok(((items, rows), session)) => {
            // The batch read returns items sorted by ID; restore the order the query gave.
            let mut by_id: HashMap<u32, WorkItem> = items.into_iter().map(|item| (item.id, item)).collect();
            let items: Vec<WorkItem> = rows.iter().filter_map(|(id, _)| by_id.remove(id)).collect();
            let mut notes = notes(&errors);
            if rows.len() >= RESULT_LIMIT {
                notes.push(format!("showing only the first {RESULT_LIMIT} results"));
            }
            Ok(ItemSet { items, rows, reader: session.identity.sign_in_name.clone(), notes })
        }
        Err(failed) => {
            errors.extend(failed);
            Err(notes(&errors).join("; "))
        }
    }
}
fn filter_wiql(project: &str, filter: &TaskFilter) -> String {
    let quoted = |text: &str| text.replace('\'', "''");
    let mut clauses = vec![format!("[System.TeamProject] = '{}'", quoted(project))];
    let mut add = |field: &str, values: Vec<&str>| {
        let parts: Vec<String> = values
            .into_iter()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| format!("[{field}] CONTAINS '{}'", quoted(value)))
            .collect();
        match parts.len() {
            0 => {}
            1 => clauses.extend(parts),
            _ => clauses.push(format!("({})", parts.join(" OR "))),
        }
    };
    add("System.WorkItemType", filter.kinds.iter().map(String::as_str).collect());
    add("System.State", filter.states.iter().map(String::as_str).collect());
    add("System.AssignedTo", filter.assignees.iter().map(String::as_str).collect());
    add("System.Tags", filter.tags.iter().flat_map(|tag| tag.split(';')).collect());
    add("System.Title", vec![filter.text.as_str()]);
    format!("SELECT [System.Id] FROM WorkItems WHERE {} ORDER BY [System.ChangedDate] DESC", clauses.join(" AND "))
}

pub fn load_filter_tasks_with(transport: &dyn Transport, found: Import, places: &[Project], filter: &TaskFilter) -> Result<ItemSet, String> {
    if filter.is_empty() {
        return Err("Enter an assignee, tag, state, type or title word.".into());
    }
    let mut unique: Vec<&Project> = Vec::new();
    for place in places {
        if !unique.iter().any(|p| p.org.eq_ignore_ascii_case(&place.org) && p.project.eq_ignore_ascii_case(&place.project)) {
            unique.push(place);
        }
    }
    if unique.is_empty() {
        return Err("No project is configured to search.".into());
    }
    let replies = par_map(&unique, |place| run_query_with(transport, found.clone(), place, None, &filter_wiql(&place.project, filter)));
    let mut items = Vec::new();
    let mut notes = Vec::new();
    let mut seen = HashSet::new();
    let mut any_ok = false;
    for (place, reply) in unique.into_iter().zip(replies) {
        match reply {
            Ok(set) => {
                any_ok = true;
                notes.extend(set.notes);
                for item in set.items {
                    let key = (item.org.to_lowercase(), item.id);
                    if seen.insert(key) {
                        items.push(item);
                    }
                }
            }
            Err(error) => notes.push(format!("{} / {}: {error}", place.org, place.project)),
        }
    }
    if !any_ok {
        return Err(notes.join("; "));
    }
    items.sort_by(|a, b| b.changed.cmp(&a.changed));
    if items.len() >= RESULT_LIMIT {
        notes.push(format!("showing only the first {RESULT_LIMIT} results"));
    }
    let rows = items.iter().map(|item| (item.id, None)).collect();
    Ok(ItemSet { rows, items, reader: String::new(), notes })
}
