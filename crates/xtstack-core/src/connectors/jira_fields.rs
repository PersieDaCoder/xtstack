//! The fields of an issue, and what they are called in the common types.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::ado_http::read_helpers::{list, number, text};
use crate::connectors::jira_client::{Shape, Site, moment, revision};
use crate::connectors::jira_text::to_html;
use crate::data::write_edits::field;
use crate::model::{Hours, ItemRef, Person, WorkItem};

pub(crate) const KIND: &str = "System.WorkItemType";

const FIELDS: [&str; 15] = [
    "summary",
    "status",
    "issuetype",
    "assignee",
    "priority",
    "labels",
    "components",
    "created",
    "updated",
    "description",
    "duedate",
    "timeoriginalestimate",
    "timeestimate",
    "parent",
    "statuscategorychangedate",
];

/// The types of custom field that the app can change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CustomKind {
    Text,
    Rich,
    Number,
    Day,
    Choice,
    Choices,
    Labels,
    Person,
}

impl CustomKind {
    pub(crate) fn of(schema: &Value) -> Option<CustomKind> {
        let custom = text(schema, "/custom");
        Some(match custom.rsplit(':').next().unwrap_or_default() {
            "textfield" | "url" => CustomKind::Text,
            "textarea" => CustomKind::Rich,
            "datepicker" => CustomKind::Day,
            "select" | "radiobuttons" => CustomKind::Choice,
            "multiselect" | "multicheckboxes" => CustomKind::Choices,
            "labels" => CustomKind::Labels,
            "userpicker" => CustomKind::Person,
            _ if !custom.is_empty() && text(schema, "/type") == "number" => CustomKind::Number,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Custom {
    /// `customfield_10016`
    pub(crate) id: String,
    pub(crate) kind: CustomKind,
}

impl Shape {
    /// The fields of a list, and `more`.
    pub(crate) fn fields<'s>(&'s self, more: &[&'s str]) -> Vec<&'s str> {
        let own = self.sprint.iter().chain(&self.start).map(String::as_str);
        FIELDS.into_iter().chain(own).chain(more.iter().copied()).collect()
    }

    /// The place of a priority in the list of the site. 1 is the most important, as in Azure DevOps.
    fn rank(&self, id: &str) -> Option<u32> {
        self.priorities.iter().position(|p| p.0 == id).and_then(|at| u32::try_from(at + 1).ok())
    }
}

pub(crate) fn person(value: &Value) -> Person {
    let (id, email) = (text(value, "/accountId"), text(value, "/emailAddress"));
    // Most people hide their email. The id of the account is then the only name that is theirs alone.
    Person { name: text(value, "/displayName"), unique: if email.is_empty() { id.clone() } else { email }, id }
}

fn hours(value: Option<&Value>) -> Option<Hours> {
    Hours::new(value?.as_f64()? / 3600.0)
}

/// The sprint that an issue is in. The field also holds the sprints that are over.
pub(crate) fn sprint_of<'v>(shape: &Shape, fields: &'v Value) -> Option<&'v Value> {
    let all = list(fields, shape.sprint.as_deref()?);
    let with = |state: &str| all.iter().rfind(|s| text(s, "/state").eq_ignore_ascii_case(state));
    with("active").or_else(|| with("future")).or_else(|| all.iter().max_by_key(|s| text(s, "/endDate")))
}

/// `KEY-12` as the place and the number.
pub(crate) fn split_key(site: &Site, key: &str) -> Option<(String, String, u32)> {
    let (project, id) = key.rsplit_once('-')?;
    let own = project.eq_ignore_ascii_case(site.key);
    let org = if own { site.connection.org.clone() } else { format!("jira:{}/{project}", site.host) };
    Some((org, if own { site.key.to_owned() } else { project.to_owned() }, id.parse().ok()?))
}

fn names(fields: &Value, key: &str) -> Vec<String> {
    list(fields, key).iter().map(|v| v.as_str().map_or_else(|| text(v, "/name"), str::to_owned)).collect()
}

pub(crate) fn work_item(site: &Site, shape: &Shape, issue: &Value) -> Option<WorkItem> {
    let (org, project, id) = split_key(site, &text(issue, "/key"))?;
    let fields = issue.get("fields").unwrap_or(&Value::Null);
    let day = |name: &str| fields.get(name).and_then(Value::as_str).map(str::to_owned);
    let updated = text(fields, "/updated");
    Some(WorkItem {
        org,
        project,
        account: site.account.clone(),
        id,
        rev: revision(&updated),
        kind: text(fields, "/issuetype/name"),
        title: text(fields, "/summary"),
        state: text(fields, "/status/name"),
        assigned_to: text(fields, "/assignee/displayName"),
        iteration: sprint_of(shape, fields).map(|s| text(s, "/name")).unwrap_or_default(),
        area: names(fields, "components").join(", "),
        tags: names(fields, "labels").join("; "),
        priority: shape.rank(&text(fields, "/priority/id")),
        created: moment(&text(fields, "/created")),
        changed: moment(&updated),
        description_html: fields.get("description").map(to_html).unwrap_or_default(),
        acceptance_html: String::new(),
        remaining_work: hours(fields.get("timeestimate")),
        original_estimate: hours(fields.get("timeoriginalestimate")),
        start_date: shape.start.as_deref().and_then(day),
        finish_date: day("duedate"),
    })
}

/// An issue that is only named: a parent, a child or the other end of a link.
pub(crate) fn item_ref(site: &Site, issue: &Value) -> Option<ItemRef> {
    let (org, project, id) = split_key(site, &text(issue, "/key"))?;
    let fields = issue.get("fields").unwrap_or(&Value::Null);
    Some(ItemRef {
        org,
        project,
        account: site.account.clone(),
        id,
        kind: text(fields, "/issuetype/name"),
        title: text(fields, "/summary"),
        state: text(fields, "/status/name"),
        assigned_to: text(fields, "/assignee/displayName"),
        remaining: hours(fields.get("timeestimate")),
    })
}

/// The number of the parent, when it is in the same project.
pub(crate) fn parent_of(site: &Site, issue: &Value) -> Option<u32> {
    let (project, id) = {
        let key = text(issue, "/fields/parent/key");
        let (project, id) = key.rsplit_once('-')?;
        (project.to_owned(), id.parse().ok()?)
    };
    project.eq_ignore_ascii_case(site.key).then_some(id)
}

/// A value of a custom field as words. Rich text is HTML.
pub(crate) fn plain(value: &Value) -> String {
    match value {
        Value::String(said) => said.clone(),
        Value::Number(count) => count.as_f64().map_or_else(|| count.to_string(), |n| n.to_string()),
        Value::Bool(flag) => flag.to_string(),
        Value::Array(all) => all.iter().map(plain).filter(|v| !v.is_empty()).collect::<Vec<_>>().join("; "),
        Value::Object(_) if text(value, "/type") == "doc" => to_html(value),
        Value::Object(_) => ["/displayName", "/value", "/name"].iter().map(|p| text(value, p)).find(|v| !v.is_empty()).unwrap_or_default(),
        Value::Null => String::new(),
    }
}

/// The fields of an issue with the names of Azure DevOps. A custom field keeps its id.
pub(crate) fn named_fields(shape: &Shape, item: &WorkItem, issue: &Value) -> BTreeMap<String, String> {
    let hours = |value: Option<Hours>| value.map(|h| h.to_string()).unwrap_or_default();
    let known = [
        (KIND, item.kind.clone()),
        (field::TITLE, item.title.clone()),
        (field::STATE, item.state.clone()),
        (field::ASSIGNEE, item.assigned_to.clone()),
        (field::AREA, item.area.clone()),
        (field::ITERATION, item.iteration.clone()),
        (field::TAGS, item.tags.clone()),
        (field::PRIORITY, item.priority.map(|p| p.to_string()).unwrap_or_default()),
        (field::DESCRIPTION, item.description_html.clone()),
        (field::ESTIMATE, hours(item.original_estimate)),
        (field::REMAINING, hours(item.remaining_work)),
        (field::START, item.start_date.clone().unwrap_or_default()),
        (field::FINISH, item.finish_date.clone().unwrap_or_default()),
    ];
    let custom = shape.customs.iter().filter_map(|c| Some((c.id.clone(), plain(issue.get("fields")?.get(&c.id)?))));
    known.into_iter().map(|(name, value)| (name.to_owned(), value)).chain(custom).filter(|(_, value)| !value.is_empty()).collect()
}

/// The number of comments, when the list read the field `comment`.
pub(crate) fn comment_count(issue: &Value) -> u32 {
    number(issue, "/fields/comment/total").unwrap_or_default()
}
