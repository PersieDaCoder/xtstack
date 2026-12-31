use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::accounts::credentials::{Connection, Import};
use crate::accounts::session::{BASE, Session, sessions};
use crate::ado_http::client::{AdoError, ErrorKind, Transport, segment};
use crate::ado_http::read_helpers::{PAGE, PROJECTS_KEPT, WORK, is_expected, is_refused, is_routed, list, number, par_map, text};
use crate::data::live_pulse::reader;
use crate::model::{Hours, WorkItem};
use crate::work_items::sync_items;

const ITEMS_KEPT: Duration = Duration::from_secs(10 * 60);
pub(crate) const WORK_ITEM_LIMIT: usize = 500;

pub(crate) const MINE: &str = "SELECT [System.Id] FROM WorkItems WHERE [System.TeamProject] = @project \
AND [System.AssignedTo] = @Me AND [System.State] NOT IN ('Closed', 'Removed') ORDER BY [System.ChangedDate] DESC";

pub(crate) const RECENT: &str = "SELECT [System.Id] FROM WorkItems WHERE [System.TeamProject] = @project \
ORDER BY [System.ChangedDate] DESC";

pub(crate) const FIELDS: [&str; 17] = [
    "System.WorkItemType",
    "System.Title",
    "System.State",
    "System.TeamProject",
    "System.AssignedTo",
    "System.IterationPath",
    "System.AreaPath",
    "System.Tags",
    "Microsoft.VSTS.Common.Priority",
    "System.CreatedDate",
    "System.ChangedDate",
    "System.Description",
    "Microsoft.VSTS.Common.AcceptanceCriteria",
    "Microsoft.VSTS.Scheduling.RemainingWork",
    "Microsoft.VSTS.Scheduling.OriginalEstimate",
    "Microsoft.VSTS.Scheduling.StartDate",
    "Microsoft.VSTS.Scheduling.FinishDate",
];

/// User-entered filter for finding work items across configured projects.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TaskFilter {
    pub assignees: Vec<String>,
    pub tags: Vec<String>,
    pub states: Vec<String>,
    pub kinds: Vec<String>,
    pub text: String,
}

/// True when the category is empty, or when any selected value matches. Values inside one
/// category are ORed together; callers AND the categories together.
fn any_value_matches<'a>(values: impl IntoIterator<Item = &'a str>, want: impl Fn(&str) -> bool) -> bool {
    let mut any = false;
    for value in values {
        let value = value.trim();
        if value.is_empty() {
            continue;
        }
        any = true;
        if want(value) {
            return true;
        }
    }
    !any
}

impl TaskFilter {
    pub fn is_empty(&self) -> bool {
        let blank = |values: &[String]| values.iter().all(|value| value.trim().is_empty());
        blank(&self.assignees) && blank(&self.tags) && blank(&self.states) && blank(&self.kinds) && self.text.trim().is_empty()
    }

    /// Local matching used by the demo data and tests.
    pub fn matches(&self, item: &WorkItem) -> bool {
        let has = |value: &str, wanted: &str| value.to_lowercase().contains(&wanted.trim().to_lowercase());
        let item_tags: Vec<&str> = item.tags.split(';').map(str::trim).filter(|tag| !tag.is_empty()).collect();
        let tag_values = self.tags.iter().flat_map(|tag| tag.split(';'));
        any_value_matches(self.assignees.iter().map(String::as_str), |wanted| has(&item.assigned_to, wanted))
            && any_value_matches(tag_values, |wanted| item_tags.iter().any(|tag| has(tag, wanted)))
            && any_value_matches(self.states.iter().map(String::as_str), |wanted| has(&item.state, wanted))
            && any_value_matches(self.kinds.iter().map(String::as_str), |wanted| has(&item.kind, wanted))
            && (self.text.trim().is_empty() || has(&item.title, &self.text))
    }
}

pub(crate) fn wiql(session: &Session, query: &str, top: usize) -> Result<Vec<u64>, AdoError> {
    let connection = session.connection;
    let url = format!("{BASE}/{}/{}/_apis/wit/wiql?$top={top}&api-version=7.1", connection.org, segment(&connection.project));
    let reply = session.client.post_read(&url, &json!({ "query": query }), "query work items", WORK)?;
    Ok(list(&reply, "workItems").iter().filter_map(|w| w.get("id")?.as_u64()).collect())
}

pub(crate) fn batch(session: &Session, ids: &[u64], fields: &[&str], operation: &'static str) -> Result<Vec<Value>, AdoError> {
    batch_with(session, ids, "fields", &json!(fields), operation)
}

fn batch_with(session: &Session, ids: &[u64], key: &str, ask: &Value, operation: &'static str) -> Result<Vec<Value>, AdoError> {
    let url = format!("{BASE}/{}/_apis/wit/workitemsbatch?api-version=7.1", session.connection.org);
    let mut items = Vec::new();
    for chunk in ids.chunks(PAGE) {
        let mut body = json!({ "ids": chunk, "errorPolicy": "omit" });
        body[key] = ask.clone();
        let mut reply = session.client.post_read(&url, &body, operation, WORK)?;
        if let Some(Value::Array(values)) = reply.get_mut("value").map(Value::take) {
            items.extend(values.into_iter().filter(|v| !v.is_null()));
        }
    }
    Ok(items)
}

type Held = HashMap<u64, (Instant, Arc<Value>)>;

pub(crate) struct Items {
    pub(crate) values: Vec<Arc<Value>>,
    /// The fields arrived, the links did not.
    pub(crate) links_failed: Option<AdoError>,
}

/// Work items in the order of `ids`, with their links when `links` is set. An item read a short time
/// ago is only read again when its revision moved, so a quiet list costs one small request instead of
/// every field of every item.
pub(crate) fn current_items(
    session: &Session,
    ids: &[u64],
    fields: &[&str],
    links: bool,
    operation: &'static str,
) -> Result<Items, AdoError> {
    let topic = if links { "linked items" } else { "items" };
    let project = session.connection.project.as_str();
    let held = session.client.recall::<Held>(topic, project);
    let known = |id: &u64| held.as_ref()?.get(id).filter(|(at, _)| at.elapsed() < ITEMS_KEPT);
    let check: Vec<u64> = ids.iter().copied().filter(|id| known(id).is_some()).collect();
    let revisions: HashMap<u64, u64> = batch(session, &check, &["System.Rev"], operation)?
        .iter()
        .filter_map(|v| Some((v.get("id")?.as_u64()?, v.get("rev")?.as_u64()?)))
        .collect();
    let mut found = Held::with_capacity(ids.len());
    let mut wanted = Vec::new();
    for id in ids {
        match known(id) {
            Some(entry) if revisions.get(id).is_some_and(|rev| entry.1.get("rev").and_then(Value::as_u64) == Some(*rev)) => {
                found.insert(*id, entry.clone());
            }
            // Asked about and not answered: it was deleted or is hidden now.
            Some(_) if !revisions.contains_key(id) => {}
            _ => wanted.push(*id),
        }
    }
    let mut read = batch(session, &wanted, fields, operation)?;
    let mut links_failed = None;
    if links {
        match batch_with(session, &wanted, "$expand", &json!("Relations"), "read links of work items") {
            Ok(linked) => {
                let mut relations: HashMap<u64, Value> =
                    linked.into_iter().filter_map(|mut v| Some((v.get("id")?.as_u64()?, v.get_mut("relations")?.take()))).collect();
                for value in &mut read {
                    if let Some(found) = value.get("id").and_then(Value::as_u64).and_then(|id| relations.remove(&id)) {
                        value["relations"] = found;
                    }
                }
            }
            Err(error) => links_failed = Some(error),
        }
    }
    let now = Instant::now();
    for value in read {
        if let Some(id) = value.get("id").and_then(Value::as_u64) {
            found.insert(id, (now, Arc::new(value)));
        }
    }
    let values = ids.iter().filter_map(|id| Some(found.get(id)?.1.clone())).collect();
    // Without the links the answer is not complete: read it all again the next time.
    if links_failed.is_none() {
        session.client.remember(topic, project, ITEMS_KEPT, found);
    }
    Ok(Items { values, links_failed })
}

pub(crate) fn work_item(session: &Session, value: &Value) -> Option<WorkItem> {
    let empty = Value::Null;
    let fields = value.get("fields").unwrap_or(&empty);
    let field = |name: &str| fields.get(name).and_then(Value::as_str).unwrap_or_default().to_string();
    let hours = |name: &str| fields.get(name).and_then(Value::as_f64).and_then(|n| Hours::new(n.max(0.0)));
    let date = |name: &str| fields.get(name).and_then(Value::as_str).map(str::to_string);
    let assigned = fields.get("System.AssignedTo");
    let project = field("System.TeamProject");
    Some(WorkItem {
        org: session.connection.org.clone(),
        project: if project.is_empty() { session.connection.project.clone() } else { project },
        account: session.identity.sign_in_name.clone(),
        id: number(value, "/id")?,
        rev: number(value, "/rev").unwrap_or_default(),
        kind: field("System.WorkItemType"),
        title: field("System.Title"),
        state: field("System.State"),
        assigned_to: assigned.and_then(|a| a.as_str().or_else(|| a.get("displayName")?.as_str())).unwrap_or_default().to_string(),
        iteration: field("System.IterationPath"),
        area: field("System.AreaPath"),
        tags: field("System.Tags"),
        priority: number(fields, "/Microsoft.VSTS.Common.Priority"),
        created: field("System.CreatedDate"),
        changed: field("System.ChangedDate"),
        description_html: field("System.Description"),
        acceptance_html: field("Microsoft.VSTS.Common.AcceptanceCriteria"),
        remaining_work: hours("Microsoft.VSTS.Scheduling.RemainingWork"),
        original_estimate: hours("Microsoft.VSTS.Scheduling.OriginalEstimate"),
        start_date: date("Microsoft.VSTS.Scheduling.StartDate"),
        finish_date: date("Microsoft.VSTS.Scheduling.FinishDate"),
    })
}

pub(crate) fn my_work_items(session: &Session) -> (Vec<WorkItem>, Vec<AdoError>) {
    let followed = sync_items::follow(session);
    let ids = match sync_items::wiql_since(session, followed.as_ref(), MINE, "", WORK_ITEM_LIMIT) {
        Ok(ids) => ids,
        Err(error) => return (Vec::new(), vec![error]),
    };
    let mut errors = Vec::new();
    if ids.len() >= WORK_ITEM_LIMIT {
        let hint = format!("showing only the {WORK_ITEM_LIMIT} most recently changed items");
        errors.push(session.client.error(ErrorKind::Unexpected, "query work items", hint));
    }
    let mut fields = FIELDS.to_vec();
    if followed.is_some() {
        // The fields of Home too, so that both share one kept copy of an item.
        fields.extend(["System.CommentCount", "Microsoft.VSTS.Common.StateChangeDate"]);
        match sync_items::batch_since(session, followed.as_ref(), &ids, &fields, "read work items") {
            Ok(values) => (values.iter().filter_map(|v| work_item(session, v)).collect(), errors),
            Err(error) => {
                errors.push(error);
                (Vec::new(), errors)
            }
        }
    } else {
        match current_items(session, &ids, &FIELDS, false, "read work items") {
            Ok(items) => (items.values.iter().filter_map(|v| work_item(session, v)).collect(), errors),
            Err(error) => {
                errors.push(error);
                (Vec::new(), errors)
            }
        }
    }
}

pub(crate) fn projects(session: &Session) -> Result<Vec<String>, AdoError> {
    session.client.remembered("projects", "", PROJECTS_KEPT, || {
        let url = format!("{BASE}/{}/_apis/projects?$top={PAGE}&api-version=7.1", session.connection.org);
        let reply = session.client.get_json(&url, "list projects", "Project and Team (read)")?;
        Ok(list(&reply, "value").iter().map(|p| text(p, "/name")).filter(|n| !n.is_empty()).collect())
    })
}

/// The work item lists of the readers that answered.
#[derive(Clone, Debug, Default)]
pub struct ItemLists {
    pub items: Vec<WorkItem>,
    /// Organization and project of each list that did not come. An empty project is all of the organization.
    pub missing: Vec<(String, String)>,
    /// Worth another try soon. Not after a refusal.
    pub again: bool,
}

/// Only the work items, for a few requests. The readers in `skip` are left alone, see [`reader`].
pub fn load_items_with(transport: &dyn Transport, found: &Import, skip: &[String]) -> ItemLists {
    let mut out = ItemLists::default();
    let (held, connections): (Vec<&Connection>, Vec<&Connection>) =
        found.connections.iter().partition(|c| skip.contains(&reader(&c.org, &c.key)));
    let mut errors = Vec::new();
    let sessions = sessions(transport, &connections, &mut errors);
    out.again = errors.iter().any(|e| !is_refused(e));
    let place = |c: &Connection| (c.org.clone(), c.project.clone());
    let signed = |c: &Connection| sessions.iter().any(|s| std::ptr::eq(s.connection, c));
    out.missing.extend(held.into_iter().chain(connections.iter().copied().filter(|c| !signed(c))).map(place));
    let mut seen = HashSet::new();
    for (session, (items, failed)) in sessions.iter().zip(par_map(&sessions, my_work_items)) {
        let quiet = !is_routed(&found.routes, session, false);
        // With items, `Unexpected` only says that the list was cut at its limit.
        let failed: Vec<&AdoError> =
            failed.iter().filter(|e| (!quiet || !is_expected(e)) && (e.kind != ErrorKind::Unexpected || items.is_empty())).collect();
        if !failed.is_empty() {
            out.missing.push(place(session.connection));
            out.again |= failed.iter().any(|e| !is_refused(e));
        }
        out.items.extend(items.into_iter().filter(|w| seen.insert((w.org.to_lowercase(), w.id))));
    }
    out.items.sort_by(|a, b| b.changed.cmp(&a.changed));
    out
}
