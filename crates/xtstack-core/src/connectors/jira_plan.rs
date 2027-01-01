//! Turns the edits of the app into requests for Jira. Everything that can be wrong is found here,
//! before the first request that writes.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value, json};

use crate::ado_http::client::{ErrorKind, Method, segment};
use crate::ado_http::read_helpers::{list, text};
use crate::connectors::connector::Connector;
use crate::connectors::jira::Jira;
use crate::connectors::jira_client::{Shape, Site, plain_words};
use crate::connectors::jira_fields::{Custom, CustomKind, parent_of, person, plain, sprint_of};
use crate::connectors::jira_form::{CHILD, PARENT, components, custom, is_rich, link_address};
use crate::connectors::jira_sprint::project_sprints;
use crate::connectors::jira_text::{from_html, same, to_html};
use crate::data::write_edits::{FieldEdit, FieldValue, ItemRel, LinkEdit, field};
use crate::data::write_errors::{PlanError, WriteError};
use crate::dates::Day;
use crate::html::{edit_loses, is_blank};
use crate::model::Person;

/// One request that changes something.
pub(crate) struct Step {
    /// What it saves, for the message when a later step fails.
    pub(crate) name: &'static str,
    pub(crate) method: Method,
    pub(crate) path: String,
    pub(crate) body: Option<Value>,
}

#[derive(Default)]
pub(crate) struct Plan {
    pub(crate) fields: Map<String, Value>,
    pub(crate) update: Map<String, Value>,
    pub(crate) state: Option<String>,
    /// The sprint to go to. An empty id is the backlog.
    sprint: Option<String>,
    links: Vec<Value>,
    webs: Vec<Value>,
    gone: Vec<String>,
    /// Issues that get this one as their parent, or lose it.
    children: Vec<(u32, bool)>,
}

/// The issue before the change. A new issue has nothing yet.
pub(crate) struct Before<'v> {
    pub(crate) issue: &'v Value,
    pub(crate) fields: BTreeMap<String, String>,
}

impl Before<'_> {
    fn field(&self, id: &str) -> &Value {
        self.issue.get("fields").and_then(|f| f.get(id)).unwrap_or(&Value::Null)
    }

    fn rich(&self, name: &str) -> &Value {
        self.field(if name == field::DESCRIPTION { "description" } else { name })
    }
}

pub(crate) fn setup(why: impl Into<String>) -> WriteError {
    WriteError::Setup(why.into())
}

fn bad(edit: &FieldEdit) -> WriteError {
    PlanError::BadValue(edit.field.clone()).into()
}

fn tags(edit: &FieldEdit) -> Vec<String> {
    match &edit.value {
        Some(FieldValue::Tags(tags)) => tags.iter().map(|t| t.trim().to_owned()).collect(),
        _ => edit.shown().split([';', ',']).map(|t| t.trim().to_owned()).filter(|t| !t.is_empty()).collect(),
    }
}

/// The number of a priority from its number or its name.
fn rank(shape: &Shape, edit: &FieldEdit) -> Option<usize> {
    let said = edit.shown();
    let named = || shape.priorities.iter().position(|p| p.1.eq_ignore_ascii_case(said.trim())).map(|at| at + 1);
    said.trim().parse::<usize>().ok().filter(|n| (1..=shape.priorities.len()).contains(n)).or_else(named)
}

fn to_backlog(site: &Site, edit: &FieldEdit) -> bool {
    let path = edit.shown();
    path.trim().is_empty() || path.trim().eq_ignore_ascii_case(site.key)
}

fn is_person(site: &Site, value: &Value, wanted: &Person) -> bool {
    let now = person(value);
    let one = |name: &str| !name.is_empty() && (name == now.id || name.eq_ignore_ascii_case(&now.unique));
    let me = wanted.unique.eq_ignore_ascii_case(&site.account) && now.id == site.me.id;
    !now.id.is_empty() && (one(&wanted.id) || one(&wanted.unique) || me)
}

/// If the issue has the value of this edit already.
pub(crate) fn has(site: &Site, shape: &Shape, before: &Before, edit: &FieldEdit) -> bool {
    let name = edit.field.as_str();
    let old = before.fields.get(name).map(String::as_str).unwrap_or_default();
    match (&edit.value, name) {
        (_, field::ITERATION) if to_backlog(site, edit) => {
            let now = before.issue.get("fields").and_then(|fields| sprint_of(shape, fields));
            now.is_none_or(|sprint| text(sprint, "/state").eq_ignore_ascii_case("closed"))
        }
        (_, field::AREA) if edit.shown().eq_ignore_ascii_case(site.key) && old.is_empty() => true,
        (None, _) => old.is_empty(),
        (Some(FieldValue::Person(wanted)), field::ASSIGNEE) => is_person(site, before.field("assignee"), wanted),
        (Some(FieldValue::Person(wanted)), _) => is_person(site, before.field(name), wanted),
        (Some(FieldValue::Html(html)), _) => {
            let doc = before.rich(name);
            if doc.is_null() { is_blank(html) } else { from_html(html, Some(doc)).is_ok_and(|new| same(&new, doc)) }
        }
        (_, field::TAGS) => {
            let set = |all: Vec<String>| all.into_iter().collect::<BTreeSet<_>>();
            set(tags(edit)) == set(old.split("; ").filter(|t| !t.is_empty()).map(str::to_owned).collect())
        }
        (_, field::PRIORITY) => rank(shape, edit).is_some_and(|n| n.to_string() == old),
        (Some(FieldValue::Number(new)), _) => old.parse::<f64>().is_ok_and(|now| (now - new).abs() < 0.01),
        (Some(FieldValue::Date(day)), _) => !old.is_empty() && old.get(..10) == day.get(..10),
        (Some(_), field::STATE | field::ASSIGNEE | field::AREA) => old.eq_ignore_ascii_case(edit.shown().trim()),
        (Some(_), _) => old == edit.shown().trim(),
    }
}

/// The text as a document of Jira, or the reason why it cannot be saved without a loss.
pub(crate) fn document(html: &str, before: &Value) -> Result<Value, WriteError> {
    if is_blank(html) && before.is_null() {
        return Ok(Value::Null);
    }
    let doc = from_html(html, Some(before).filter(|b| b.is_object())).map_err(|why| setup(format!("{why}.")))?;
    if edit_loses(&to_html(before), html) {
        return Err(setup("the text holds formatting that this change would lose. Change it in Jira."));
    }
    Ok(if list(&doc, "content").is_empty() { Value::Null } else { doc })
}

fn account_of(site: &Site, wanted: &Person) -> Result<String, WriteError> {
    if !wanted.unique.is_empty() && wanted.unique.eq_ignore_ascii_case(&site.account) || wanted.id == site.me.id {
        return Ok(site.me.id.clone());
    }
    let ask = |query: String| {
        let path = format!("/rest/api/3/user/assignable/search?project={}&{query}", segment(site.key));
        site.client.get(&path, "find the person").map(|reply| reply.as_array().cloned().unwrap_or_default())
    };
    // The id can be of another service, because the app knows people by their names too.
    for id in [&wanted.id, &wanted.unique] {
        let id_like = !id.is_empty() && !id.contains(['@', ' ']);
        let found = if id_like { ask(format!("accountId={}", segment(id))) } else { Ok(Vec::new()) };
        match found {
            Ok(found) if found.iter().any(|p| text(p, "/accountId") == *id) => return Ok(id.clone()),
            Err(error) if !matches!(error.kind, ErrorKind::NotFound | ErrorKind::Rejected) => return Err(error.into()),
            _ => {}
        }
    }
    if wanted.unique.contains('@') {
        let found = ask(format!("query={}", segment(&wanted.unique)))?;
        // Jira finds a person by a hidden email, and then does not show it.
        if let [one] = found.as_slice() {
            return Ok(text(one, "/accountId"));
        }
    }
    if !wanted.name.trim().is_empty() {
        let found = ask(format!("query={}", segment(&plain_words(&wanted.name))))?;
        let same: Vec<&Value> = found.iter().filter(|p| text(p, "/displayName").eq_ignore_ascii_case(wanted.name.trim())).collect();
        if let [one] = same.as_slice() {
            return Ok(text(one, "/accountId"));
        }
    }
    let name = if wanted.name.is_empty() { &wanted.unique } else { &wanted.name };
    Err(setup(format!("Jira has not exactly one person {name} that can get an issue of {}. Choose the person from the list.", site.key)))
}

fn someone(site: &Site, edit: &FieldEdit) -> Result<Value, WriteError> {
    let wanted = match &edit.value {
        None => return Ok(Value::Null),
        Some(FieldValue::Person(person)) => person.clone(),
        Some(FieldValue::Text(name)) => Person { name: name.clone(), unique: name.clone(), ..Person::default() },
        Some(_) => return Err(bad(edit)),
    };
    Ok(json!({"accountId": account_of(site, &wanted)?}))
}

fn day(edit: &FieldEdit) -> Result<Value, WriteError> {
    if edit.value.is_none() {
        return Ok(Value::Null);
    }
    Day::from_iso(&edit.shown()).map(|day| json!(day.to_string())).ok_or_else(|| bad(edit))
}

fn count(edit: &FieldEdit) -> Result<f64, WriteError> {
    edit.shown().trim().replace(',', ".").parse::<f64>().ok().filter(|n| n.is_finite()).ok_or_else(|| bad(edit))
}

fn labels(edit: &FieldEdit) -> Result<Value, WriteError> {
    let tags = tags(edit);
    match tags.iter().find(|t| t.is_empty() || t.contains(char::is_whitespace)) {
        Some(tag) => Err(setup(format!("a label of Jira cannot have a space: \"{tag}\"."))),
        None => Ok(json!(tags)),
    }
}

fn custom_value(site: &Site, custom: &Custom, before: &Before, edit: &FieldEdit) -> Result<Value, WriteError> {
    let said = edit.shown();
    Ok(match (custom.kind, &edit.value) {
        (CustomKind::Person, _) => someone(site, edit)?,
        (_, None) => Value::Null,
        (CustomKind::Rich, Some(FieldValue::Html(html))) => document(html, before.field(&custom.id))?,
        (CustomKind::Rich, _) => document(&format!("<p>{}</p>", crate::html::escape(&said)), before.field(&custom.id))?,
        (CustomKind::Number, _) => json!(count(edit)?),
        (CustomKind::Day, _) => day(edit)?,
        (CustomKind::Labels, _) => labels(edit)?,
        (CustomKind::Choice, _) => json!({"value": said.trim()}),
        (CustomKind::Choices, _) => json!(tags(edit).iter().map(|v| json!({"value": v})).collect::<Vec<_>>()),
        (CustomKind::Text, _) => json!(said),
    })
}

fn component(site: &Site, before: &Before, edit: &FieldEdit) -> Result<Value, WriteError> {
    if list(before.issue.get("fields").unwrap_or(&Value::Null), "components").len() > 1 {
        return Err(setup("this issue has more than one component, and the app would keep only one. Change them in Jira."));
    }
    let name = edit.shown();
    let known = components(site)?;
    match known.iter().find(|c| c.1.eq_ignore_ascii_case(name.trim())) {
        Some((id, _)) => Ok(json!([{"id": id}])),
        None if name.trim().is_empty() || name.trim().eq_ignore_ascii_case(site.key) => Ok(json!([])),
        None => Err(setup(format!("{} has no component {name}.", site.key))),
    }
}

fn sprint_id(site: &Site, edit: &FieldEdit) -> Result<String, WriteError> {
    if to_backlog(site, edit) {
        return Ok(String::new());
    }
    let name = edit.shown();
    let open = project_sprints(site, "active,future")?;
    let same: Vec<_> = open.iter().filter(|s| s.path.eq_ignore_ascii_case(name.trim())).collect();
    match same.as_slice() {
        [one] => Ok(one.id.clone()),
        [] => Err(setup(format!("{} has no open sprint {name}. Jira takes no issue into a sprint that is over.", site.key))),
        _ => Err(setup(format!("{} has more than one open sprint {name}. Choose the sprint in Jira.", site.key))),
    }
}

impl Plan {
    pub(crate) fn new(site: &Site, shape: &Shape, before: &Before, edits: &[FieldEdit], links: &[LinkEdit]) -> Result<Plan, WriteError> {
        let mut plan = Plan::default();
        for edit in edits.iter().filter(|edit| !has(site, shape, before, edit)) {
            plan.edit(site, shape, before, edit)?;
        }
        for link in links {
            plan.link(site, before, link)?;
        }
        Ok(plan)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.fields.is_empty()
            && self.update.is_empty()
            && self.state.is_none()
            && self.sprint.is_none()
            && self.links.is_empty()
            && self.webs.is_empty()
            && self.gone.is_empty()
            && self.children.is_empty()
    }

    fn edit(&mut self, site: &Site, shape: &Shape, before: &Before, edit: &FieldEdit) -> Result<(), WriteError> {
        let unknown = || WriteError::from(PlanError::BadField(edit.field.clone()));
        let (name, value) = match edit.field.as_str() {
            field::TITLE if edit.shown().contains(['\n', '\r']) => return Err(bad(edit)),
            field::TITLE => ("summary", json!(edit.shown().trim())),
            field::STATE => {
                self.state = Some(edit.shown().trim().to_owned());
                return Ok(());
            }
            field::ITERATION => {
                self.sprint = Some(sprint_id(site, edit)?);
                return Ok(());
            }
            field::ASSIGNEE => ("assignee", someone(site, edit)?),
            field::AREA => ("components", component(site, before, edit)?),
            field::TAGS => ("labels", labels(edit)?),
            field::DESCRIPTION => match &edit.value {
                None => ("description", document("", before.rich(field::DESCRIPTION))?),
                Some(FieldValue::Html(html)) => ("description", document(html, before.rich(field::DESCRIPTION))?),
                Some(_) => return Err(bad(edit)),
            },
            field::PRIORITY => match (&edit.value, rank(shape, edit)) {
                (None, _) => ("priority", Value::Null),
                (_, Some(rank)) => ("priority", json!({"id": shape.priorities[rank - 1].0})),
                _ => return Err(bad(edit)),
            },
            field::ESTIMATE | field::REMAINING => {
                let part = if edit.field == field::ESTIMATE { "originalEstimate" } else { "remainingEstimate" };
                if edit.value.is_none() {
                    return Err(setup("Jira cannot make an estimate empty. Set it to 0."));
                }
                let hours = count(edit)?;
                if hours < 0.0 {
                    return Err(bad(edit));
                }
                let tracked = self.fields.entry("timetracking").or_insert_with(|| json!({}));
                tracked[part] = json!(format!("{}m", (hours * 60.0).round()));
                return Ok(());
            }
            field::START => (shape.start.as_deref().ok_or_else(unknown)?, day(edit)?),
            field::FINISH => ("duedate", day(edit)?),
            other => {
                let custom = custom(shape, other).ok_or_else(unknown)?;
                (custom.id.as_str(), custom_value(site, custom, before, edit)?)
            }
        };
        self.fields.insert(name.to_owned(), value);
        Ok(())
    }

    fn link(&mut self, site: &Site, before: &Before, link: &LinkEdit) -> Result<(), WriteError> {
        let gone = || setup("the link is not on the issue any more. Open it again.");
        match link {
            LinkEdit::Parent(id) => self.parent(site, before, *id),
            LinkEdit::Item { rel: ItemRel::Child, id } => self.child(site, before, *id, true)?,
            LinkEdit::Item { rel, id } => self.links.extend(new_link(site, before, *rel, *id)?),
            LinkEdit::Web { url, comment } => {
                let title = if comment.trim().is_empty() { url } else { comment };
                self.webs.push(json!({"object": {"url": url, "title": title}}));
            }
            LinkEdit::PullRequest { .. } => return Err(setup(Jira.has_no("pull requests"))),
            LinkEdit::File { .. } => return Err(setup(Jira.has_no("file upload"))),
            LinkEdit::Remove { rel, .. } if rel == PARENT => self.parent(site, before, None),
            LinkEdit::Remove { rel, url } if rel == CHILD => {
                let id = url.rsplit_once(&format!("/browse/{}-", site.key)).and_then(|(_, id)| id.parse().ok()).ok_or_else(gone)?;
                self.child(site, before, id, false)?;
            }
            LinkEdit::Remove { url, .. } => {
                let fields = before.issue.get("fields").unwrap_or(&Value::Null);
                if let Some(old) = list(fields, "issuelinks").iter().find(|old| link_address(site, old) == *url) {
                    self.gone.push(format!("/rest/api/3/issueLink/{}", segment(&text(old, "/id"))));
                    return Ok(());
                }
                let root = format!("/rest/api/3/issue/{}/remotelink", segment(&text(before.issue, "/key")));
                let webs = site.client.get(&root, "read web links")?;
                let web = webs.as_array().into_iter().flatten().find(|web| text(web, "/object/url") == *url).ok_or_else(gone)?;
                self.gone.push(format!("{root}/{}", web.get("id").map(plain).unwrap_or_default()));
            }
        }
        Ok(())
    }

    fn parent(&mut self, site: &Site, before: &Before, id: Option<u32>) {
        match id {
            Some(id) if parent_of(site, before.issue) == Some(id) => {}
            Some(id) => {
                self.fields.insert("parent".into(), json!({"key": site.issue_key(id)}));
            }
            None if before.field("parent").is_object() => {
                self.update.insert("parent".into(), json!([{"set": {"none": true}}]));
            }
            None => {}
        }
    }

    /// The parent is a field of the child, so the child changes.
    fn child(&mut self, site: &Site, before: &Before, id: u32, add: bool) -> Result<(), WriteError> {
        let child = site.issue(id)?;
        let key = text(&child, "/fields/parent/key");
        let here = !key.is_empty() && key.eq_ignore_ascii_case(&text(before.issue, "/key"));
        match (add, here) {
            (true, true) => {}
            (true, false) if !key.is_empty() => {
                return Err(setup(format!("{} has the parent {key} already. Change it there.", site.issue_key(id))));
            }
            (false, false) => return Err(setup("the link is not on the issue any more. Open it again.")),
            _ => self.children.push((id, add)),
        }
        Ok(())
    }

    /// The requests after the first one. `step` is the number of the step in the workflow.
    pub(crate) fn rest(&self, site: &Site, key: &str, step: Option<&str>) -> Vec<Step> {
        let issue = format!("/rest/api/3/issue/{}", segment(key));
        let post = |name, path: String, body: Value| Step { name, method: Method::Post, path, body: Some(body) };
        let put = |path: String, body: Value| Step { name: "a link", method: Method::Put, path, body: Some(body) };
        let mut out = Vec::new();
        out.extend(step.map(|id| post("the state", format!("{issue}/transitions"), json!({"transition": {"id": id}}))));
        out.extend(self.sprint.as_ref().map(|id| {
            let to = if id.is_empty() { "backlog".to_owned() } else { format!("sprint/{}", segment(id)) };
            post("the sprint", format!("/rest/agile/1.0/{to}/issue"), json!({"issues": [key]}))
        }));
        // Jira saves only one link in a request.
        out.extend(self.links.iter().skip(1).map(|link| put(issue.clone(), json!({"update": {"issuelinks": [{"add": link}]}}))));
        out.extend(self.webs.iter().map(|web| post("a web link", format!("{issue}/remotelink"), web.clone())));
        out.extend(self.gone.iter().map(|path| Step { name: "the removed link", method: Method::Delete, path: path.clone(), body: None }));
        out.extend(self.children.iter().map(|(id, add)| {
            let body =
                if *add { json!({"fields": {"parent": {"key": key}}}) } else { json!({"update": {"parent": [{"set": {"none": true}}]}}) };
            put(format!("/rest/api/3/issue/{}", segment(&site.issue_key(*id))), body)
        }));
        out
    }

    /// The fields and the first link, for the request that changes or makes the issue. `None`: there are none.
    pub(crate) fn body(&self) -> Option<Value> {
        let mut update = self.update.clone();
        if let Some(link) = self.links.first() {
            update.insert("issuelinks".into(), json!([{"add": link}]));
        }
        let mut body = Map::new();
        if !self.fields.is_empty() {
            body.insert("fields".into(), Value::Object(self.fields.clone()));
        }
        if !update.is_empty() {
            body.insert("update".into(), Value::Object(update));
        }
        (!body.is_empty()).then_some(Value::Object(body))
    }
}

/// A link from this issue. The words of the type tell which end the other issue is, as in what Jira answers.
fn new_link(site: &Site, before: &Before, rel: ItemRel, id: u32) -> Result<Option<Value>, WriteError> {
    let (name, words, end) = match rel {
        ItemRel::Predecessor => ("Blocks", "blocks", "inwardIssue"),
        ItemRel::Successor => ("Blocks", "blocks", "outwardIssue"),
        ItemRel::Duplicate => ("Duplicate", "duplicates", "inwardIssue"),
        ItemRel::DuplicateOf => ("Duplicate", "duplicates", "outwardIssue"),
        ItemRel::Related | ItemRel::Child => ("Relates", "relates to", "outwardIssue"),
    };
    let key = site.issue_key(id);
    let types = site.client.get("/rest/api/3/issueLinkType", "read link types")?;
    let types = list(&types, "issueLinkTypes");
    let by_name = types.iter().find(|t| text(t, "/name").eq_ignore_ascii_case(name));
    let Some(kind) = by_name.or_else(|| types.iter().find(|t| text(t, "/outward").eq_ignore_ascii_case(words))) else {
        return Err(setup(format!("this Jira site has no link type {name}.")));
    };
    let type_id = text(kind, "/id");
    let fields = before.issue.get("fields").unwrap_or(&Value::Null);
    let there = list(fields, "issuelinks").iter().any(|old| {
        let other = |end: &str| text(old, &format!("/{end}/key")).eq_ignore_ascii_case(&key);
        text(old, "/type/id") == type_id && (other(end) || rel == ItemRel::Related && other("inwardIssue"))
    });
    Ok((!there).then(|| json!({"type": {"id": type_id}, end: {"key": key}})))
}

/// The step of the workflow that leads to a state.
pub(crate) fn step_to(site: &Site, issue: &Value, state: &str) -> Result<String, WriteError> {
    let key = text(issue, "/key");
    let path = format!("/rest/api/3/issue/{}/transitions?expand=transitions.fields", segment(&key));
    let reply = site.client.get(&path, "read the next states")?;
    let steps = list(&reply, "transitions");
    let Some(step) = steps.iter().find(|s| text(s, "/to/name").eq_ignore_ascii_case(state)) else {
        let mut next: Vec<String> = steps.iter().map(|s| text(s, "/to/name")).collect();
        next.sort();
        next.dedup();
        let now = text(issue, "/fields/status/name");
        let next = if next.is_empty() { "You can move it nowhere.".into() } else { format!("It can go to: {}.", next.join(", ")) };
        return Err(setup(format!("Jira has no step from {now} to {state} for {key}. {next}")));
    };
    let asked = |(id, rule): (&String, &Value)| {
        let flag = |name: &str| rule.get(name).and_then(Value::as_bool).unwrap_or_default();
        let empty = issue.get("fields").and_then(|f| f.get(id)).is_none_or(|v| v.is_null() || v.as_array().is_some_and(Vec::is_empty));
        (flag("required") && !flag("hasDefaultValue") && empty).then(|| text(rule, "/name"))
    };
    let missing: Vec<String> = step.get("fields").and_then(Value::as_object).into_iter().flatten().filter_map(asked).collect();
    if !missing.is_empty() {
        return Err(setup(format!("Jira asks for {} in the step to {state}. Move {key} in Jira.", missing.join(", "))));
    }
    Ok(text(step, "/id"))
}

/// If a new issue can have this edit as rich text, for the check before anything is sent.
pub(crate) fn takes_html(shape: &Shape, edit: &FieldEdit) -> bool {
    !matches!(edit.value, Some(FieldValue::Html(_))) || is_rich(shape, &edit.field)
}
