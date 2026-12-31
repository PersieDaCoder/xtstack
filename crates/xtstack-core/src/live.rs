use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::accounts::Place;
use crate::client::{AdoError, Client, ErrorKind, Transport, segment};
use crate::credentials::{Connection, Import};
use crate::model::{
    Account, Area, ChangedFile, Comment, Fault, Hours, PrDetail, PrStatus, Project, PullRequest, Side, Snapshot, Thread, ThreadStatus, Vote,
    WorkItem,
};

mod check;
mod find;
mod form;
mod home;
mod hub;
mod item;
mod pull;
mod pulse;
mod read;
mod sync;

pub use check::{Verdict, projects_with_pull_requests, verify_with};
pub use hub::{
    Reply, Request, answer_with, load_filter_tasks_with, load_queries_with, load_sprint_items_with, load_sprints_with, run_query_with,
};
pub use find::{
    Link, Matches, Remote, branch_item, load_any_with, load_boards_with, load_changed_with, load_mentions_with, parse_link, parse_remote, search_items_with,
};
pub use form::{
    load_areas_with, load_avatar_with, load_file_with, load_form_with, load_iterations_with, load_kind_with, load_kinds_with, load_people_with, load_tags_with,
};
pub use home::{HomeAsk, HomeLoad, load_home_with};
pub use pulse::{Pulse, PulseAsk, Talked, Trouble, load_pulse_with, reader};
pub use item::load_item_detail_with;
pub use pull::web_of;
pub use pull::{
    load_branches_with, load_builds_with, load_compare_with, load_contributors_with, load_overview_with, load_repos_with,
};
pub use read::{Data, Read, read_with};
pub(crate) use form::{item_comment, person, plain, raw_item, stored_as_markdown};
pub(crate) use pull::{
    checks as read_checks, iterations as read_iterations, pr_status, raw_pr, status_name, strategies as read_strategies, threads_of, web,
};

pub(crate) const BASE: &str = "https://dev.azure.com";
pub(crate) const PAGE: usize = 200;
const PAGES: usize = 5;
/// Azure DevOps answers in about 200 ms however small the read is, so the lists wait for round trips, not for data.
pub(crate) const WIDTH: usize = 24;
const IDENTITY_KEPT: Duration = Duration::from_secs(60 * 60);
const PROJECTS_KEPT: Duration = Duration::from_secs(10 * 60);
const KINDS_KEPT: Duration = Duration::from_secs(60 * 60);
const ITEMS_KEPT: Duration = Duration::from_secs(10 * 60);
const WORK_ITEM_LIMIT: usize = 500;
pub(crate) const WORK: &str = "Work Items (read)";
pub(crate) const CODE: &str = "Code (read)";
const ANY: &str = "Identity (read)";
const MINE: &str = "SELECT [System.Id] FROM WorkItems WHERE [System.TeamProject] = @project \
AND [System.AssignedTo] = @Me AND [System.State] NOT IN ('Closed', 'Removed') ORDER BY [System.ChangedDate] DESC";
const RECENT: &str = "SELECT [System.Id] FROM WorkItems WHERE [System.TeamProject] = @project \
ORDER BY [System.ChangedDate] DESC";
const FIELDS: [&str; 17] = [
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

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub max_files: usize,
    pub max_file_bytes: u64,
    pub max_total_bytes: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self { max_files: 300, max_file_bytes: 512 * 1024, max_total_bytes: 20 * 1024 * 1024 }
    }
}

pub(crate) fn par_map<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let done: Mutex<Vec<(usize, R)>> = Mutex::new(Vec::with_capacity(items.len()));
    std::thread::scope(|scope| {
        for _ in 0..WIDTH.min(items.len()) {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(item) = items.get(index) else { break };
                    let result = f(item);
                    done.lock().unwrap_or_else(|e| e.into_inner()).push((index, result));
                }
            });
        }
    });
    let mut done = done.into_inner().unwrap_or_else(|e| e.into_inner());
    done.sort_by_key(|entry| entry.0);
    done.into_iter().map(|entry| entry.1).collect()
}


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

#[derive(Clone)]
pub(crate) struct Identity {
    pub(crate) id: String,
    pub(crate) sign_in_name: String,
    pub(crate) display_name: String,
}

pub(crate) struct Session<'a> {
    pub(crate) connection: &'a Connection,
    pub(crate) identity: Identity,
    pub(crate) client: Client<'a>,
}

pub(crate) fn text(value: &Value, path: &str) -> String {
    value.pointer(path).and_then(Value::as_str).unwrap_or_default().to_string()
}

pub(crate) fn number(value: &Value, path: &str) -> Option<u32> {
    value.pointer(path).and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok())
}

pub(crate) fn list<'v>(value: &'v Value, key: &str) -> &'v [Value] {
    value.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default()
}

fn client<'a>(transport: &'a dyn Transport, connection: &'a Connection) -> Client<'a> {
    let label = format!("PAT `{}`", connection.key);
    Client::new(transport, &connection.token, &connection.org, &label).with_key(&connection.key)
}

/// Asks Azure DevOps who the PAT is. Use this where the answer decides a write or checks the PAT itself.
pub(crate) fn sign_in<'a>(transport: &'a dyn Transport, connection: &'a Connection) -> Result<Session<'a>, AdoError> {
    sign_in_by(client(transport, connection), connection)
}

fn sign_in_by<'a>(client: Client<'a>, connection: &'a Connection) -> Result<Session<'a>, AdoError> {
    let identity = identify(&client, connection)?;
    client.remember("identity", "", IDENTITY_KEPT, identity.clone());
    let client = client.with_account(&identity.sign_in_name);
    Ok(Session { connection, identity, client })
}

/// For reads: who a PAT is does not change, so ask once and remember.
fn known_sign_in<'a>(client: Client<'a>, connection: &'a Connection) -> Result<Session<'a>, AdoError> {
    let Some(identity) = client.recall::<Identity>("identity", "") else { return sign_in_by(client, connection) };
    let identity = Identity::clone(&identity);
    let client = client.with_account(&identity.sign_in_name);
    Ok(Session { connection, identity, client })
}

fn identify(client: &Client, connection: &Connection) -> Result<Identity, AdoError> {
    let url = format!("{BASE}/{}/_apis/connectionData?api-version=7.1-preview", connection.org);
    let data = client.get_json(&url, "read identity", ANY)?;
    let id = text(&data, "/authenticatedUser/id");
    let display_name = text(&data, "/authenticatedUser/providerDisplayName");
    if id.is_empty() || id.starts_with("aaaaaaaa-aaaa") || display_name == "Anonymous" {
        let hint = "not signed in (anonymous identity); replace the PAT".to_string();
        return Err(client.error(ErrorKind::NotSignedIn, "read identity", hint));
    }
    let account = text(&data, "/authenticatedUser/properties/Account/$value");
    let sign_in_name = if account.is_empty() { display_name.clone() } else { account };
    Ok(Identity { id, sign_in_name, display_name })
}

pub(crate) fn sessions<'a>(
    transport: &'a dyn Transport,
    connections: &[&'a Connection],
    errors: &mut Vec<AdoError>,
) -> Vec<Session<'a>> {
    sessions_by(&|connection| client(transport, connection), connections, errors)
}

/// `client` makes the client of each connection, also for the sign-in.
fn sessions_by<'a>(client: &(dyn Fn(&'a Connection) -> Client<'a> + Sync), connections: &[&'a Connection], errors: &mut Vec<AdoError>) -> Vec<Session<'a>> {
    let same = |a: &Connection, b: &Connection| a.org.eq_ignore_ascii_case(&b.org) && a.token == b.token;
    let mut once: Vec<&'a Connection> = Vec::new();
    for connection in connections {
        if !once.iter().any(|c| same(c, connection)) {
            once.push(connection);
        }
    }
    let mut known = Vec::new();
    for result in par_map(&once, |connection| known_sign_in(client(connection), connection)) {
        match result {
            Ok(session) => known.push(session),
            Err(error) => errors.push(error),
        }
    }
    connections
        .iter()
        .filter_map(|connection| {
            let identity = known.iter().find(|s| same(s.connection, connection))?.identity.clone();
            let client = client(connection).with_account(&identity.sign_in_name);
            Some(Session { connection, identity, client })
        })
        .collect()
}

pub(crate) fn one_per_pat(sessions: &mut Vec<Session>) {
    let mut seen: Vec<&Connection> = Vec::new();
    sessions.retain(|s| {
        let new = !seen.iter().any(|c| c.org.eq_ignore_ascii_case(&s.connection.org) && c.token == s.connection.token);
        seen.push(s.connection);
        new
    });
}

pub(crate) fn is_routed(routes: &[Place], session: &Session, code: bool) -> bool {
    let Some(place) = routes.iter().find(|p| p.is(&session.connection.org, &session.connection.project)) else { return true };
    let account = if code { &place.code } else { &place.work };
    account.as_ref().is_some_and(|a| a.eq_ignore_ascii_case(&session.identity.sign_in_name))
}

pub(crate) fn is_expected(error: &AdoError) -> bool {
    matches!(error.kind, ErrorKind::Unauthorized | ErrorKind::Forbidden | ErrorKind::NotFound)
}

pub(crate) fn wiql(session: &Session, query: &str, top: usize) -> Result<Vec<u64>, AdoError> {
    let connection = session.connection;
    let url = format!(
        "{BASE}/{}/{}/_apis/wit/wiql?$top={top}&api-version=7.1",
        connection.org,
        segment(&connection.project)
    );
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
                let mut relations: HashMap<u64, Value> = linked
                    .into_iter()
                    .filter_map(|mut v| Some((v.get("id")?.as_u64()?, v.get_mut("relations")?.take())))
                    .collect();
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
        assigned_to: assigned
            .and_then(|a| a.as_str().or_else(|| a.get("displayName")?.as_str()))
            .unwrap_or_default()
            .to_string(),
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

fn my_work_items(session: &Session) -> (Vec<WorkItem>, Vec<AdoError>) {
    let followed = sync::follow(session);
    let ids = match sync::wiql_since(session, followed.as_ref(), MINE, "", WORK_ITEM_LIMIT) {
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
        match sync::batch_since(session, followed.as_ref(), &ids, &fields, "read work items") {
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

fn projects(session: &Session) -> Result<Vec<String>, AdoError> {
    session.client.remembered("projects", "", PROJECTS_KEPT, || {
        let url = format!("{BASE}/{}/_apis/projects?$top={PAGE}&api-version=7.1", session.connection.org);
        let reply = session.client.get_json(&url, "list projects", "Project and Team (read)")?;
        Ok(list(&reply, "value").iter().map(|p| text(p, "/name")).filter(|n| !n.is_empty()).collect())
    })
}

fn pull_requests_in_status(
    session: &Session,
    project: Option<&str>,
    id: &str,
    role: &str,
    status: &str,
) -> Result<Vec<Value>, AdoError> {
    let scope = project.map(|p| format!("/{}", segment(p))).unwrap_or_default();
    let mut found = Vec::new();
    for page in 0..PAGES {
        let url = format!(
            "{BASE}/{}{scope}/_apis/git/pullrequests?searchCriteria.status={status}&searchCriteria.{role}={}\
             &$top={PAGE}&$skip={}&api-version=7.1",
            session.connection.org,
            segment(id),
            page * PAGE
        );
        let mut reply = session.client.get_json(&url, "list pull requests", CODE)?;
        let Some(Value::Array(values)) = reply.get_mut("value").map(Value::take) else { break };
        let more = values.len() >= PAGE;
        found.extend(values);
        if !more {
            break;
        }
    }
    Ok(found)
}

fn pull_requests_in(session: &Session, project: Option<&str>, id: &str, role: &str) -> Result<Vec<Value>, AdoError> {
    pull_requests_in_status(session, project, id, role, "active")
}

fn all_pull_requests_in(session: &Session, project: Option<&str>, id: &str, role: &str) -> Result<Vec<Value>, AdoError> {
    pull_requests_in_status(session, project, id, role, "all")
}

fn completed_pull_requests_in(session: &Session, project: Option<&str>, id: &str, role: &str) -> Result<Vec<Value>, AdoError> {
    let scope = project.map(|p| format!("/{}", segment(p))).unwrap_or_default();
    let url = format!(
        "{BASE}/{}{scope}/_apis/git/pullrequests?searchCriteria.status=completed&searchCriteria.{role}={}\
         &$top=100&api-version=7.1",
        session.connection.org,
        segment(id)
    );
    let reply = session.client.get_json(&url, "list completed pull requests", CODE)?;
    Ok(list(&reply, "value").to_vec())
}

type PrRead = fn(&Session, Option<&str>, &str, &str) -> Result<Vec<Value>, AdoError>;

fn gather_pull_requests(session: &Session, ids: &[&str], only: &[String], read: PrRead) -> (Vec<Value>, Vec<AdoError>) {
    // One list of the organization answers for every project. Ask project by project only if it is refused.
    if only.len() != 1 {
        let asks: Vec<(Option<&str>, &str, &str)> =
            ids.iter().flat_map(|id| ["reviewerId", "creatorId"].map(|role| (None, *id, role))).collect();
        let replies = par_map(&asks, |(target, id, role)| read(session, *target, id, role));
        if replies.iter().all(Result::is_ok) {
            let mut found: Vec<Value> = replies.into_iter().flat_map(|reply| reply.unwrap_or_default()).collect();
            let wanted = |v: &Value| only.iter().any(|p| text(v, "/repository/project/name").eq_ignore_ascii_case(p));
            found.retain(|v| only.is_empty() || wanted(v));
            return (found, Vec::new());
        }
    }
    let names = if only.is_empty() { projects(session).unwrap_or_default() } else { only.to_vec() };
    let targets: Vec<Option<&str>> =
        if names.is_empty() { vec![None] } else { names.iter().map(|n| Some(n.as_str())).collect() };
    let asks: Vec<(Option<&str>, &str, &str)> = targets
        .iter()
        .flat_map(|target| ids.iter().flat_map(move |id| ["reviewerId", "creatorId"].map(|role| (*target, *id, role))))
        .collect();
    let mut replies = par_map(&asks, |(target, id, role)| read(session, *target, id, role)).into_iter();
    let mut found = Vec::new();
    let mut errors = Vec::new();
    for target in &targets {
        // One project that fails gives one error and none of its rows.
        match replies.by_ref().take(ids.len() * 2).collect::<Vec<_>>().into_iter().collect::<Result<Vec<_>, _>>() {
            Ok(values) => found.extend(values.into_iter().flatten()),
            Err(error) => errors.push(AdoError { target: target.unwrap_or_default().into(), ..error }),
        }
    }
    if errors.len() == targets.len() && errors.windows(2).all(|w| w[0].kind == w[1].kind) {
        errors.truncate(1);
        errors.iter_mut().for_each(|e| e.target = "".into());
    }
    (found, errors)
}

fn my_pull_requests(session: &Session, ids: &[&str], only: &[String]) -> (Vec<Value>, Vec<AdoError>) {
    gather_pull_requests(session, ids, only, pull_requests_in)
}

fn all_pull_requests(session: &Session, ids: &[&str], only: &[String]) -> (Vec<Value>, Vec<AdoError>) {
    gather_pull_requests(session, ids, only, all_pull_requests_in)
}

fn my_completed_pull_requests(session: &Session, ids: &[&str], only: &[String]) -> (Vec<Value>, Vec<AdoError>) {
    gather_pull_requests(session, ids, only, completed_pull_requests_in)
}

pub(crate) fn vote(value: i64) -> Vote {
    match value {
        10 => Vote::Approved,
        5 => Vote::ApprovedWithSuggestions,
        -5 => Vote::Waiting,
        -10 => Vote::Rejected,
        _ => Vote::NoVote,
    }
}

fn keep_later(latest: &mut String, candidate: &str) {
    if candidate.is_empty() {
        return;
    }
    let newer = match (crate::dates::millis(latest), crate::dates::millis(candidate)) {
        (Some(have), Some(want)) => want > have,
        (None, Some(_)) => true,
        _ => latest.is_empty(),
    };
    if newer {
        *latest = candidate.to_owned();
    }
}

fn pull_request(value: &Value, sessions: &[&Session], finder: &Session) -> Option<PullRequest> {
    let reviewers = list(value, "reviewers");
    let reviewer = sessions.iter().find_map(|s| {
        reviewers
            .iter()
            .find(|r| text(r, "/id").eq_ignore_ascii_case(&s.identity.id))
            .map(|r| (*s, r))
    });
    let creator = text(value, "/createdBy/id");
    let author = sessions.iter().find(|s| s.identity.id.eq_ignore_ascii_case(&creator)).copied();
    let account = reviewer.map(|r| r.0).or(author).unwrap_or(finder);
    let branch = |path: &str| {
        let name = text(value, path);
        name.strip_prefix("refs/heads/").map(str::to_string).unwrap_or(name)
    };
    let created = text(value, "/creationDate");
    let mut updated = String::new();
    for path in ["/lastUpdatedDate", "/closedDate"] {
        keep_later(&mut updated, &text(value, path));
    }
    keep_later(&mut updated, &created);
    Some(PullRequest {
        org: finder.connection.org.clone(),
        project: text(value, "/repository/project/name"),
        repo: text(value, "/repository/name"),
        account: account.identity.sign_in_name.clone(),
        id: number(value, "/pullRequestId")?,
        title: text(value, "/title"),
        author: text(value, "/createdBy/displayName"),
        source_branch: branch("/sourceRefName"),
        target_branch: branch("/targetRefName"),
        created,
        updated,
        status: pr_status(value),
        draft: value.get("isDraft").and_then(Value::as_bool).unwrap_or_default(),
        auto_complete: value.get("autoCompleteSetBy").is_some_and(Value::is_object),
        my_vote: reviewer.map(|r| vote(r.1.get("vote").and_then(Value::as_i64).unwrap_or_default())),
        required: reviewer.and_then(|r| r.1.get("isRequired")?.as_bool()).unwrap_or_default(),
        conflicts: text(value, "/mergeStatus") == "conflicts",
        open_threads: 0,
        threads_loaded: false,
        main_contributor: String::new(),
        main_contributor_commits: 0,
        contributors_loaded: false,
    })
}

pub(crate) fn pr_url(org: &str, project: &str, repo: &str) -> String {
    format!("{BASE}/{org}/{}/_apis/git/repositories/{}", segment(project), segment(repo))
}

pub(crate) fn status(name: &str) -> ThreadStatus {
    match name {
        "active" => ThreadStatus::Active,
        "fixed" => ThreadStatus::Fixed,
        "wontFix" => ThreadStatus::WontFix,
        "byDesign" => ThreadStatus::ByDesign,
        "pending" => ThreadStatus::Pending,
        _ => ThreadStatus::Closed,
    }
}

fn thread(value: &Value) -> Option<Thread> {
    let deleted = |v: &Value| v.get("isDeleted").and_then(Value::as_bool).unwrap_or_default();
    if deleted(value) {
        return None;
    }
    let comments: Vec<Comment> = list(value, "comments")
        .iter()
        .filter(|c| !deleted(c) && text(c, "/commentType") != "system")
        .map(|c| Comment {
            author: text(c, "/author/displayName"),
            body: text(c, "/content"),
            when: text(c, "/publishedDate"),
        })
        .collect();
    if comments.is_empty() {
        return None;
    }
    let right = number(value, "/threadContext/rightFileStart/line");
    let left = number(value, "/threadContext/leftFileStart/line");
    let path = value.pointer("/threadContext/filePath").and_then(Value::as_str);
    Some(Thread {
        id: number(value, "/id")?,
        path: path.map(|p| p.trim_start_matches('/').to_string()),
        side: if right.is_none() && left.is_some() { Side::Old } else { Side::New },
        line: right.or(left),
        status: status(&text(value, "/status")),
        comments,
    })
}

fn open_threads(threads: &[Thread]) -> u32 {
    threads.iter().filter(|t| matches!(t.status, ThreadStatus::Active | ThreadStatus::Pending)).count() as u32
}

fn threads_with_activity(client: &Client, url: &str) -> Result<(Vec<Thread>, String), AdoError> {
    let reply = client.get_json(url, "read pull request threads", CODE)?;
    let deleted = |value: &Value| value.get("isDeleted").and_then(Value::as_bool).unwrap_or_default();
    let values = list(&reply, "value");
    let mut latest = String::new();
    for value in values {
        if deleted(value) {
            continue;
        }
        for path in ["/lastUpdatedDate", "/publishedDate"] {
            keep_later(&mut latest, &text(value, path));
        }
        for comment in list(value, "comments") {
            if !deleted(comment) {
                keep_later(&mut latest, &text(comment, "/publishedDate"));
            }
        }
    }
    Ok((values.iter().filter_map(thread).collect(), latest))
}

pub fn load_snapshot_with(transport: &dyn Transport, found: Import) -> (Snapshot, Vec<AdoError>) {
    load_snapshot_early(transport, found, None)
}

/// Who is signed in, and where.
fn signed_in(sessions: &[Session]) -> Snapshot {
    let mut snapshot = Snapshot::default();
    let mut known = HashSet::new();
    for session in sessions {
        if known.insert(session.identity.sign_in_name.to_lowercase()) {
            snapshot.accounts.push(Account {
                sign_in_name: session.identity.sign_in_name.clone(),
                display_name: session.identity.display_name.clone(),
            });
        }
        let project = Project {
            org: session.connection.org.clone(),
            project: session.connection.project.clone(),
            account: session.identity.sign_in_name.clone(),
        };
        if !project.project.is_empty() && !snapshot.projects.contains(&project) {
            snapshot.projects.push(project);
        }
    }
    snapshot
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
    let (held, connections): (Vec<&Connection>, Vec<&Connection>) = found.connections.iter().partition(|c| skip.contains(&reader(&c.org, &c.key)));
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
        let failed: Vec<&AdoError> = failed.iter().filter(|e| (!quiet || !is_expected(e)) && (e.kind != ErrorKind::Unexpected || items.is_empty())).collect();
        if !failed.is_empty() {
            out.missing.push(place(session.connection));
            out.again |= failed.iter().any(|e| !is_refused(e));
        }
        out.items.extend(items.into_iter().filter(|w| seen.insert((w.org.to_lowercase(), w.id))));
    }
    out.items.sort_by(|a, b| b.changed.cmp(&a.changed));
    out
}

fn is_refused(error: &AdoError) -> bool {
    is_expected(error) || error.kind == ErrorKind::NotSignedIn
}

/// Gives the lists to `early` as soon as they are here, before the threads of each pull request are read.
/// An active pull request then has `threads_loaded` off. `early` is not called when something failed.
pub fn load_snapshot_early(transport: &dyn Transport, found: Import, early: Option<&dyn Fn(Snapshot)>) -> (Snapshot, Vec<AdoError>) {
    let mut errors = Vec::new();
    let connections: Vec<&Connection> = found.connections.iter().collect();
    let sessions = sessions(transport, &connections, &mut errors);
    let signed = errors.len();
    let mut snapshot = signed_in(&sessions);

    let (work, readers, lists) = std::thread::scope(|scope| {
        let work = scope.spawn(|| par_map(&sessions, my_work_items));
        let (readers, lists) = pull_request_lists(&sessions, &found, &[my_pull_requests, my_completed_pull_requests]);
        (work.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)), readers, lists)
    });
    let mut seen = HashSet::new();
    for (session, (items, failed)) in sessions.iter().zip(work) {
        let quiet = !is_routed(&found.routes, session, false);
        errors.extend(failed.into_iter().filter(|e| !quiet || !is_expected(e)));
        snapshot
            .work_items
            .extend(items.into_iter().filter(|w| seen.insert((w.org.to_lowercase(), w.id))));
    }
    snapshot.work_items.sort_by(|a, b| b.changed.cmp(&a.changed));
    let listed_items = errors.len();

    let mut orgs: BTreeMap<String, Vec<&Session>> = BTreeMap::new();
    for session in &sessions {
        orgs.entry(session.connection.org.to_lowercase()).or_default().push(session);
    }
    let mut listed = HashSet::new();
    let mut pending: Vec<(PullRequest, String, &Session)> = Vec::new();
    for (session, (values, failed)) in readers.into_iter().zip(lists) {
        let quiet = !reads_code(&sessions, session, &found);
        errors.extend(failed.into_iter().filter(|e| !quiet || !is_expected(e)));
        let org = session.connection.org.to_lowercase();
        for value in &values {
            let Some(pr) = pull_request(value, &orgs[&org], session) else { continue };
            if listed.insert((org.clone(), pr.id)) {
                pending.push((pr, text(value, "/repository/id"), session));
            }
        }
    }
    let by_need = |a: &PullRequest, b: &PullRequest| b.required.cmp(&a.required).then_with(|| b.created.cmp(&a.created));
    if let Some(early) = early.filter(|_| errors.is_empty()) {
        let mut lists = snapshot.clone();
        lists.pull_requests = pending.iter().map(|(pr, ..)| PullRequest { threads_loaded: pr.status != PrStatus::Active, ..pr.clone() }).collect();
        lists.pull_requests.sort_by(by_need);
        lists.errors.clone_from(&found.problems);
        early(lists);
    }
    let counts = par_map(&pending, |(pr, repo_id, session)| {
        if pr.status != PrStatus::Active {
            return Ok((0, String::new()));
        }
        let repo = if repo_id.is_empty() { &pr.repo } else { repo_id };
        // The same address as Home uses, so that one read serves both. A name needs the project.
        let base = if repo_id.is_empty() {
            pr_url(&pr.org, &pr.project, repo)
        } else {
            format!("{BASE}/{}/_apis/git/repositories/{}", pr.org, segment(repo))
        };
        let url = format!("{base}/pullRequests/{}/threads?api-version=7.1", pr.id);
        threads_with_activity(&session.client, &url).map(|(threads, latest)| (open_threads(&threads), latest))
    });
    for ((mut pr, _, _), count) in pending.into_iter().zip(counts) {
        match count {
            Ok((count, latest)) => {
                pr.open_threads = count;
                pr.threads_loaded = true;
                keep_later(&mut pr.updated, &latest);
            }
            Err(error) => errors.push(AdoError { target: format!("PR {}", pr.id).into(), ..error }),
        }
        snapshot.pull_requests.push(pr);
    }
    snapshot.pull_requests.sort_by(by_need);

    snapshot.faults = errors
        .iter()
        .enumerate()
        .map(|(i, error)| Fault {
            org: error.org.to_string(),
            account: error.account.to_string(),
            area: if i < signed {
                Area::SignIn
            } else if i < listed_items {
                Area::Items
            } else {
                Area::Code
            },
            refused: matches!(error.kind, ErrorKind::NotSignedIn | ErrorKind::Unauthorized | ErrorKind::Forbidden),
            text: error.to_string(),
        })
        .collect();
    snapshot.errors = found.problems.into_iter().chain(errors.iter().map(AdoError::to_string)).collect();
    if let Some(cache) = transport.cache() {
        cache.save();
    }
    (snapshot, errors)
}

/// The sessions that use the same PAT on the same organization.
fn same_pat<'s, 'a>(sessions: &'s [Session<'a>], session: &Session) -> Vec<&'s Session<'a>> {
    let c = session.connection;
    sessions.iter().filter(|s| s.connection.org.eq_ignore_ascii_case(&c.org) && s.connection.token == c.token).collect()
}

fn reads_code(sessions: &[Session], session: &Session, found: &Import) -> bool {
    same_pat(sessions, session).into_iter().any(|s| is_routed(&found.routes, s, true))
}

type PrList = (Vec<Value>, Vec<AdoError>);
type ListRead = fn(&Session, &[&str], &[String]) -> PrList;

/// One reader for each PAT, and the pull requests that it lists.
fn pull_request_lists<'s, 'a>(sessions: &'s [Session<'a>], found: &Import, kinds: &[ListRead]) -> (Vec<&'s Session<'a>>, Vec<PrList>) {
    let mut readers: Vec<&Session> = Vec::new();
    for session in sessions {
        if !readers.iter().any(|r| r.connection.org.eq_ignore_ascii_case(&session.connection.org) && r.connection.token == session.connection.token) {
            readers.push(session);
        }
    }
    readers.sort_by_key(|s| !reads_code(sessions, s, found));
    let lists = par_map(&readers, |session| {
        let org = &session.connection.org;
        let mut ids: Vec<&str> = sessions.iter().filter(|s| s.connection.org.eq_ignore_ascii_case(org)).map(|s| s.identity.id.as_str()).collect();
        ids.sort_unstable();
        ids.dedup();
        let only: Vec<String> = if found.routes.is_empty() { Vec::new() } else { same_pat(sessions, session).iter().map(|s| s.connection.project.clone()).collect() };
        let (mut values, mut failed) = (Vec::new(), Vec::new());
        for (more, errors) in par_map(kinds, |read| read(session, &ids, &only)) {
            values.extend(more);
            failed.extend(errors);
        }
        (values, failed)
    });
    (readers, lists)
}

struct Change {
    path: String,
    old: Option<String>,
    new: Option<String>,
}

fn change(entry: &Value) -> Option<Change> {
    let item = entry.get("item")?;
    if item.get("isFolder").and_then(Value::as_bool).unwrap_or_default() {
        return None;
    }
    if matches!(text(item, "/gitObjectType").as_str(), "tree" | "commit") {
        return None;
    }
    let kind = text(entry, "/changeType").to_lowercase();
    let mut path = text(item, "/path");
    if path.is_empty() {
        path = text(entry, "/originalPath");
    }
    let sha = |key: &str| {
        let value = text(item, key);
        (value.len() >= 40 && value.chars().all(|c| c.is_ascii_hexdigit())).then_some(value)
    };
    let kinds: Vec<&str> = kind.split(',').map(str::trim).collect();
    let old = if kinds.contains(&"add") { None } else { sha("/originalObjectId") };
    let new = if kinds.contains(&"delete") { None } else { sha("/objectId") };
    let old = match old {
        None if kinds == ["rename"] => new.clone(),
        other => other,
    };
    Some(Change { path: path.trim_start_matches('/').to_string(), old, new })
}

enum Blob {
    Text(String),
    Binary,
    TooLarge,
    OverBudget,
    Failed(String),
}

fn files(client: &Client, base: &str, changes: &[Change], limits: Limits, notes: &mut Vec<String>) -> Vec<ChangedFile> {
    let mut shas: Vec<&str> =
        changes.iter().flat_map(|c| [c.old.as_deref(), c.new.as_deref()]).flatten().collect();
    shas.sort_unstable();
    shas.dedup();
    let total = AtomicU64::new(0);
    let blobs: HashMap<&str, Blob> = shas
        .iter()
        .copied()
        .zip(par_map(&shas, |sha| {
            if total.load(Ordering::Relaxed) >= limits.max_total_bytes {
                return Blob::OverBudget;
            }
            let url = format!("{base}/blobs/{sha}?$format=octetstream&api-version=7.1");
            match client.get_bytes(&url, "read file content", CODE, limits.max_file_bytes) {
                Ok(None) => Blob::TooLarge,
                Ok(Some(bytes)) => {
                    total.fetch_add(bytes.len() as u64, Ordering::Relaxed);
                    if bytes.contains(&0) {
                        Blob::Binary
                    } else {
                        String::from_utf8(bytes).map_or(Blob::Binary, Blob::Text)
                    }
                }
                Err(error) => Blob::Failed(error.to_string()),
            }
        }))
        .collect();
    changes
        .iter()
        .map(|change| {
            let mut problem = None;
            let mut side = |sha: &Option<String>| {
                let Some(sha) = sha else { return String::new() };
                match &blobs[sha.as_str()] {
                    Blob::Text(content) => return content.clone(),
                    Blob::Binary => problem = Some("binary file, not shown".to_string()),
                    Blob::TooLarge => {
                        problem = Some(format!("larger than {} KB, not shown", limits.max_file_bytes / 1024));
                    }
                    Blob::OverBudget => problem = Some("total size limit reached, not loaded".to_string()),
                    Blob::Failed(error) => problem = Some(error.clone()),
                }
                String::new()
            };
            let (mut old_text, mut new_text) = (side(&change.old), side(&change.new));
            if let Some(problem) = problem {
                notes.push(format!("{}: {problem}", change.path));
                old_text.clear();
                new_text.clear();
            }
            ChangedFile { path: change.path.clone(), old_text, new_text }
        })
        .collect()
}

fn changed_files(client: &Client, base: &str, id: u32, (from, last): (u32, u32), limits: Limits) -> Result<(Vec<ChangedFile>, Vec<String>), AdoError> {
    let mut notes = Vec::new();
    let mut changes = Vec::new();
    let mut skip = 0;
    loop {
        let url = format!(
            "{base}/pullRequests/{}/iterations/{last}/changes?$compareTo={from}&$top=2000&$skip={skip}&api-version=7.1",
            id
        );
        let reply = client.get_json(&url, "read changed files", CODE)?;
        changes.extend(list(&reply, "changeEntries").iter().filter_map(change));
        let next = reply.get("nextSkip").and_then(Value::as_u64).unwrap_or_default();
        if next <= skip || changes.len() > limits.max_files {
            break;
        }
        skip = next;
    }
    if changes.len() > limits.max_files {
        notes.push(format!("showing the first {} changed files; this pull request has more", limits.max_files));
        changes.truncate(limits.max_files);
    }
    Ok((files(client, base, &changes, limits, &mut notes), notes))
}

fn detail(session: &Session, pr: &PullRequest, range: Option<(u32, u32)>, limits: Limits) -> Result<PrDetail, AdoError> {
    let client = &session.client;
    let base = pr_url(&session.connection.org, &pr.project, &pr.repo);
    let url = format!("{base}/pullRequests/{}/iterations?api-version=7.1", pr.id);
    let iterations = client.get_json(&url, "read pull request iterations", CODE)?;
    let Some(last) = list(&iterations, "value").iter().filter_map(|i| number(i, "/id")).max() else {
        let hint = "the pull request has no iterations".to_string();
        return Err(client.error(ErrorKind::Unexpected, "read pull request iterations", hint));
    };

    let (from, last) = range.map_or((0, last), |(from, to)| (from, to.min(last)));

    let url = format!(
        "{base}/pullRequests/{}/threads?api-version=7.1&$iteration={last}&$baseIteration={from}",
        pr.id
    );
    let (read, talk) = std::thread::scope(|scope| {
        let talk = scope.spawn(|| threads_with_activity(client, &url));
        let read = changed_files(client, &base, pr.id, (from, last), limits);
        (read, talk.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)))
    });
    let (files, mut notes) = read?;
    let mut pr = pr.clone();
    let (threads, latest) = match talk {
        Ok((threads, latest)) => {
            pr.threads_loaded = true;
            (threads, latest)
        }
        Err(error) => {
            notes.push(error.to_string());
            (Vec::new(), String::new())
        }
    };
    pr.open_threads = open_threads(&threads);
    keep_later(&mut pr.updated, &latest);
    Ok(PrDetail { pr, files, threads, errors: notes, from, seen: last })
}

pub fn load_pr_detail_with(
    transport: &dyn Transport,
    found: Import,
    pr: &PullRequest,
    limits: Limits,
) -> Result<PrDetail, String> {
    pr_detail(transport, found, pr, None, limits)
}

fn pr_detail(
    transport: &dyn Transport,
    found: Import,
    pr: &PullRequest,
    range: Option<(u32, u32)>,
    limits: Limits,
) -> Result<PrDetail, String> {
    let connections: Vec<&Connection> =
        found.connections.iter().filter(|c| c.org.eq_ignore_ascii_case(&pr.org)).collect();
    if connections.is_empty() {
        return Err(format!("no PAT for organization {} (account {})", pr.org, pr.account));
    }
    let mut failures = Vec::new();
    let mut sessions = sessions(transport, &connections, &mut failures);
    sessions.sort_by_key(|s| (!s.identity.sign_in_name.eq_ignore_ascii_case(&pr.account), !is_routed(&found.routes, s, true)));
    one_per_pat(&mut sessions);
    for session in &sessions {
        match detail(session, pr, range, limits) {
            Ok(mut loaded) => {
                if !session.identity.sign_in_name.eq_ignore_ascii_case(&pr.account) {
                    let reader = &session.identity.sign_in_name;
                    loaded.errors.push(format!("read with {reader}; {} could not read it", pr.account));
                }
                return Ok(loaded);
            }
            Err(error) => failures.push(error),
        }
    }
    let reasons: Vec<String> = failures.iter().map(AdoError::to_string).collect();
    Err(format!("cannot read PR {} for {} on {}: {}", pr.id, pr.account, pr.org, reasons.join("; ")))
}

pub struct ConnectionProbe {
    pub key: String,
    pub org: String,
    pub identity: Result<(), AdoError>,
    pub my_items: Option<Result<usize, AdoError>>,
    pub rich_fields: Vec<String>,
}

pub fn probe_connections(transport: &dyn Transport, found: &Import, sample: usize) -> Vec<ConnectionProbe> {
    par_map(&found.connections, |connection| {
        let mut probe = ConnectionProbe {
            key: connection.key.clone(),
            org: connection.org.clone(),
            identity: Ok(()),
            my_items: None,
            rich_fields: Vec::new(),
        };
        let session = match sign_in(transport, connection) {
            Ok(session) => session,
            Err(error) => {
                probe.identity = Err(error);
                return probe;
            }
        };
        probe.my_items = Some(wiql(&session, MINE, WORK_ITEM_LIMIT).map(|ids| ids.len()));
        if let Ok(values) = wiql(&session, RECENT, sample).and_then(|ids| batch(&session, &ids, &FIELDS, "read work items")) {
            probe.rich_fields = values
                .iter()
                .filter_map(|v| work_item(&session, v))
                .flat_map(|w| [w.description_html, w.acceptance_html])
                .filter(|html| !html.trim().is_empty())
                .take(sample)
                .collect();
        }
        probe
    })
}
