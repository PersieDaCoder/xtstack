use std::collections::{HashMap, HashSet};

use serde_json::{Value, json};

use crate::accounts::credentials::Import;
use crate::accounts::session::Session;
use crate::ado_http::client::{AdoError, Transport, segment};
use crate::ado_http::read_helpers::{WORK, list, number, par_map, text};
use crate::model::{ItemSet, Project, QueryTree, SavedQuery, WorkItem};
use crate::sprint::read_sprints::{RESULT_LIMIT, Readers, base, links, notes, read_items, read_teams};
use crate::work_items::read_item_lists::TaskFilter;

const FOLDER_READS: usize = 40;
const RUN: &str = "run query";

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

pub fn run_query_with(
    transport: &dyn Transport,
    found: Import,
    place: &Project,
    team: Option<&str>,
    query: &str,
) -> Result<ItemSet, String> {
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

pub fn load_filter_tasks_with(
    transport: &dyn Transport,
    found: Import,
    places: &[Project],
    filter: &TaskFilter,
) -> Result<ItemSet, String> {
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
