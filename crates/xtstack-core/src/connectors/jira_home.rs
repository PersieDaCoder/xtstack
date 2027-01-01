//! Home: your issues with what other people did to them, mentions, and the current sprints.

use std::sync::Mutex;

use serde_json::Value;

use crate::accounts::credentials::{Connection, Import};
use crate::ado_http::client::{AdoError, ErrorKind, Transport};
use crate::ado_http::read_helpers::{list, par_map, text};
use crate::connectors::jira_client::{Site, category, is_routed, moment, open_all, updated_since};
use crate::connectors::jira_fields::{comment_count, work_item};
use crate::connectors::jira_form::{raw_comments, raw_history};
use crate::connectors::jira_read::mention_query;
use crate::connectors::jira_sprint::{RESULTS, project_sprints};
use crate::connectors::jira_text::mentions;
use crate::connectors::provider::Provider;
use crate::dates::millis;
use crate::home::home_data::{CurrentSprint, HomeData, ItemWatch, Me, Said, Source, SourceState};
use crate::home::read_home::{HomeAsk, HomeLoad};
use crate::model::WorkItem;

const MENTION_DAYS: u32 = 7;
const MENTIONED: usize = 50;

#[derive(Default)]
struct Trouble(Mutex<(Vec<String>, Option<u32>)>);

impl Trouble {
    fn add(&self, error: &AdoError, quiet: bool) {
        let mut held = self.0.lock().unwrap_or_else(|e| e.into_inner());
        held.1 = held.1.max(error.retry_after);
        let line = error.to_string();
        if !quiet && !held.0.contains(&line) {
            held.0.push(line);
        }
    }

    fn keep<T>(&self, result: Result<T, AdoError>) -> Option<T> {
        result.map_err(|error| self.add(&error, false)).ok()
    }
}

pub(crate) fn home(web: &dyn Transport, found: &Import, ask: &HomeAsk) -> HomeLoad {
    let trouble = Trouble(Mutex::new((found.problems.clone(), None)));
    let connections: Vec<&Connection> = found.connections.iter().collect();
    let mut refused = Vec::new();
    let sites = open_all(web, &connections, false, &mut refused);
    refused.iter().for_each(|(_, error)| trouble.add(error, false));

    let mut data = HomeData { me: identities(&sites, ask), ..HomeData::default() };
    for connection in &connections {
        if data.sources.iter().any(|s| s.org.eq_ignore_ascii_case(&connection.org)) {
            continue;
        }
        let here = |site: &&Site| site.connection.org.eq_ignore_ascii_case(&connection.org);
        let accounts: Vec<String> = sites.iter().filter(here).map(|s| s.account.clone()).collect();
        let lost = refused.iter().find(|(c, _)| c.org.eq_ignore_ascii_case(&connection.org));
        let state = match lost.filter(|_| accounts.is_empty()) {
            Some((_, error)) => SourceState::Failed(error.to_string()),
            None => SourceState::NoCode,
        };
        data.sources.push(Source { org: connection.org.clone(), accounts, state });
    }
    if !ask.prs_only {
        let work: Vec<&Site> = sites.iter().filter(|s| is_routed(found, s.connection)).collect();
        let (sprints, items) = std::thread::scope(|scope| {
            let sprints = scope.spawn(|| current_sprints(&work, ask, &trouble));
            let items = par_map(&work, |site| my_items(site, ask, &trouble));
            (sprints.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)), items)
        });
        data.sprints = sprints;
        data.items = items.into_iter().flatten().collect();
        let others = par_map(&work, |site| mentioned(site, &data.items, ask, &trouble));
        data.mentions = others.into_iter().flatten().collect();
    }
    let (problems, retry_after) = trouble.0.into_inner().unwrap_or_else(|e| e.into_inner());
    data.problems = problems;
    HomeLoad { data, retry_after }
}

fn identities(sites: &[Site], ask: &HomeAsk) -> Vec<Me> {
    let me = |site: &Site| {
        let own = ask.emails.iter().filter(|(a, _)| a.eq_ignore_ascii_case(&site.account)).map(|(_, email)| email.trim().to_lowercase());
        let mut emails: Vec<String> = own.filter(|e| !e.is_empty()).collect();
        if emails.is_empty() {
            emails.push(site.account.to_lowercase());
        }
        Me { org: site.connection.org.clone(), account: site.account.clone(), id: site.me.id.clone(), emails }
    };
    sites.iter().map(me).collect()
}

fn current_sprints(work: &[&Site], ask: &HomeAsk, trouble: &Trouble) -> Vec<CurrentSprint> {
    if let Some(before) = ask.before.as_ref().filter(|_| !ask.deep) {
        let mut out: Vec<CurrentSprint> = Vec::new();
        for sprint in before.sprints.iter().filter(|s| Provider::of(&s.place.org) == Provider::Jira) {
            if !out.contains(sprint) {
                out.push(sprint.clone());
            }
        }
        return out;
    }
    let read = par_map(work, |site| match project_sprints(site, "active") {
        // A site or an account can be without the boards. That is no news at each load.
        Err(error) if matches!(error.kind, ErrorKind::Forbidden | ErrorKind::NotFound) => Vec::new(),
        other => trouble.keep(other).unwrap_or_default(),
    });
    work.iter()
        .zip(read)
        .flat_map(|(site, sprints)| sprints.into_iter().map(|sprint| CurrentSprint { place: site.place(), sprint }))
        .collect()
}

fn my_items(site: &Site, ask: &HomeAsk, trouble: &Trouble) -> Vec<ItemWatch> {
    let recent = if ask.since.is_empty() { String::new() } else { format!(" OR {}", updated_since(&ask.since)) };
    let jql = format!("{} AND assignee = currentUser() AND (statusCategory != Done{recent}) ORDER BY updated DESC", site.in_project());
    let read = || {
        let shape = site.shape()?;
        let found = site.sure(site.search(&jql, &shape.fields(&["comment"]), RESULTS, "read your issues")?)?;
        Ok(found
            .issues
            .into_iter()
            .filter_map(|issue| Some((watch(site, work_item(site, &shape, &issue)?, &issue, ask)?, issue)))
            .collect::<Vec<_>>())
    };
    let Some(watched) = trouble.keep(read()) else { return Vec::new() };
    par_map(&watched, |(watch, issue)| {
        let mut watch = watch.clone();
        let (org, id) = (&watch.item.org, watch.item.id);
        let old = ask.before.iter().flat_map(|b| &b.items).find(|w| w.item.id == id && w.item.org.eq_ignore_ascii_case(org));
        let known = ask.marks.comment_count(org, id);
        // An item that is new to you can come with a comment for you.
        let grew = known.map_or(watch.comments > 0 && ask.marks.knows(org), |known| watch.comments > known);
        watch.others = match old.filter(|o| o.comments == watch.comments && o.others.is_some()) {
            Some(old) => old.others.clone(),
            None if grew => trouble.keep(comments_of(site, id, issue)).map(|all| said_by_others(site, &all)),
            None => None,
        };
        watch.changed_by = match old {
            Some(old) if old.item.rev == watch.item.rev => old.changed_by.clone(),
            _ if ask.marks.knows(org) => trouble.keep(raw_history(site, id)).and_then(|all| moved_by(site, &all)),
            _ => None,
        };
        watch
    })
}

fn watch(site: &Site, item: WorkItem, issue: &Value, ask: &HomeAsk) -> Option<ItemWatch> {
    let category = category(issue.pointer("/fields/status").unwrap_or(&Value::Null));
    let closed = category == "Completed";
    let moved = Some(moment(&text(issue, "/fields/statuscategorychangedate"))).filter(|when| !when.is_empty());
    let recent = moved.as_deref().and_then(millis).zip(millis(&ask.since)).is_some_and(|(moved, since)| moved >= since);
    if closed && !recent || !item.org.eq_ignore_ascii_case(&site.connection.org) {
        return None;
    }
    Some(ItemWatch {
        category: category.into(),
        comments: comment_count(issue),
        others: None,
        // Jira has no pull requests of its own.
        prs: None,
        screenshot: None,
        done: moved.filter(|_| closed),
        changed_by: None,
        item,
    })
}

/// The search already gave the first comments. Only a longer talk needs a request.
fn comments_of(site: &Site, id: u32, issue: &Value) -> Result<Vec<Value>, AdoError> {
    let here = issue.pointer("/fields/comment").map(|c| list(c, "comments")).unwrap_or_default();
    if here.len() >= comment_count(issue) as usize { Ok(here.to_vec()) } else { raw_comments(site, id) }
}

fn said_by_others(site: &Site, comments: &[Value]) -> Vec<Said> {
    let said = |c: &Value| Said {
        when: moment(&text(c, "/created")),
        mentions_me: c.get("body").is_some_and(|body| mentions(body, &site.me.id)),
        by: text(c, "/author/displayName"),
    };
    comments.iter().filter(|c| text(c, "/author/accountId") != site.me.id).map(said).collect()
}

/// Who gave the issue its state or its person last, when that was not you.
fn moved_by(site: &Site, history: &[Value]) -> Option<String> {
    let moves = |entry: &&Value| list(entry, "items").iter().any(|i| ["status", "assignee"].contains(&text(i, "/field").as_str()));
    let last = history.iter().filter(moves).max_by_key(|entry| millis(&moment(&text(entry, "/created"))))?;
    let name = text(last, "/author/displayName");
    (text(last, "/author/accountId") != site.me.id && !name.is_empty()).then_some(name)
}

/// Issues of other people where somebody mentioned you. Only for notifications, so a refusal makes no noise.
fn mentioned(site: &Site, mine: &[ItemWatch], ask: &HomeAsk, trouble: &Trouble) -> Vec<ItemWatch> {
    let read = || {
        let shape = site.shape()?;
        let found = site.search(&mention_query(site, MENTION_DAYS), &shape.fields(&["comment"]), MENTIONED, "find mentions")?;
        Ok(found.issues.into_iter().filter_map(|issue| Some((work_item(site, &shape, &issue)?, issue))).collect::<Vec<_>>())
    };
    let found = read().map_err(|error: AdoError| trouble.add(&error, true)).unwrap_or_default();
    let is_mine = |item: &WorkItem| mine.iter().any(|w| w.item.id == item.id && w.item.org.eq_ignore_ascii_case(&item.org));
    let found: Vec<_> = found.into_iter().filter(|(item, _)| !is_mine(item)).collect();
    par_map(&found, |(item, issue)| {
        let (org, id, comments) = (&item.org, item.id, comment_count(issue));
        let mut before = ask.before.iter().flat_map(|b| b.mentions.iter().chain(&b.items));
        let old = before.find(|w| w.item.id == id && w.item.org.eq_ignore_ascii_case(org) && w.comments == comments && w.others.is_some());
        // The first look at a project only learns how many comments there are.
        let new = ask.marks.comment_count(org, id).map_or(ask.marks.knows(org), |known| comments > known);
        let others = match old {
            Some(old) => old.others.clone(),
            None if new => trouble.keep(comments_of(site, id, issue)).map(|all| said_by_others(site, &all)),
            None => None,
        };
        ItemWatch {
            item: item.clone(),
            category: String::new(),
            comments,
            others,
            prs: None,
            screenshot: None,
            done: None,
            changed_by: None,
        }
    })
}
