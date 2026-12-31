//! What the forms and the pickers need: one issue with its fields, issue types, milestones, labels,
//! people, branches and workflow runs.

use std::time::Duration;

use serde_json::Value;

use crate::accounts::credentials::Import;
use crate::ado_http::client::{AdoError, Transport, segment};
use crate::ado_http::read_helpers::{list, number, text};
use crate::connectors::github_client::{Hub, first, fold, login_of, person, readers, switched_off, wait, whole};
use crate::connectors::github_items::{
    ISSUE, assignees, children_of, item_comments, keep, kind_info, kind_states, parent_id, parent_of, raw_issue, shown_assignee, work_item,
};
use crate::connectors::github_text::editable;
use crate::data::read_dispatch::Reply;
use crate::data::write_edits::{ItemRel, field};
use crate::dates::Day;
use crate::model::{
    Branch, BuildInfo, ItemForm, ItemRef, ItemSet, KindInfo, Person, PrKey, Project, Relation, Repo, Sprint, SprintPlan, TreeNode, WorkItem,
};

const PICKS_KEPT: Duration = Duration::from_secs(10 * 60);
pub(crate) const PARENT: &str = "System.LinkTypes.Hierarchy-Reverse";

fn form(hub: &Hub, id: u32) -> Result<Option<ItemForm>, AdoError> {
    let issue = raw_issue(hub, id)?;
    let Some(item) = work_item(hub, &issue) else { return Ok(None) };
    let mut notes = Vec::new();
    let count = number(&issue, "/comments").unwrap_or_default();
    let has_children = issue.pointer("/sub_issues_summary/total").and_then(Value::as_u64) != Some(0);
    let (comments, parent, children) = std::thread::scope(|scope| {
        let comments = scope.spawn(|| item_comments(hub, id, count));
        let parent = scope.spawn(|| parent_of(hub, id));
        let children = if has_children { children_of(hub, id) } else { Ok(Vec::new()) };
        (wait(comments), wait(parent), children)
    });
    let comments = keep(comments, &mut notes);
    let relation = |rel: &str, issue: &Value| Relation {
        rel: rel.to_owned(),
        url: text(issue, "/html_url"),
        name: text(issue, "/title"),
        comment: String::new(),
        item: number(issue, "/number"),
    };
    let mut relations: Vec<Relation> = keep(parent, &mut notes).iter().map(|p| relation(PARENT, p)).collect();
    relations.extend(keep(children, &mut notes).iter().map(|c| relation(ItemRel::Child.name(), c)));
    let others: Vec<String> = assignees(&issue).into_iter().filter(|a| *a != item.assigned_to).collect();
    if !others.is_empty() {
        notes.push(format!("Also assigned to {}. A new assignee takes the place of {} only.", others.join(", "), item.assigned_to));
    }
    let markdown = if editable(&text(&issue, "/body")).is_none() { vec![field::DESCRIPTION.to_owned()] } else { Vec::new() };
    let fields = [
        ("System.WorkItemType", &item.kind),
        (field::TITLE, &item.title),
        (field::STATE, &item.state),
        (field::ASSIGNEE, &item.assigned_to),
        (field::ITERATION, &item.iteration),
        (field::TAGS, &item.tags),
        (field::DESCRIPTION, &item.description_html),
    ];
    Ok(Some(ItemForm {
        assignee: shown_assignee(hub, &issue).map(|login| person(&login)),
        fields: fields.into_iter().filter(|f| !f.1.is_empty()).map(|(name, value)| (name.to_owned(), value.clone())).collect(),
        markdown,
        relations,
        files: Vec::new(),
        comments,
        notes,
        item,
    }))
}

pub(crate) fn load_form(web: &dyn Transport, found: &Import, wanted: &ItemRef) -> Result<ItemForm, String> {
    let place = Project { org: wanted.org.clone(), project: wanted.project.clone(), account: wanted.account.clone() };
    let hubs = readers(web, found, &place)?;
    let (form, hub) = first(&hubs, |hub| form(hub, wanted.id))?;
    let mut form = form.ok_or_else(|| format!("{} is a pull request, not an issue.", wanted.id))?;
    if !hub.is_me(&wanted.account) && !wanted.account.is_empty() {
        form.notes.push(format!("read with {}; {} could not read it", hub.login, wanted.account));
    }
    Ok(form)
}

/// The issue types of the organization. A repository of a person has none, and a token may not read
/// them, so there every issue is an "Issue".
pub(crate) fn issue_types(hub: &Hub) -> Vec<String> {
    let read = || match hub.client.get(&format!("/orgs/{}/issue-types", segment(hub.names().0)), "read issue types") {
        Ok(types) => {
            let on = |t: &&Value| t.get("is_enabled").and_then(Value::as_bool) != Some(false);
            Ok(types.as_array().into_iter().flatten().filter(on).map(|t| text(t, "/name")).filter(|n| !n.is_empty()).collect::<Vec<_>>())
        }
        Err(error) if matches!(error.status, Some(403 | 404)) => Ok(Vec::new()),
        Err(error) => Err(error),
    };
    hub.client.remembered("github issue types", "", PICKS_KEPT, read).unwrap_or_default()
}

pub(crate) fn kinds(hub: &Hub) -> Vec<KindInfo> {
    let mut names = issue_types(hub);
    if !names.iter().any(|n| n.eq_ignore_ascii_case(ISSUE)) {
        names.insert(0, ISSUE.to_owned());
    }
    names.iter().map(|name| kind_info(name)).collect()
}

pub(crate) struct Milestone {
    pub(crate) number: u32,
    pub(crate) open: bool,
    pub(crate) sprint: Sprint,
}

/// A milestone has no start. The day it was made is used, so that the app can find the current one.
pub(crate) fn milestones(hub: &Hub) -> Result<Vec<Milestone>, AdoError> {
    let rows = switched_off(hub.client.list(&hub.at("/milestones?state=all&sort=due_on&direction=desc"), "list milestones"))?;
    let day = |row: &Value, path: &str| row.pointer(path).and_then(Value::as_str).map(str::to_owned);
    Ok(rows
        .iter()
        .filter_map(|row| {
            let number = number(row, "/number")?;
            let (due, closed) = (day(row, "/due_on"), day(row, "/closed_at"));
            let title = text(row, "/title");
            Some(Milestone {
                number,
                open: text(row, "/state") != "closed",
                sprint: Sprint {
                    id: number.to_string(),
                    name: title.clone(),
                    path: title,
                    start: day(row, "/created_at"),
                    // A milestone that was closed early ended on that day.
                    finish: match (due, closed) {
                        (Some(due), Some(closed)) => Some(due.min(closed)),
                        (due, closed) => due.or(closed),
                    },
                },
            })
        })
        .collect())
}

/// The open milestones that have a due date and are not over.
pub(crate) fn current(all: &[Milestone], today: Day) -> impl Iterator<Item = &Sprint> {
    let day = |text: &Option<String>| text.as_deref().and_then(Day::from_iso);
    all.iter()
        .filter(move |m| m.open && day(&m.sprint.start).is_none_or(|d| d <= today) && day(&m.sprint.finish).is_some_and(|d| today <= d))
        .map(|m| &m.sprint)
}

pub(crate) fn load_plan(web: &dyn Transport, found: &Import, place: &Project) -> Result<Reply, String> {
    let hubs = readers(web, found, place)?;
    let (all, hub) = first(&hubs, milestones)?;
    let notes =
        if all.is_empty() { vec!["This repository has no milestones. Make one on GitHub to plan with it.".to_owned()] } else { Vec::new() };
    Ok(Reply::Sprints(SprintPlan {
        team: None,
        teams: Vec::new(),
        sprints: all.into_iter().map(|m| m.sprint).collect(),
        kinds: kinds(hub).iter().map(|kind| kind_states(&kind.name)).collect(),
        reader: hub.login.clone(),
        notes,
    }))
}

/// Items with their parents, as the tables show them.
pub(crate) fn item_set(hub: &Hub, issues: &[Value], notes: Vec<String>) -> ItemSet {
    let pairs: Vec<(WorkItem, Option<u32>)> =
        issues.iter().filter_map(|issue| Some((work_item(hub, issue)?, parent_id(hub, issue)))).collect();
    ItemSet {
        rows: pairs.iter().map(|(item, parent)| (item.id, *parent)).collect(),
        items: pairs.into_iter().map(|pair| pair.0).collect(),
        reader: hub.login.clone(),
        notes,
    }
}

pub(crate) fn load_sprint_items(web: &dyn Transport, found: &Import, place: &Project, sprint: &Sprint) -> Result<Reply, String> {
    let hubs = readers(web, found, place)?;
    let number: u32 = sprint.id.parse().map_err(|_| format!("{} is not a milestone of GitHub.", sprint.name))?;
    let read =
        |hub: &Hub| crate::connectors::github_items::issues(hub, &format!("state=all&milestone={number}"), "list issues of the milestone");
    let (issues, hub) = first(&hubs, read)?;
    Ok(Reply::Items(item_set(hub, &issues, Vec::new())))
}

/// The milestones as a tree with one level. The repository itself stands for "no milestone".
pub(crate) fn iteration_tree(hub: &Hub) -> Result<TreeNode, AdoError> {
    let leaf = |sprint: Sprint| TreeNode {
        id: sprint.id,
        name: sprint.name,
        path: sprint.path,
        start: sprint.start,
        finish: sprint.finish,
        children: Vec::new(),
    };
    let project = &hub.connection.project;
    Ok(TreeNode {
        name: project.clone(),
        path: project.clone(),
        children: milestones(hub)?.into_iter().filter(|m| m.open).map(|m| leaf(m.sprint)).collect(),
        ..TreeNode::default()
    })
}

pub(crate) fn tags(hub: &Hub) -> Result<Vec<String>, AdoError> {
    let rows = hub.client.list(&hub.at("/labels"), "list labels")?;
    Ok(rows.iter().map(|l| text(l, "/name")).filter(|n| !n.is_empty()).collect())
}

/// The people who can get an issue or a review in this repository.
pub(crate) fn people(hub: &Hub, wanted: &str) -> Result<Vec<Person>, AdoError> {
    let all = hub.client.remembered("github people", "", PICKS_KEPT, || {
        let rows = hub.client.list(&hub.at("/assignees"), "list people")?;
        Ok(rows.iter().map(|row| person(&login_of(Some(row)))).collect::<Vec<Person>>())
    })?;
    let wanted = wanted.trim().trim_start_matches('@').to_lowercase();
    Ok(all.into_iter().filter(|p| p.unique.to_lowercase().contains(&wanted)).collect())
}

pub(crate) fn repos(hub: &Hub) -> Result<Vec<Repo>, AdoError> {
    let repo = hub.client.get(&hub.at(""), "read repository")?;
    let id = whole(&repo, "/id").map(|id| id.to_string()).unwrap_or_default();
    let name = text(&repo, "/name");
    // The names of the app come from the address of the connection, which can have other capitals.
    let name = if name.eq_ignore_ascii_case(&hub.connection.project) { hub.connection.project.clone() } else { name };
    Ok(vec![Repo { project_id: id.clone(), id, name, default_branch: text(&repo, "/default_branch") }])
}

pub(crate) fn branches(hub: &Hub, wanted: &str) -> Result<Vec<Branch>, AdoError> {
    let wanted = wanted.trim();
    let row = |name: String, sha: String| Branch { name, commit: sha };
    let rows = hub.client.list(&hub.at("/branches"), "list branches")?;
    let mut out: Vec<Branch> = rows.iter().map(|b| row(text(b, "/name"), text(b, "/commit/sha"))).collect();
    out.retain(|b| b.name.to_lowercase().contains(&wanted.to_lowercase()));
    if out.is_empty() && !wanted.is_empty() {
        // The list stops after some pages. This finds every branch that starts with the words.
        let path = hub.at(&format!("/git/matching-refs/heads/{}", branch_path(wanted)));
        let rows = hub.client.get(&path, "find branches")?;
        let name = |r: &Value| text(r, "/ref").trim_start_matches("refs/heads/").to_owned();
        out = rows.as_array().into_iter().flatten().map(|r| row(name(r), text(r, "/object/sha"))).collect();
    }
    Ok(out)
}

/// A branch or a file in an address. Its slashes stay.
pub(crate) fn branch_path(name: &str) -> String {
    name.split('/').map(segment).collect::<Vec<_>>().join("/")
}

/// The workflow runs of the last commit of a pull request.
pub(crate) fn builds(hub: &Hub, key: &PrKey) -> Result<Vec<BuildInfo>, AdoError> {
    let pull = hub.client.get(&hub.at(&format!("/pulls/{}", key.id)), "read pull request")?;
    let path = hub.at(&format!("/actions/runs?head_sha={}&per_page=20", segment(&text(&pull, "/head/sha"))));
    let reply = hub.client.get(&path, "read workflow runs")?;
    Ok(list(&reply, "workflow_runs")
        .iter()
        .map(|run| BuildInfo {
            id: fold(whole(run, "/id").unwrap_or_default()),
            name: text(run, "/name"),
            number: whole(run, "/run_number").map(|n| n.to_string()).unwrap_or_default(),
            // The words of Azure DevOps, which the screens know.
            status: match text(run, "/status").as_str() {
                "completed" => "completed",
                "in_progress" => "inProgress",
                _ => "notStarted",
            }
            .to_owned(),
            result: match text(run, "/conclusion").as_str() {
                "success" | "neutral" | "skipped" => "succeeded",
                "cancelled" => "canceled",
                "" => "",
                _ => "failed",
            }
            .to_owned(),
            finished: if text(run, "/status") == "completed" { text(run, "/updated_at") } else { String::new() },
            url: text(run, "/html_url"),
        })
        .collect())
}

/// The fields of an issue that the app can write, for the check of a form.
pub(crate) fn kind(hub: &Hub, wanted: &str) -> KindInfo {
    // The app offers the types of Azure DevOps for a new item. A type that is not here becomes an issue.
    let known = kinds(hub).into_iter().find(|k| k.name.eq_ignore_ascii_case(wanted));
    known.unwrap_or_else(|| KindInfo { name: wanted.to_owned(), ..kind_info(ISSUE) })
}
