//! One issue in full: the form, the detail with comments and history, and what its fields accept.

use serde_json::Value;

use crate::ado_http::client::{AdoError, ErrorKind, segment};
use crate::ado_http::read_helpers::{list, number, text};
use crate::connectors::jira_client::{Kind, Shape, Site, moment, plain_words, quoted, revision};
use crate::connectors::jira_fields::{Custom, CustomKind, item_ref, named_fields, person, plain, split_key, work_item};
use crate::connectors::jira_text::{editable, to_html};
use crate::connectors::provider::item_page;
use crate::data::write_edits::{ItemRel, field};
use crate::model::{
    Comment, FieldChange, FieldRule, FileRef, HistoryEntry, ItemComment, ItemDetail, ItemForm, ItemLink, ItemRef, KindInfo, LinkTarget,
    Person, Relation, WorkItem,
};

pub(crate) const PARENT: &str = "System.LinkTypes.Hierarchy-Reverse";
pub(crate) const CHILD: &str = "System.LinkTypes.Hierarchy-Forward";
const CHILDREN: usize = 200;
const HISTORY: usize = 50;
const PEOPLE: usize = 50;

/// The name in the history of Jira, and the name in the app.
const TRACKED: [(&str, &str); 14] = [
    ("status", "State"),
    ("assignee", "Assignee"),
    ("summary", "Title"),
    ("Sprint", "Sprint"),
    ("Component", "Area"),
    ("labels", "Tags"),
    ("priority", "Priority"),
    ("timeestimate", "Remaining"),
    ("timeoriginalestimate", "Estimate"),
    ("Start date", "Start date"),
    ("duedate", "Finish date"),
    ("description", "Description"),
    ("Link", "Links"),
    ("RemoteIssueLink", "Links"),
];

fn not_an_issue(site: &Site) -> AdoError {
    site.client.error(ErrorKind::Unexpected, "read issue", "the reply has no issue")
}

pub(crate) fn comment(site: &Site, value: &Value) -> ItemComment {
    let html = value.get("body").map(to_html).unwrap_or_default();
    let author = value.get("author").map(person).unwrap_or_default();
    let id = text(value, "/id").parse().unwrap_or_default();
    ItemComment {
        id,
        version: revision(&text(value, "/updated")),
        mine: !author.id.is_empty() && author.id == site.me.id,
        author,
        source: (id > 0 && editable(&html)).then(|| html.clone()),
        html,
        when: moment(&text(value, "/created")),
    }
}

/// The newest comments first, as Jira sends them.
pub(crate) fn raw_comments(site: &Site, id: u32) -> Result<Vec<Value>, AdoError> {
    let path = format!("/rest/api/3/issue/{}/comment?orderBy=-created&maxResults=100", segment(&site.issue_key(id)));
    Ok(list(&site.client.get(&path, "read comments")?, "comments").to_vec())
}

fn history(site: &Site, id: u32) -> Result<Vec<HistoryEntry>, AdoError> {
    let mut entries: Vec<HistoryEntry> = raw_history(site, id)?.iter().filter_map(entry).collect();
    entries.sort_by(|a, b| b.when.cmp(&a.when));
    entries.truncate(HISTORY);
    Ok(entries)
}

/// The last changes. Jira counts from the oldest one, so a long history needs a second request.
pub(crate) fn raw_history(site: &Site, id: u32) -> Result<Vec<Value>, AdoError> {
    const PAGE: u32 = 100;
    let path = format!("/rest/api/3/issue/{}/changelog?maxResults={PAGE}&startAt=", segment(&site.issue_key(id)));
    let mut reply = site.client.get(&format!("{path}0"), "read history")?;
    if let Some(total) = number(&reply, "/total").filter(|total| *total > PAGE) {
        reply = site.client.get(&format!("{path}{}", total - PAGE), "read history")?;
    }
    Ok(list(&reply, "values").to_vec())
}

fn entry(value: &Value) -> Option<HistoryEntry> {
    let hours = |seconds: String| seconds.parse::<f64>().map_or(String::new(), |s| (s / 3600.0).to_string());
    let mut changes: Vec<FieldChange> = Vec::new();
    for change in list(value, "items") {
        let name = text(change, "/field");
        let Some((_, label)) = TRACKED.iter().find(|t| t.0.eq_ignore_ascii_case(&name)) else { continue };
        let (old, new) = (text(change, "/fromString"), text(change, "/toString"));
        let (old, new) = match *label {
            "Description" => (String::new(), String::new()),
            "Remaining" | "Estimate" => (hours(text(change, "/from")), hours(text(change, "/to"))),
            "Start date" | "Finish date" => (text(change, "/from"), text(change, "/to")),
            _ => (old, new),
        };
        changes.push(FieldChange { field: (*label).into(), old, new });
    }
    let entry = HistoryEntry { author: text(value, "/author/displayName"), when: moment(&text(value, "/created")), changes };
    (!entry.changes.is_empty()).then_some(entry)
}

fn children(site: &Site, id: u32) -> Result<Vec<ItemRef>, AdoError> {
    let jql = format!("parent = {} ORDER BY key", quoted(&site.issue_key(id)));
    let fields = ["summary", "status", "issuetype", "assignee", "timeestimate"];
    Ok(site.search(&jql, &fields, CHILDREN, "read child issues")?.issues.iter().filter_map(|v| item_ref(site, v)).collect())
}

fn web_links(site: &Site, id: u32) -> Result<Vec<Value>, AdoError> {
    let path = format!("/rest/api/3/issue/{}/remotelink", segment(&site.issue_key(id)));
    Ok(site.client.get(&path, "read web links")?.as_array().cloned().unwrap_or_default())
}

/// The words of a link from this issue, and the issue at the other end.
fn other_end(link: &Value) -> Option<(String, &Value, bool)> {
    match (link.get("inwardIssue"), link.get("outwardIssue")) {
        (Some(issue), _) => Some((text(link, "/type/inward"), issue, true)),
        (_, Some(issue)) => Some((text(link, "/type/outward"), issue, false)),
        _ => None,
    }
}

fn capital(words: &str) -> String {
    let mut chars = words.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

struct Around {
    children: Vec<ItemRef>,
    webs: Vec<Value>,
    comments: Vec<Value>,
    errors: Vec<String>,
}

/// What is not in the issue itself. A part that fails leaves a line, and the rest still shows.
fn around(site: &Site, id: u32) -> Around {
    std::thread::scope(|scope| {
        let children = scope.spawn(|| children(site, id));
        let webs = scope.spawn(|| web_links(site, id));
        let comments = raw_comments(site, id);
        let children = children.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic));
        let webs = webs.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic));
        let mut errors = Vec::new();
        let children = keep(children, &mut errors);
        let webs = keep(webs, &mut errors);
        let comments = keep(comments, &mut errors);
        Around { children, webs, comments, errors }
    })
}

fn keep<T: Default>(result: Result<T, AdoError>, errors: &mut Vec<String>) -> T {
    result.unwrap_or_else(|error| {
        errors.push(error.to_string());
        T::default()
    })
}

pub(crate) fn detail(site: &Site, id: u32) -> Result<ItemDetail, AdoError> {
    let shape = site.shape()?;
    let issue = site.issue(id)?;
    let item = work_item(site, &shape, &issue).ok_or_else(|| not_an_issue(site))?;
    let (around, history) = std::thread::scope(|scope| {
        let history = scope.spawn(|| history(site, id));
        (around(site, id), history.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)))
    });
    let mut errors = around.errors;
    let history = keep(history, &mut errors);
    let fields = issue.get("fields").unwrap_or(&Value::Null);
    let linked = list(fields, "issuelinks").iter().filter_map(|link| {
        let (words, other, _) = other_end(link)?;
        Some(ItemLink { relation: capital(&words), target: LinkTarget::Item(item_ref(site, other)?) })
    });
    let webs = around.webs.iter().map(|web| ItemLink {
        relation: Some(text(web, "/object/title")).filter(|t| !t.is_empty()).unwrap_or_else(|| "Web link".into()),
        target: LinkTarget::Address(text(web, "/object/url")),
    });
    Ok(ItemDetail {
        parent: fields.get("parent").and_then(|parent| item_ref(site, parent)),
        children: around.children,
        links: linked.chain(webs).collect(),
        comments: around
            .comments
            .iter()
            .map(|c| Comment {
                author: text(c, "/author/displayName"),
                body: c.get("body").map(to_html).unwrap_or_default(),
                when: moment(&text(c, "/created")),
            })
            .collect(),
        history,
        errors,
        item,
    })
}

/// The name of a link in Azure DevOps, where it has one. `inward`: the words are those of the other issue.
fn relation_name(link: &Value, words: &str, inward: bool) -> String {
    let rel = match (text(link, "/type/name").to_lowercase().as_str(), inward) {
        ("relates", _) => ItemRel::Related,
        ("blocks", true) => ItemRel::Predecessor,
        ("blocks", false) => ItemRel::Successor,
        ("duplicate", true) => ItemRel::Duplicate,
        ("duplicate", false) => ItemRel::DuplicateOf,
        _ => return words.to_owned(),
    };
    rel.name().to_owned()
}

/// The address of a link. The end names what to delete, see `jira_write`.
pub(crate) fn link_address(site: &Site, link: &Value) -> String {
    format!("https://{}/rest/api/3/issueLink/{}", site.host, text(link, "/id"))
}

fn relations(site: &Site, item: &WorkItem, issue: &Value, around: &Around) -> Vec<Relation> {
    let own = |r: &ItemRef| r.org.eq_ignore_ascii_case(&item.org).then_some(r.id);
    let page = |r: &ItemRef| item_page(&r.org, &r.project, r.id);
    let family = |rel: &str, name: &str, r: &ItemRef| Relation {
        rel: rel.into(),
        url: page(r),
        name: name.into(),
        comment: r.title.clone(),
        item: own(r),
    };
    let fields = issue.get("fields").unwrap_or(&Value::Null);
    let parent = fields.get("parent").and_then(|parent| item_ref(site, parent));
    let mut out: Vec<Relation> = parent.iter().map(|r| family(PARENT, "Parent", r)).collect();
    out.extend(around.children.iter().map(|r| family(CHILD, "Child", r)));
    out.extend(list(fields, "issuelinks").iter().filter_map(|link| {
        let (words, other, inward) = other_end(link)?;
        let (org, _, id) = split_key(site, &text(other, "/key"))?;
        let here = org.eq_ignore_ascii_case(&item.org);
        Some(Relation {
            rel: relation_name(link, &words, inward),
            url: link_address(site, link),
            name: if here { capital(&words) } else { format!("{} {}", capital(&words), text(other, "/key")) },
            comment: text(other, "/fields/summary"),
            item: here.then_some(id),
        })
    }));
    out.extend(around.webs.iter().map(|web| Relation {
        rel: "Hyperlink".into(),
        url: text(web, "/object/url"),
        name: String::new(),
        comment: text(web, "/object/title"),
        item: None,
    }));
    out
}

pub(crate) fn form(site: &Site, id: u32) -> Result<ItemForm, AdoError> {
    let shape = site.shape()?;
    let issue = site.issue(id)?;
    let item = work_item(site, &shape, &issue).ok_or_else(|| not_an_issue(site))?;
    let around = around(site, id);
    Ok(ItemForm {
        assignee: issue.pointer("/fields/assignee").filter(|a| a.is_object()).map(person),
        fields: named_fields(&shape, &item, &issue),
        markdown: Vec::new(),
        relations: relations(site, &item, &issue, &around),
        files: list(issue.get("fields").unwrap_or(&Value::Null), "attachment")
            .iter()
            .map(|f| FileRef {
                url: format!("https://{}{}", site.host, file_path(&text(f, "/id"))),
                name: text(f, "/filename"),
                size: f.get("size").and_then(Value::as_u64).unwrap_or_default(),
            })
            .collect(),
        comments: around.comments.iter().map(|c| comment(site, c)).collect(),
        notes: around.errors,
        item,
    })
}

fn file_path(id: &str) -> String {
    format!("/rest/api/3/attachment/content/{id}")
}

/// The content of an attachment. Only an address that `form` made for this site is opened.
pub(crate) fn file(site: &Site, url: &str, max_bytes: u64) -> Result<Vec<u8>, AdoError> {
    let id = url.strip_prefix(&format!("https://{}{}", site.host, file_path(""))).filter(|id| !id.is_empty() && is_number(id));
    let Some(id) = id else {
        return Err(site.client.error(ErrorKind::Blocked, "read attachment", "this is not an attachment of this Jira site"));
    };
    // Without this Jira sends the reader to another host, and no token goes there.
    let bytes = site.client.bytes(&format!("{}?redirect=false", file_path(id)), max_bytes, "read attachment")?;
    let large = || format!("the file is larger than {} MB. Open it in Jira", max_bytes / 1024 / 1024);
    bytes.ok_or_else(|| site.client.error(ErrorKind::Unexpected, "read attachment", large()))
}

pub(crate) fn is_number(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

/// Jira tells the steps of a workflow only for one issue, so here each state can go to each other one.
/// The write asks Jira which steps the issue has, and says so when there is none.
pub(crate) fn kind_info(kind: &Kind, fields: Vec<FieldRule>) -> KindInfo {
    let states: Vec<String> = kind.states.iter().map(|s| s.1.clone()).collect();
    let others = |from: &String| states.iter().filter(|to| *to != from).cloned().collect();
    let start = kind.states.iter().filter(|s| s.2 == "Proposed").map(|s| s.1.clone()).collect();
    KindInfo {
        name: kind.name.clone(),
        states: kind.states.iter().map(|s| (s.1.clone(), s.2.clone())).collect(),
        moves: states.iter().map(|from| (from.clone(), others(from))).chain([(String::new(), start)]).collect(),
        fields,
    }
}

pub(crate) fn kind(site: &Site, name: &str) -> Result<KindInfo, AdoError> {
    let shape = site.shape()?;
    let kinds = site.kinds()?;
    let Some(kind) = kinds.iter().find(|k| k.name.eq_ignore_ascii_case(name)) else {
        return Err(site.client.error(ErrorKind::NotFound, "read issue type", format!("this project has no issue type {name}")));
    };
    let path = format!("/rest/api/3/issue/createmeta/{}/issuetypes/{}", segment(site.key), segment(&kind.id));
    let rows = site.rows(&path, "fields", "read field rules")?;
    Ok(kind_info(kind, rows.iter().flat_map(|row| rules(&shape, row)).collect()))
}

fn rules(shape: &Shape, row: &Value) -> Vec<FieldRule> {
    let id = [text(row, "/fieldId"), text(row, "/key")].into_iter().find(|id| !id.is_empty()).unwrap_or_default();
    let flag = |name: &str| row.get(name).and_then(Value::as_bool).unwrap_or_default();
    let required = flag("required") && !flag("hasDefaultValue");
    let rule = |field: &str, allowed: Vec<String>, help: String| FieldRule {
        field: field.to_owned(),
        name: text(row, "/name"),
        required,
        allowed,
        default: row.get("defaultValue").map(plain).filter(|v| !v.is_empty()),
        help,
    };
    let allowed = || list(row, "allowedValues").iter().map(plain).filter(|v| !v.is_empty()).collect::<Vec<_>>();
    let known = match id.as_str() {
        "summary" => field::TITLE,
        "description" => field::DESCRIPTION,
        "assignee" => field::ASSIGNEE,
        "labels" => field::TAGS,
        "components" => field::AREA,
        "duedate" => field::FINISH,
        "priority" => {
            let offered: Vec<String> = list(row, "allowedValues").iter().map(|v| text(v, "/id")).collect();
            let ranks = shape.priorities.iter().enumerate().filter(|(_, p)| offered.is_empty() || offered.contains(&p.0));
            let (numbers, names) = ranks.map(|(at, p)| ((at + 1).to_string(), format!("{} = {}", at + 1, p.1))).unzip::<_, _, _, Vec<_>>();
            let own = text(row, "/defaultValue/id");
            let default = shape.priorities.iter().position(|p| p.0 == own).map(|at| (at + 1).to_string());
            return vec![FieldRule { default, ..rule(field::PRIORITY, numbers, names.join(", ")) }];
        }
        "timetracking" => {
            let hours = |field: &str, name: &str| FieldRule { name: name.into(), ..rule(field, Vec::new(), "Hours".into()) };
            return vec![hours(field::ESTIMATE, "Original estimate"), hours(field::REMAINING, "Remaining estimate")];
        }
        // The form asks for these in its own way.
        "issuetype" | "project" | "parent" | "issuelinks" | "attachment" => return Vec::new(),
        id if shape.sprint.as_deref() == Some(id) => field::ITERATION,
        id if shape.start.as_deref() == Some(id) => field::START,
        id => {
            // A field that the app cannot fill only matters when Jira insists on it.
            let custom = shape.customs.iter().any(|c| c.id == id);
            return if custom || required { vec![rule(id, allowed(), String::new())] } else { Vec::new() };
        }
    };
    vec![rule(known, allowed(), String::new())]
}

/// The people that can get an issue of this project.
pub(crate) fn people(site: &Site, wanted: &str) -> Result<Vec<Person>, AdoError> {
    let path = format!(
        "/rest/api/3/user/assignable/search?project={}&query={}&maxResults={PEOPLE}",
        segment(site.key),
        segment(plain_words(wanted).as_str())
    );
    let reply = site.client.get(&path, "find people")?;
    let real = |p: &&Value| {
        p.get("active").and_then(Value::as_bool).unwrap_or(true) && !["app", "customer"].contains(&text(p, "/accountType").as_str())
    };
    let mut people: Vec<Person> = reply.as_array().into_iter().flatten().filter(real).map(person).collect();
    people.retain(|p| !p.unique.is_empty());
    people.sort_by_key(|p| p.name.to_lowercase());
    Ok(people)
}

pub(crate) fn labels(site: &Site) -> Result<Vec<String>, AdoError> {
    site.client.remembered("jira labels", "", crate::ado_http::read_helpers::PROJECTS_KEPT, || {
        let rows = site.rows("/rest/api/3/label", "values", "read labels")?;
        Ok(rows.iter().filter_map(Value::as_str).map(str::to_owned).collect())
    })
}

pub(crate) fn components(site: &Site) -> Result<Vec<(String, String)>, AdoError> {
    let reply = site.client.get(&format!("/rest/api/3/project/{}/components", segment(site.key)), "read components")?;
    Ok(reply.as_array().into_iter().flatten().map(|c| (text(c, "/id"), text(c, "/name"))).collect())
}

pub(crate) fn custom<'s>(shape: &'s Shape, field: &str) -> Option<&'s Custom> {
    shape.customs.iter().find(|c| c.id.eq_ignore_ascii_case(field))
}

/// If a field holds rich text.
pub(crate) fn is_rich(shape: &Shape, field: &str) -> bool {
    field == field::DESCRIPTION || custom(shape, field).is_some_and(|c| c.kind == CustomKind::Rich)
}
