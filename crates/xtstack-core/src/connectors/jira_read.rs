//! Lists of issues, search, and the answers for the pickers.

use serde_json::Value;

use crate::accounts::credentials::{Connection, Import};
use crate::ado_http::client::{AdoError, ErrorKind, Transport};
use crate::ado_http::read_helpers::{is_expected, is_refused, par_map};
use crate::connectors::connector::Connector;
use crate::connectors::jira::Jira;
use crate::connectors::jira_client::{Site, first, is_routed, open_all, plain_words, quoted, updated_since};
use crate::connectors::jira_fields::{item_ref, work_item};
use crate::connectors::jira_form::{comment, components, file, form, is_number, kind, kind_info, labels, people, raw_comments};
use crate::connectors::jira_sprint::{RESULTS, columns, item_set, iterations};
use crate::connectors::jira_text::mentions;
use crate::connectors::provider::{item_name, org_name};
use crate::data::live_pulse::reader;
use crate::data::read_dispatch::{Data, Read};
use crate::model::{Account, Area, Fault, ItemComment, ItemRef, ItemSet, Project, Snapshot, TreeNode, WorkItem};
use crate::work_items::read_item_lists::{ItemLists, TaskFilter};
use crate::work_items::search_items::{Link, Matches};

const SEARCHED: usize = 200;
const TALKED: usize = 50;

/// The open issues of the user in one project.
fn my_items(site: &Site) -> Result<(Vec<WorkItem>, bool), AdoError> {
    let shape = site.shape()?;
    let jql = format!("{} AND assignee = currentUser() AND statusCategory != Done ORDER BY updated DESC", site.in_project());
    let found = site.sure(site.search(&jql, &shape.fields(&[]), RESULTS, "read your issues")?)?;
    Ok((found.issues.iter().filter_map(|issue| work_item(site, &shape, issue)).collect(), found.cut))
}

pub(crate) fn snapshot(web: &dyn Transport, found: &Import) -> Snapshot {
    let mut out = Snapshot { errors: found.problems.clone(), ..Snapshot::default() };
    let connections: Vec<&Connection> = found.connections.iter().collect();
    let mut refused = Vec::new();
    let sites = open_all(web, &connections, false, &mut refused);
    for site in &sites {
        if !out.accounts.iter().any(|a| a.sign_in_name.eq_ignore_ascii_case(&site.account)) {
            out.accounts.push(Account { sign_in_name: site.account.clone(), display_name: site.me.name.clone() });
        }
        if !out.projects.contains(&site.place()) {
            out.projects.push(site.place());
        }
    }
    let mut fault = |connection: &Connection, area: Area, error: &AdoError| {
        out.faults.push(Fault {
            org: connection.org.clone(),
            account: connection.account.clone().unwrap_or_default(),
            area,
            refused: matches!(error.kind, ErrorKind::NotSignedIn | ErrorKind::Unauthorized | ErrorKind::Forbidden),
            text: error.to_string(),
        });
        out.errors.push(error.to_string());
    };
    refused.iter().for_each(|(connection, error)| fault(connection, Area::SignIn, error));
    for (site, read) in sites.iter().zip(par_map(&sites, my_items)) {
        match read {
            Ok((items, cut)) => {
                if cut {
                    let hint = format!("showing only the {RESULTS} issues that changed last");
                    fault(site.connection, Area::Items, &site.client.error(ErrorKind::Unexpected, "read your issues", hint));
                }
                for item in items {
                    if !out.work_items.iter().any(|i| i.id == item.id && i.org.eq_ignore_ascii_case(&item.org)) {
                        out.work_items.push(item);
                    }
                }
            }
            Err(error) if is_expected(&error) && !is_routed(found, site.connection) => {}
            Err(error) => fault(site.connection, Area::Items, &error),
        }
    }
    out.work_items.sort_by(|a, b| b.changed.cmp(&a.changed));
    out
}

pub(crate) fn items(web: &dyn Transport, found: &Import, skip: &[String]) -> ItemLists {
    let mut out = ItemLists::default();
    let (held, connections): (Vec<&Connection>, Vec<&Connection>) =
        found.connections.iter().partition(|c| skip.contains(&reader(&c.org, &c.key)));
    let place = |c: &Connection| (c.org.clone(), c.project.clone());
    out.missing.extend(held.into_iter().map(place));
    let mut refused = Vec::new();
    let sites = open_all(web, &connections, false, &mut refused);
    let mut lost = |connection: &Connection, error: &AdoError| {
        out.missing.push(place(connection));
        out.again |= !is_refused(error);
    };
    refused.iter().for_each(|(connection, error)| lost(connection, error));
    let mut items: Vec<WorkItem> = Vec::new();
    for (site, read) in sites.iter().zip(par_map(&sites, my_items)) {
        match read {
            Ok((read, _)) => {
                for item in read {
                    if !items.iter().any(|i| i.id == item.id && i.org.eq_ignore_ascii_case(&item.org)) {
                        items.push(item);
                    }
                }
            }
            Err(error) if is_expected(&error) && !is_routed(found, site.connection) => {}
            Err(error) => lost(site.connection, &error),
        }
    }
    items.sort_by(|a, b| b.changed.cmp(&a.changed));
    out.items = items;
    out
}

pub(crate) fn read(web: &dyn Transport, found: &Import, read: &Read) -> Result<Data, String> {
    match read {
        Read::Any(link) => Ok(Data::Any(any(web, found, link))),
        Read::Form(item) => {
            let place = Project { org: item.org.clone(), project: item.project.clone(), account: item.account.clone() };
            let (mut form, reader) = first(web, found, &place, |site| form(site, item.id))?;
            if !reader.eq_ignore_ascii_case(&item.account) {
                form.notes.push(format!("read with {reader}; {} could not read it", item.account));
            }
            Ok(Data::Form(Box::new(form)))
        }
        Read::Kinds(place) => {
            let kinds = first(web, found, place, |site| site.kinds())?.0;
            Ok(Data::Kinds(kinds.iter().map(|k| kind_info(k, Vec::new())).collect()))
        }
        Read::Kind { place, kind: name } => first(web, found, place, |site| kind(site, name)).map(|r| Data::Kind(r.0)),
        Read::Areas(place) => first(web, found, place, areas).map(|r| Data::Tree(r.0)),
        Read::Iterations(place) => first(web, found, place, iterations).map(|r| Data::Tree(r.0)),
        Read::Tags(place) => first(web, found, place, labels).map(|r| Data::Tags(r.0)),
        Read::People { place, wanted } => first(web, found, place, |site| people(site, wanted)).map(|r| Data::People(r.0)),
        // Jira keeps the pictures of people on other hosts, and a token goes only to its own.
        Read::Avatar { .. } => Ok(Data::File(Vec::new())),
        Read::File { place, url, max_bytes } => first(web, found, place, |site| file(site, url, *max_bytes)).map(|r| Data::File(r.0)),
        Read::Search { place, words } => search(web, found, place, words).map(Data::Items),
        Read::Changed { place, since, known } => {
            let jql = |site: &Site| format!("{} AND {} ORDER BY updated DESC", site.in_project(), updated_since(since));
            let read = |site: &Site| {
                let mut set = item_set(site, &jql(site), RESULTS, "read changed issues")?;
                let from = crate::dates::millis(since);
                let new = |i: &WorkItem| crate::dates::millis(&i.changed) > from;
                set.items.retain(|i| new(i) && (known.contains(&i.id) || i.assigned_to == site.me.name));
                set.rows.retain(|row| set.items.iter().any(|i| i.id == row.0));
                Ok(set)
            };
            first(web, found, place, read).map(|r| Data::Items(r.0))
        }
        Read::Mentions { place, days } => first(web, found, place, |site| mentioned(site, *days)).map(|r| Data::Mentions(r.0)),
        Read::Boards { place, team } => first(web, found, place, |site| columns(site, team.as_deref())).map(|r| Data::Boards(r.0)),
        Read::Overview(_) | Read::Compare { .. } | Read::Contributors(_) => Err(Jira.has_no("pull requests")),
        Read::Repos(_) | Read::Branches { .. } => Err(Jira.has_no("code")),
        Read::Builds(_) => Err(Jira.has_no("builds")),
    }
}

fn areas(site: &Site) -> Result<TreeNode, AdoError> {
    let node = |(id, name): (String, String)| TreeNode { id, path: name.clone(), name, ..TreeNode::default() };
    Ok(TreeNode {
        name: site.key.to_owned(),
        path: site.key.to_owned(),
        children: components(site)?.into_iter().map(node).collect(),
        ..TreeNode::default()
    })
}

fn one(site: &Site, id: u32) -> Result<Option<WorkItem>, AdoError> {
    let shape = site.shape()?;
    Ok(work_item(site, &shape, &site.issue(id)?))
}

fn any(web: &dyn Transport, found: &Import, link: &Link) -> Matches {
    let mut out = Matches::default();
    let (only, id) = match link {
        Link::Item { org, id } => (Some(org), *id),
        Link::Bare(id) => (None, *id),
        Link::Pr { .. } => {
            out.notes.push(Jira.has_no("pull requests"));
            return out;
        }
    };
    let mut orgs: Vec<&str> = Vec::new();
    for connection in found.connections.iter().filter(|c| only.is_none_or(|o| o.eq_ignore_ascii_case(&c.org))) {
        if !orgs.iter().any(|o| o.eq_ignore_ascii_case(&connection.org)) {
            orgs.push(&connection.org);
        }
    }
    if let (true, Some(org)) = (orgs.is_empty(), only) {
        out.notes.push(format!("no account can read {} in Jira. Add it in Accounts", org_name(org)));
    }
    let read = par_map(&orgs, |org| {
        let place = Project { org: (*org).to_owned(), ..Project::default() };
        first(web, found, &place, |site| match one(site, id) {
            // Many projects do not have this number. That is an answer.
            Err(error) if error.kind == ErrorKind::NotFound => Ok(None),
            other => other,
        })
    });
    for (org, read) in orgs.iter().zip(read) {
        match read {
            Ok((Some(item), _)) => out.items.push(item),
            Ok((None, _)) => out.notes.push(format!("Jira has no {}, or it is hidden from your accounts", item_name(org, id))),
            Err(error) => out.notes.push(error),
        }
    }
    out
}

fn search(web: &dyn Transport, found: &Import, place: &Project, words: &str) -> Result<ItemSet, String> {
    let raw = words.trim();
    if raw.is_empty() {
        return Err("Enter a word to search for.".into());
    }
    let read = |site: &Site| {
        let start = format!("{}-", site.key.to_lowercase());
        let low = raw.to_lowercase();
        let number = low.strip_prefix(&start).unwrap_or(&low);
        let id = Some(number).filter(|n| is_number(n)).and_then(|n| n.parse::<u32>().ok());
        let said = plain_words(raw);
        let mut set = if said.is_empty() {
            ItemSet { reader: site.account.clone(), ..ItemSet::default() }
        } else {
            let jql = format!("{} AND text ~ {} ORDER BY updated DESC", site.in_project(), quoted(&said));
            item_set(site, &jql, SEARCHED, "search issues")?
        };
        if let Some(id) = id.filter(|id| !set.items.iter().any(|i| i.id == *id)) {
            match one(site, id) {
                Ok(Some(item)) => {
                    set.rows.insert(0, (item.id, None));
                    set.items.insert(0, item);
                }
                Ok(None) => {}
                Err(error) if error.kind == ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
        }
        Ok(set)
    };
    first(web, found, place, read).map(|r| r.0)
}

/// Issues where a comment may mention the user. Jira does not document this query, so the comments decide.
pub(crate) fn mention_query(site: &Site, days: u32) -> String {
    format!("{} AND updated >= -{days}d AND comment ~ currentUser() ORDER BY updated DESC", site.in_project())
}

fn mentioned(site: &Site, days: u32) -> Result<Vec<(ItemRef, ItemComment)>, AdoError> {
    let fields = ["summary", "status", "issuetype", "assignee", "timeestimate"];
    let ask = |jql: &str| site.search(jql, &fields, TALKED, "find mentions");
    let found = match ask(&mention_query(site, days)) {
        Err(error) if error.kind == ErrorKind::Rejected => {
            ask(&format!("{} AND updated >= -{days}d ORDER BY updated DESC", site.in_project()))?
        }
        other => other?,
    };
    let items: Vec<ItemRef> = found.issues.iter().filter_map(|issue| item_ref(site, issue)).collect();
    let mut out = Vec::new();
    for (item, comments) in items.iter().zip(par_map(&items, |item| raw_comments(site, item.id))) {
        let to_me = |c: &&Value| c.get("body").is_some_and(|body| mentions(body, &site.me.id));
        out.extend(comments?.iter().filter(to_me).map(|c| (item.clone(), comment(site, c))).filter(|(_, c)| !c.mine));
    }
    out.sort_by_key(|(_, c)| std::cmp::Reverse(crate::dates::millis(&c.when)));
    Ok(out)
}

/// The filter of the user as JQL. `None`: nothing in this project can match.
fn filter_query(site: &Site, filter: &TaskFilter) -> Result<Option<String>, AdoError> {
    let given = |values: &[String]| -> Vec<String> {
        values.iter().flat_map(|v| v.split(';')).map(|v| v.trim().to_lowercase()).filter(|v| !v.is_empty()).collect()
    };
    let hits = |all: Vec<String>, wanted: &[String]| -> Vec<String> {
        let mut out: Vec<String> = all.into_iter().filter(|v| wanted.iter().any(|w| v.to_lowercase().contains(w))).collect();
        out.sort();
        out.dedup();
        out
    };
    let mut parts = vec![site.in_project()];
    let mut any_of = |name: &str, values: Vec<String>| {
        parts.push(format!("{name} in ({})", values.iter().map(|v| quoted(v)).collect::<Vec<_>>().join(", ")));
        !values.is_empty()
    };
    let (states, kinds) = (given(&filter.states), given(&filter.kinds));
    if !states.is_empty() || !kinds.is_empty() {
        // JQL refuses a name that the site does not have, so only names of this project go into it.
        let known = site.kinds()?;
        let all = known.iter().flat_map(|k| &k.states).map(|s| s.1.clone()).collect();
        if !states.is_empty() && !any_of("status", hits(all, &states)) {
            return Ok(None);
        }
        if !kinds.is_empty() && !any_of("issuetype", hits(known.iter().map(|k| k.name.clone()).collect(), &kinds)) {
            return Ok(None);
        }
    }
    let tags = given(&filter.tags);
    if !tags.is_empty() && !any_of("labels", hits(labels(site)?, &tags)) {
        return Ok(None);
    }
    let names = given(&filter.assignees);
    if !names.is_empty() {
        let mut ids = Vec::new();
        for name in &names {
            if site.account.to_lowercase() == *name {
                ids.push(site.me.id.clone());
            } else {
                ids.extend(people(site, name)?.into_iter().map(|p| p.id));
            }
        }
        if !any_of("assignee", ids) {
            return Ok(None);
        }
    }
    let said = plain_words(&filter.text);
    if said.is_empty() && !filter.text.trim().is_empty() {
        return Ok(None);
    }
    if !said.is_empty() {
        parts.push(format!("summary ~ {}", quoted(&said)));
    }
    Ok(Some(format!("{} ORDER BY updated DESC", parts.join(" AND "))))
}

pub(crate) fn filter_tasks(web: &dyn Transport, found: &Import, places: &[Project], filter: &TaskFilter) -> Result<ItemSet, String> {
    let read = |site: &Site| match filter_query(site, filter)? {
        Some(jql) => item_set(site, &jql, SEARCHED, "filter issues"),
        None => Ok(ItemSet { reader: site.account.clone(), ..ItemSet::default() }),
    };
    let mut out = ItemSet::default();
    let (mut failed, mut answered) = (Vec::new(), false);
    for reply in par_map(places, |place| first(web, found, place, read)) {
        match reply {
            Ok((set, reader)) => {
                answered = true;
                out.reader = reader;
                out.items.extend(set.items);
                out.rows.extend(set.rows);
                out.notes.extend(set.notes);
            }
            Err(error) => failed.push(error),
        }
    }
    if !answered && !failed.is_empty() {
        return Err(failed.join("; "));
    }
    out.notes.extend(failed);
    Ok(out)
}
