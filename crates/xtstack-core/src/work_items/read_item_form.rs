use std::collections::HashSet;

use serde_json::Value;
use url::Url;

use crate::accounts::credentials::Import;
use crate::accounts::session::{BASE, Session};
use crate::ado_http::client::{AdoError, ErrorKind, Transport, segment};
use crate::ado_http::read_helpers::{ANY, CODE, WORK, list, number, text};
use crate::html::can_write;
use crate::model::{FieldRule, FileRef, ItemComment, ItemForm, ItemRef, KindInfo, Person, Project, Relation, TreeNode};
use crate::sprint::read_sprints::{Readers, TEAMS, base, notes, read_teams};
use crate::work_items::read_item_lists::work_item;

const COMMENTS: usize = 200;
const TEAM_READS: usize = 10;
const TREE_DEPTH: usize = 10;

pub(crate) fn person(value: &Value) -> Person {
    Person { id: text(value, "/id"), name: text(value, "/displayName"), unique: text(value, "/uniqueName") }
}

pub(crate) fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.as_f64().map_or_else(|| number.to_string(), |n| n.to_string()),
        Value::Bool(flag) => flag.to_string(),
        Value::Object(_) => text(value, "/displayName"),
        _ => String::new(),
    }
}

pub(crate) fn raw_item(session: &Session, id: u32) -> Result<Value, AdoError> {
    let url = format!("{BASE}/{}/_apis/wit/workitems/{id}?$expand=all&api-version=7.1", session.connection.org);
    let value = session.client.get_json(&url, "read work item", WORK)?;
    if number(&value, "/id") != Some(id) {
        return Err(session.client.error(ErrorKind::Unexpected, "read work item", "the reply has no work item".into()));
    }
    Ok(value)
}

pub(crate) fn stored_as_markdown(value: &Value) -> Vec<String> {
    let formats = value.get("multilineFieldsFormat").and_then(Value::as_object);
    formats
        .into_iter()
        .flatten()
        .filter(|(_, f)| f.as_str().is_some_and(|f| f.eq_ignore_ascii_case("markdown")))
        .map(|(k, _)| k.clone())
        .collect()
}

fn relations(value: &Value) -> Vec<Relation> {
    list(value, "relations")
        .iter()
        .map(|r| {
            let (rel, url) = (text(r, "/rel"), text(r, "/url"));
            let item = if rel.starts_with("System.LinkTypes.Remote") {
                None
            } else {
                url.rsplit_once("/_apis/wit/workItems/").and_then(|(_, id)| id.parse().ok())
            };
            Relation { rel, url, name: text(r, "/attributes/name"), comment: text(r, "/attributes/comment"), item }
        })
        .collect()
}

fn files(value: &Value) -> Vec<FileRef> {
    list(value, "relations")
        .iter()
        .filter(|r| text(r, "/rel") == "AttachedFile")
        .map(|r| FileRef {
            url: text(r, "/url"),
            name: text(r, "/attributes/name"),
            size: r.pointer("/attributes/resourceSize").and_then(Value::as_u64).unwrap_or_default(),
        })
        .collect()
}

pub(crate) fn item_comment(value: &Value, me: &str, org: &str, project: &str) -> ItemComment {
    let (source, rendered) = (text(value, "/text"), text(value, "/renderedText"));
    let markdown = text(value, "/format").eq_ignore_ascii_case("markdown");
    let author = value.get("createdBy").map(person).unwrap_or_default();
    let html = if rendered.is_empty() { source.clone() } else { rendered };
    ItemComment {
        id: number(value, "/id").or_else(|| number(value, "/commentId")).unwrap_or_default(),
        version: number(value, "/version").unwrap_or_default(),
        mine: author.id.eq_ignore_ascii_case(me),
        author,
        html: crate::html::resolve_attachments(&html, org, project),
        source: (!markdown && can_write(&source)).then_some(source),
        when: text(value, "/createdDate"),
    }
}

pub(crate) fn item_comments(session: &Session, project: &str, id: u32) -> Result<Vec<ItemComment>, AdoError> {
    let url = format!(
        "{BASE}/{}/{}/_apis/wit/workItems/{id}/comments?$top={COMMENTS}&$expand=renderedText&order=desc&api-version=7.1-preview.4",
        session.connection.org,
        segment(project)
    );
    let reply = session.client.get_json(&url, "read comments", WORK)?;
    Ok(list(&reply, "comments")
        .iter()
        .filter(|c| !c.get("isDeleted").and_then(Value::as_bool).unwrap_or_default())
        .map(|c| item_comment(c, &session.identity.id, &session.connection.org, project))
        .collect())
}

fn form(session: &Session, id: u32) -> Result<ItemForm, AdoError> {
    let value = raw_item(session, id)?;
    let Some(item) = work_item(session, &value) else {
        return Err(session.client.error(ErrorKind::Unexpected, "read work item", "the reply has no work item".into()));
    };
    let mut problems = Vec::new();
    let comments = item_comments(session, &item.project, id).unwrap_or_else(|error| {
        problems.push(error.to_string());
        Vec::new()
    });
    let fields = value.get("fields").and_then(Value::as_object);
    Ok(ItemForm {
        assignee: value.pointer("/fields/System.AssignedTo").filter(|a| a.is_object()).map(person),
        fields: fields.into_iter().flatten().map(|(k, v)| (k.clone(), plain(v))).collect(),
        markdown: stored_as_markdown(&value),
        relations: relations(&value),
        files: files(&value),
        comments,
        notes: problems,
        item,
    })
}

pub fn load_form_with(transport: &dyn Transport, found: Import, wanted: &ItemRef) -> Result<ItemForm, String> {
    let place = Project { org: wanted.org.clone(), project: wanted.project.clone(), account: wanted.account.clone() };
    let readers = Readers::open(transport, &found, &place)?;
    let (mut form, session) = readers.first(|s| form(s, wanted.id)).map_err(|failed| notes(&failed).join("; "))?;
    if !session.identity.sign_in_name.eq_ignore_ascii_case(&wanted.account) {
        form.notes.push(format!("read with {}; {} could not read it", session.identity.sign_in_name, wanted.account));
    }
    Ok(form)
}

fn kind_info(value: &Value, rules: &[Value]) -> KindInfo {
    let moves = value.get("transitions").and_then(Value::as_object);
    let rule = |f: &Value| FieldRule {
        field: text(f, "/referenceName"),
        name: text(f, "/name"),
        required: f.get("alwaysRequired").and_then(Value::as_bool).unwrap_or_default(),
        allowed: list(f, "allowedValues").iter().map(plain).filter(|v| !v.is_empty()).collect(),
        default: f.get("defaultValue").filter(|v| !v.is_null()).map(plain).filter(|v| !v.is_empty()),
        help: text(f, "/helpText"),
    };
    KindInfo {
        name: text(value, "/name"),
        states: list(value, "states").iter().map(|s| (text(s, "/name"), text(s, "/category"))).collect(),
        moves: moves
            .into_iter()
            .flatten()
            .map(|(from, to)| (from.clone(), to.as_array().into_iter().flatten().map(|t| text(t, "/to")).filter(|t| t != from).collect()))
            .collect(),
        fields: (if rules.is_empty() { list(value, "fieldInstances") } else { rules }).iter().map(rule).collect(),
    }
}

pub(crate) fn read_kind_infos(session: &Session, place: &Project) -> Result<Vec<KindInfo>, AdoError> {
    let url = format!("{}/_apis/wit/workitemtypes?api-version=7.1", base(place, None));
    let reply = session.client.get_json(&url, "read work item types", WORK)?;
    Ok(list(&reply, "value")
        .iter()
        .filter(|k| !k.get("isDisabled").and_then(Value::as_bool).unwrap_or_default())
        .map(|k| kind_info(k, &[]))
        .collect())
}

fn read_all<T>(
    transport: &dyn Transport,
    found: &Import,
    place: &Project,
    read: impl Fn(&Session) -> Result<T, AdoError>,
) -> Result<T, String> {
    let readers = Readers::open(transport, found, place)?;
    readers.first(read).map(|r| r.0).map_err(|failed| {
        let all: Vec<AdoError> = readers.failures.iter().cloned().chain(failed).collect();
        notes(&all).join("; ")
    })
}

pub fn load_kinds_with(transport: &dyn Transport, found: Import, place: &Project) -> Result<Vec<KindInfo>, String> {
    read_all(transport, &found, place, |s| read_kind_infos(s, place))
}

pub fn load_kind_with(transport: &dyn Transport, found: Import, place: &Project, kind: &str) -> Result<KindInfo, String> {
    let root = format!("{}/_apis/wit/workitemtypes/{}", base(place, None), segment(kind));
    read_all(transport, &found, place, |s| {
        let value = s.client.get_json(&format!("{root}?api-version=7.1"), "read work item type", WORK)?;
        let rules = s.client.get_json(&format!("{root}/fields?$expand=allowedValues&api-version=7.1"), "read field rules", WORK)?;
        Ok(kind_info(&value, list(&rules, "value")))
    })
}

fn node(value: &Value, above: &str) -> TreeNode {
    let name = text(value, "/name");
    let path = if above.is_empty() { name.clone() } else { format!("{above}\\{name}") };
    let day = |field: &str| value.pointer(field).and_then(Value::as_str).map(str::to_owned);
    TreeNode {
        id: text(value, "/identifier"),
        start: day("/attributes/startDate"),
        finish: day("/attributes/finishDate"),
        children: list(value, "children").iter().map(|c| node(c, &path)).collect(),
        name,
        path,
    }
}

fn load_tree(transport: &dyn Transport, found: &Import, place: &Project, group: &str, operation: &'static str) -> Result<TreeNode, String> {
    let url = format!("{}/_apis/wit/classificationnodes/{group}?$depth={TREE_DEPTH}&api-version=7.1", base(place, None));
    read_all(transport, found, place, |s| Ok(node(&s.client.get_json(&url, operation, WORK)?, "")))
}

pub fn load_areas_with(transport: &dyn Transport, found: Import, place: &Project) -> Result<TreeNode, String> {
    load_tree(transport, &found, place, "Areas", "read areas")
}

pub fn load_iterations_with(transport: &dyn Transport, found: Import, place: &Project) -> Result<TreeNode, String> {
    load_tree(transport, &found, place, "Iterations", "read iterations")
}

pub fn load_tags_with(transport: &dyn Transport, found: Import, place: &Project) -> Result<Vec<String>, String> {
    let url = format!("{}/_apis/wit/tags?api-version=7.1", base(place, None));
    let mut tags = read_all(transport, &found, place, |s| {
        let reply = s.client.get_json(&url, "read tags", WORK)?;
        Ok(list(&reply, "value").iter().map(|t| text(t, "/name")).filter(|t| !t.is_empty()).collect::<Vec<_>>())
    })?;
    tags.sort_by_key(|t| t.to_lowercase());
    Ok(tags)
}

fn members(session: &Session, place: &Project) -> Result<Vec<Person>, AdoError> {
    let teams = read_teams(session, place, false)?;
    let mut out = Vec::new();
    for team in teams.iter().take(TEAM_READS) {
        let url = format!(
            "{BASE}/{}/_apis/projects/{}/teams/{}/members?$top=500&api-version=7.1",
            place.org,
            segment(&place.project),
            segment(&team.id)
        );
        let reply = session.client.get_json(&url, "list team members", TEAMS)?;
        let group = |v: &Value| v.pointer("/identity/isContainer").and_then(Value::as_bool).unwrap_or_default();
        out.extend(list(&reply, "value").iter().filter(|v| !group(v)).filter_map(|v| v.get("identity")).map(person));
    }
    Ok(out)
}

fn directory(session: &Session, wanted: &str) -> Result<Vec<Person>, AdoError> {
    let url = format!(
        "https://vssps.dev.azure.com/{}/_apis/identities?searchFilter=General&filterValue={}&queryMembership=None&api-version=7.1",
        session.connection.org,
        segment(wanted)
    );
    let reply = session.client.get_json(&url, "find people", ANY)?;
    let group = |v: &Value| {
        v.get("isContainer").and_then(Value::as_bool).unwrap_or_default() || text(v, "/properties/SchemaClassName/$value") == "Group"
    };
    Ok(list(&reply, "value")
        .iter()
        .filter(|v| !group(v))
        .map(|v| Person { id: text(v, "/id"), name: text(v, "/providerDisplayName"), unique: text(v, "/properties/Account/$value") })
        .collect())
}

pub fn load_people_with(transport: &dyn Transport, found: Import, place: &Project, wanted: &str) -> Result<Vec<Person>, String> {
    let wanted = wanted.trim();
    let low = wanted.to_lowercase();
    let readers = Readers::open(transport, &found, place)?;
    let mut failed = Vec::new();
    let project = !place.project.trim().is_empty();
    let mut people = if project {
        readers.first(|s| members(s, place)).map(|r| r.0).unwrap_or_else(|errors| {
            failed.extend(errors);
            Vec::new()
        })
    } else {
        Vec::new()
    };
    people.retain(|p| p.name.to_lowercase().contains(&low) || p.unique.to_lowercase().contains(&low));
    if people.is_empty() && wanted.chars().count() >= 3 {
        match readers.first(|s| directory(s, wanted)) {
            Ok((more, _)) => people = more,
            Err(errors) => failed.extend(errors),
        }
    }
    let mut seen = HashSet::new();
    people.retain(|p| !p.unique.is_empty() && seen.insert(p.unique.to_lowercase()));
    people.sort_by_key(|p| p.name.to_lowercase());
    if people.is_empty() && !failed.is_empty() {
        return Err(notes(&failed).join("; "));
    }
    Ok(people)
}

fn own_file(org: &str, address: &str) -> Option<String> {
    let url = Url::parse(address)
        .ok()
        .filter(|u| u.scheme() == "https" && u.port().is_none() && u.username().is_empty() && u.password().is_none())?;
    let host = url.host_str()?.to_lowercase();
    let mut path: Vec<&str> = url.path_segments()?.collect();
    if host == "dev.azure.com" {
        if path.is_empty() || !path.remove(0).eq_ignore_ascii_case(org) {
            return None;
        }
    } else if host != format!("{}.visualstudio.com", org.to_lowercase()) {
        return None;
    }
    let at = path.iter().position(|p| *p == "_apis")?;
    let route = &path[at + 1..];
    let id = |text: &str| text.len() == 36 && text.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-');
    let low: Vec<String> = route.iter().map(|p| p.to_lowercase()).collect();
    let low: Vec<&str> = low.iter().map(String::as_str).collect();
    match low.as_slice() {
        ["wit", "attachments", file] if id(file) => Some(format!("{BASE}/{org}/_apis/wit/attachments/{file}?api-version=7.1")),
        ["git", "repositories", repo, "pullrequests", pr, "attachments", file]
            if id(repo) && pr.bytes().all(|b| b.is_ascii_digit()) && !file.is_empty() && *file != "." && *file != ".." =>
        {
            let file = route[6];
            Some(format!("{BASE}/{org}/_apis/git/repositories/{repo}/pullRequests/{pr}/attachments/{file}?api-version=7.1"))
        }
        _ => None,
    }
}

pub fn load_file_with(transport: &dyn Transport, found: Import, place: &Project, address: &str, max_bytes: u64) -> Result<Vec<u8>, String> {
    let Some(url) = own_file(&place.org, address) else {
        return Err(format!("This is not an attachment of {} in Azure DevOps. The app did not open it.", place.org));
    };
    let scope = if url.contains("/_apis/git/") { CODE } else { WORK };
    let bytes = read_all(transport, &found, place, |s| s.client.get_bytes(&url, "read attachment", scope, max_bytes))?;
    bytes.ok_or_else(|| format!("The file is larger than {} MB. Open it in Azure DevOps.", max_bytes / 1024 / 1024))
}

pub fn load_avatar_with(transport: &dyn Transport, found: Import, org: &str, wanted: &str) -> Result<Vec<u8>, String> {
    let wanted = wanted.trim();
    if wanted.is_empty() {
        return Ok(Vec::new());
    }
    let place = Project { org: org.to_owned(), project: String::new(), account: String::new() };
    let readers = Readers::open(transport, &found, &place)?;
    let read = |session: &Session| {
        let url = format!(
            "https://vssps.dev.azure.com/{}/_apis/identities?searchFilter=General&filterValue={}&queryMembership=None&api-version=7.1",
            org,
            segment(wanted)
        );
        let reply = session.client.get_json(&url, "find avatar identity", ANY)?;
        let low = wanted.to_lowercase();
        let identities = list(&reply, "value");
        let score = |v: &Value| {
            let account = text(v, "/properties/Account/$value").to_lowercase();
            let name = text(v, "/providerDisplayName").to_lowercase();
            if account == low || name == low || text(v, "/id").eq_ignore_ascii_case(wanted) {
                3
            } else if name.contains(&low) || account.contains(&low) {
                2
            } else if name.split_whitespace().all(|w| low.split_whitespace().any(|q| w.starts_with(q))) {
                1
            } else {
                0
            }
        };
        let Some(identity) = identities.iter().filter(|v| score(v) > 0).max_by_key(|v| score(v)) else { return Ok(Vec::new()) };
        let descriptor = text(identity, "/subjectDescriptor");
        if descriptor.is_empty() {
            return Ok(Vec::new());
        }
        let url =
            format!("https://vssps.dev.azure.com/{}/_apis/graph/Subjects/{}/avatars?api-version=7.1-preview.1", org, segment(&descriptor));
        let reply = session.client.get_json(&url, "read avatar", ANY)?;
        if reply.get("isAutoGenerated").and_then(Value::as_bool).unwrap_or(false) {
            return Ok(Vec::new());
        }
        let encoded = text(&reply, "/value");
        if encoded.is_empty() {
            return Ok(Vec::new());
        }
        use base64::Engine;
        base64::engine::general_purpose::STANDARD
            .decode(encoded.as_bytes())
            .map_err(|_| session.client.error(ErrorKind::Unexpected, "read avatar", "the avatar is not valid base64".into()))
    };
    match readers.first(read) {
        Ok((bytes, _)) => Ok(bytes),
        Err(errors) => Err(notes(&errors).join("; ")),
    }
}
