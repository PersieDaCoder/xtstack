use std::collections::HashMap;

use serde_json::Value;

use crate::accounts::credentials::{Connection, Import};
use crate::accounts::session::{BASE, Session, one_per_pat, sessions};
use crate::ado_http::client::{AdoError, ErrorKind, Transport, segment};
use crate::ado_http::read_helpers::{PAGE, PAGES, WORK, list, text};
use crate::model::{Comment, FieldChange, HistoryEntry, ItemDetail, ItemLink, ItemRef, LinkTarget};
use crate::work_items::read_item_lists::{batch, work_item};

const COMMENTS: usize = 200;
const HISTORY: usize = 50;

const REF_FIELDS: [&str; 6] = [
    "System.WorkItemType",
    "System.Title",
    "System.State",
    "System.TeamProject",
    "System.AssignedTo",
    "Microsoft.VSTS.Scheduling.RemainingWork",
];

const TRACKED: [(&str, &str); 14] = [
    ("System.State", "State"),
    ("System.AssignedTo", "Assignee"),
    ("System.Title", "Title"),
    ("System.IterationPath", "Sprint"),
    ("System.AreaPath", "Area"),
    ("System.Tags", "Tags"),
    ("Microsoft.VSTS.Common.Priority", "Priority"),
    ("Microsoft.VSTS.Common.Severity", "Severity"),
    ("Microsoft.VSTS.Scheduling.RemainingWork", "Remaining"),
    ("Microsoft.VSTS.Scheduling.OriginalEstimate", "Estimate"),
    ("Microsoft.VSTS.Scheduling.StartDate", "Start date"),
    ("Microsoft.VSTS.Scheduling.FinishDate", "Finish date"),
    ("System.Description", "Description"),
    ("Microsoft.VSTS.Common.AcceptanceCriteria", "Acceptance criteria"),
];

const LONG_TEXT: [&str; 2] = ["Description", "Acceptance criteria"];

pub fn load_item_detail_with(transport: &dyn Transport, found: Import, wanted: &ItemRef) -> Result<ItemDetail, String> {
    let connections: Vec<&Connection> = found.connections.iter().filter(|c| c.org.eq_ignore_ascii_case(&wanted.org)).collect();
    if connections.is_empty() {
        return Err(format!("no PAT for organization {} (account {})", wanted.org, wanted.account));
    }
    let mut failures = Vec::new();
    let mut sessions = sessions(transport, &connections, &mut failures);
    sessions.sort_by_key(|s| !s.identity.sign_in_name.eq_ignore_ascii_case(&wanted.account));
    one_per_pat(&mut sessions);
    for session in &sessions {
        match item_detail(session, wanted.id) {
            Ok(mut loaded) => {
                if !session.identity.sign_in_name.eq_ignore_ascii_case(&wanted.account) {
                    let reader = &session.identity.sign_in_name;
                    loaded.errors.push(format!("read with {reader}; {} could not read it", wanted.account));
                }
                return Ok(loaded);
            }
            Err(error) => failures.push(error),
        }
    }
    let reasons: Vec<String> = failures.iter().map(AdoError::to_string).collect();
    Err(format!("cannot read work item {} for {} on {}: {}", wanted.id, wanted.account, wanted.org, reasons.join("; ")))
}

fn item_detail(session: &Session, id: u32) -> Result<ItemDetail, AdoError> {
    let org = &session.connection.org;
    // `all` is what the form reads at the same time, so one read serves both.
    let url = format!("{BASE}/{org}/_apis/wit/workitems/{id}?$expand=all&api-version=7.1");
    let value = session.client.get_json(&url, "read work item", WORK)?;
    let Some(item) = work_item(session, &value) else {
        let hint = "the reply has no work item".to_string();
        return Err(session.client.error(ErrorKind::Unexpected, "read work item", hint));
    };
    let relations = list(&value, "relations");
    let mut ids: Vec<u32> = relations.iter().filter_map(linked_item).collect();
    ids.sort_unstable();
    ids.dedup();
    let base = format!("{BASE}/{org}/{}/_apis/wit/workItems/{id}", segment(&item.project));

    let (mut refs, mut comments, mut history) = (Ok(HashMap::new()), Ok(Vec::new()), Ok(Vec::new()));
    std::thread::scope(|scope| {
        scope.spawn(|| refs = references(session, &ids));
        scope.spawn(|| comments = read_comments(session, &base, &item.project));
        scope.spawn(|| history = read_history(session, &base));
    });
    let mut errors = Vec::new();
    let refs = keep(refs, &mut errors);
    let reference = |id: u32| {
        refs.get(&id).cloned().unwrap_or_else(|| ItemRef {
            org: org.clone(),
            project: item.project.clone(),
            account: item.account.clone(),
            id,
            kind: String::new(),
            title: String::new(),
            state: String::new(),
            assigned_to: String::new(),
            remaining: None,
        })
    };
    let mut parent = None;
    let mut children = Vec::new();
    let mut links = Vec::new();
    for relation in relations {
        let target = linked_item(relation).map(reference);
        match (text(relation, "/rel").as_str(), target) {
            ("System.LinkTypes.Hierarchy-Reverse", Some(target)) => parent = Some(target),
            ("System.LinkTypes.Hierarchy-Forward", Some(target)) => children.push(target),
            (rel, target) => links.push(link(rel, relation, target)),
        }
    }
    children.sort_by_key(|c| c.id);
    let (comments, history) = (keep(comments, &mut errors), keep(history, &mut errors));
    Ok(ItemDetail { item, parent, children, links, comments, history, errors })
}

fn keep<T: Default>(result: Result<T, AdoError>, errors: &mut Vec<String>) -> T {
    result.unwrap_or_else(|error| {
        errors.push(error.to_string());
        T::default()
    })
}

fn linked_item(relation: &Value) -> Option<u32> {
    let rel = text(relation, "/rel");
    if rel.starts_with("System.LinkTypes.Remote") {
        return None;
    }
    let url = text(relation, "/url");
    let (_, id) = url.rsplit_once("/_apis/wit/workItems/")?;
    id.parse().ok()
}

fn link(rel: &str, relation: &Value, target: Option<ItemRef>) -> ItemLink {
    let name = text(relation, "/attributes/name");
    let url = text(relation, "/url");
    let target = match (target, rel) {
        (Some(item), _) => LinkTarget::Item(item),
        (None, "ArtifactLink") => artifact(&url),
        (None, "AttachedFile") => return ItemLink { relation: "Attachment".into(), target: LinkTarget::File(name) },
        (None, _) => LinkTarget::Address(url),
    };
    let relation = if !name.is_empty() { name } else { rel.rsplit('.').next().unwrap_or(rel).to_string() };
    ItemLink { relation, target }
}

pub(crate) fn artifact(url: &str) -> LinkTarget {
    let decoded = url.replace("%2F", "/").replace("%2f", "/");
    let parts = |prefix: &str| {
        let mut parts = decoded.strip_prefix(prefix)?.splitn(3, '/').map(str::to_string);
        Some((parts.next()?, parts.next()?, parts.next()?))
    };
    if let Some((project, repo, id)) = parts("vstfs:///Git/PullRequestId/")
        && let Ok(id) = id.parse()
    {
        return LinkTarget::PullRequest { project, repo, id };
    }
    if let Some((project, repo, sha)) = parts("vstfs:///Git/Commit/") {
        return LinkTarget::Commit { project, repo, sha };
    }
    if let Some((_, _, name)) = parts("vstfs:///Git/Ref/") {
        return LinkTarget::Branch(name.strip_prefix("GB").unwrap_or(&name).to_string());
    }
    LinkTarget::Other(url.to_string())
}

pub(crate) fn references(session: &Session, ids: &[u32]) -> Result<HashMap<u32, ItemRef>, AdoError> {
    let ids: Vec<u64> = ids.iter().copied().map(u64::from).collect();
    let values = batch(session, &ids, &REF_FIELDS, "read linked work items")?;
    Ok(values.iter().filter_map(|v| work_item(session, v)).map(|w| (w.id, w.reference())).collect())
}

fn read_comments(session: &Session, base: &str, project: &str) -> Result<Vec<Comment>, AdoError> {
    let url = format!("{base}/comments?$top={COMMENTS}&$expand=renderedText&order=desc&api-version=7.1-preview.4");
    let reply = session.client.get_json(&url, "read comments", WORK)?;
    let mut comments: Vec<Comment> = list(&reply, "comments")
        .iter()
        .filter(|c| !c.get("isDeleted").and_then(Value::as_bool).unwrap_or_default())
        .map(|c| {
            let rendered = text(c, "/renderedText");
            let body = if rendered.is_empty() { text(c, "/text") } else { rendered };
            Comment {
                author: text(c, "/createdBy/displayName"),
                body: crate::html::resolve_attachments(&body, &session.connection.org, project),
                when: text(c, "/createdDate"),
            }
        })
        .collect();
    comments.sort_by(|a, b| b.when.cmp(&a.when));
    Ok(comments)
}

fn read_history(session: &Session, base: &str) -> Result<Vec<HistoryEntry>, AdoError> {
    let mut entries = Vec::new();
    for page in 0..PAGES {
        let url = format!("{base}/updates?$top={PAGE}&$skip={}&api-version=7.1", page * PAGE);
        let reply = session.client.get_json(&url, "read history", WORK)?;
        let values = list(&reply, "value");
        entries.extend(values.iter().filter_map(history_entry));
        if values.len() < PAGE {
            break;
        }
    }
    entries.reverse();
    entries.truncate(HISTORY);
    Ok(entries)
}

fn shown(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => match number.as_f64() {
            Some(value) => value.to_string(),
            None => number.to_string(),
        },
        Some(person @ Value::Object(_)) => text(person, "/displayName"),
        _ => String::new(),
    }
}

fn history_entry(value: &Value) -> Option<HistoryEntry> {
    let mut changes = Vec::new();
    let fields = value.get("fields");
    for (name, label) in TRACKED {
        let Some(change) = fields.and_then(|f| f.get(name)) else { continue };
        let (old, new) = if LONG_TEXT.contains(&label) {
            (String::new(), String::new())
        } else {
            (shown(change.get("oldValue")), shown(change.get("newValue")))
        };
        changes.push(FieldChange { field: label.into(), old, new });
    }
    let count = |key: &str| value.pointer(&format!("/relations/{key}")).and_then(Value::as_array).map_or(0, Vec::len);
    let (added, removed) = (count("added"), count("removed"));
    let words: Vec<String> =
        [(added, "added"), (removed, "removed")].iter().filter(|(n, _)| *n > 0).map(|(n, word)| format!("{n} {word}")).collect();
    if !words.is_empty() {
        changes.push(FieldChange { field: "Links".into(), old: String::new(), new: words.join(", ") });
    }
    if changes.is_empty() {
        return None;
    }
    let saved = fields.and_then(|f| f.get("System.ChangedDate")).and_then(|c| c.get("newValue"));
    let when = match saved.and_then(Value::as_str) {
        Some(when) => when.to_string(),
        None => text(value, "/revisedDate"),
    };
    Some(HistoryEntry { author: text(value, "/revisedBy/displayName"), when, changes })
}
