//! What changed in GitLab since the last look. The app asks every two seconds, and GitLab counts requests
//! for each account, so each project has a pace of its own here.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::Duration;

use serde_json::Value;

use crate::accounts::credentials::{Connection, Import};
use crate::ado_http::client::{AdoError, Transport, segment};
use crate::ado_http::read_helpers::{is_refused, list, number, par_map, text};
use crate::connectors::gitlab_client::{Desk, is_routed, quick_desks};
use crate::connectors::gitlab_issues::work_items;
use crate::connectors::gitlab_merge_requests::{last_said, my_merge_requests, my_vote, open_count, pull_request, threads};
use crate::data::live_pulse::{Pulse, PulseAsk, Talked, Trouble, reader};
use crate::dates::millis;
use crate::model::{PrKey, PullRequest, WorkItem};

/// The shortest time between two looks at one project.
const ITEMS: Duration = Duration::from_secs(8);
const PULLS: Duration = Duration::from_secs(20);
const THREADS: Duration = Duration::from_secs(20);
/// After a refusal of one part, such as merge requests that are off.
const REFUSED: Duration = Duration::from_secs(10 * 60);
const SLOW: Duration = Duration::from_secs(60);
/// With more projects than this, all of them slow down together.
const PROJECTS: u32 = 10;

fn mark(parts: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    parts.hash(&mut hasher);
    hasher.finish()
}

/// True once in each `pace`. A transport that keeps nothing always says yes.
fn is_due(desk: &Desk, topic: &'static str, about: &str, pace: Duration) -> bool {
    let due = desk.rest.recall::<()>(topic, about).is_none();
    if due {
        desk.rest.remember(topic, about, pace, ());
    }
    due
}

/// Leaves a part alone for as long as GitLab asks, or for some time after a refusal.
fn back_off(desk: &Desk, topic: &'static str, about: &str, error: &AdoError) {
    let asked = Duration::from_secs(error.retry_after.unwrap_or_default().into());
    let wait = if is_refused(error) { REFUSED } else { SLOW };
    desk.rest.remember(topic, about, wait.max(asked), ());
}

#[derive(Default)]
struct Look {
    items: Vec<WorkItem>,
    looked: Option<Option<i64>>,
    prs: Option<Vec<(PullRequest, u64)>>,
    threads: Vec<Talked>,
    trouble: Option<(AdoError, bool)>,
}

/// The issues that changed, and are yours, on the screen or in the open sprint.
fn changed_items(desk: &Desk, ask: &PulseAsk) -> Result<(Vec<WorkItem>, Option<i64>), AdoError> {
    let name = reader(desk.org(), &desk.connection.key);
    let since = ask.since_by.get(&name).unwrap_or(&ask.since);
    let path = format!("/issues?scope=all&state=all&order_by=updated_at&sort=desc&per_page=100&updated_after={}", segment(since));
    let reply = desk.get(&path, "look for changed issues")?;
    let all = reply.as_array().map(Vec::as_slice).unwrap_or_default();
    let newest = all.iter().filter_map(|v| millis(&text(v, "/updated_at"))).max();
    let here = |org: &str| org.eq_ignore_ascii_case(desk.org());
    let sprint = ask.sprint.as_ref().filter(|(org, path)| here(org) && !path.is_empty()).map(|s| s.1.as_str());
    let wanted = |v: &&Value| {
        let id = number(v, "/iid").unwrap_or_default();
        list(v, "assignees").iter().any(|a| desk.is_me(Some(a)))
            || ask.items.iter().any(|(org, known)| *known == id && here(org))
            || sprint.is_some_and(|title| text(v, "/milestone/title") == title)
    };
    let mine: Vec<Value> = all.iter().filter(wanted).cloned().collect();
    Ok((work_items(desk, &mine), newest))
}

fn pulls(desk: &Desk) -> Result<Vec<(PullRequest, u64)>, AdoError> {
    let rows = my_merge_requests(desk, "state=opened")?;
    Ok(rows
        .iter()
        .filter_map(|v| {
            let pr = pull_request(desk, v, my_vote(desk, v))?;
            let vote = format!("{:?}", pr.my_vote);
            let at = (text(v, "/updated_at"), text(v, "/sha"), pr.conflicts, pr.auto_complete, vote);
            Some((pr, mark(at)))
        })
        .collect())
}

fn talked(desk: &Desk, key: &PrKey) -> Result<Talked, AdoError> {
    let all = threads(desk, key.id)?;
    let parts: Vec<_> = all.iter().map(|t| (t.id, t.is_open(), t.updated.clone(), t.comments.len())).collect();
    Ok(Talked { key: key.clone(), open: open_count(&all), latest: last_said(&all), mark: mark(parts) })
}

fn look(desk: &Desk, found: &Import, ask: &PulseAsk, slower: u32) -> Look {
    let mut out = Look::default();
    let name = reader(desk.org(), &desk.connection.key);
    let quiet = |error: &AdoError, code: bool| is_refused(error) && !is_routed(found, desk, code);
    if !ask.skip_items.contains(&name) && is_due(desk, "gitlab look items", "", ITEMS * slower) {
        match changed_items(desk, ask) {
            Ok((items, newest)) => (out.items, out.looked) = (items, Some(newest)),
            Err(error) => {
                back_off(desk, "gitlab look items", "", &error);
                if !quiet(&error, false) {
                    // The token itself is refused with 401. Any other refusal is about the issues only.
                    let only = is_refused(&error) && error.status != Some(401);
                    out.trouble = Some((error, only));
                }
            }
        }
    }
    if out.trouble.as_ref().is_some_and(|(_, only)| !only) {
        return out;
    }
    if ask.prs && is_routed(found, desk, true) && is_due(desk, "gitlab look pulls", "", PULLS * slower) {
        match pulls(desk) {
            Ok(prs) => out.prs = Some(prs),
            Err(error) => {
                back_off(desk, "gitlab look pulls", "", &error);
                if !is_refused(&error) {
                    out.trouble = Some((error, false));
                    return out;
                }
            }
        }
    }
    let here = |key: &&PrKey| key.place.org.eq_ignore_ascii_case(desk.org()) && is_routed(found, desk, true);
    let due = |key: &&PrKey| is_due(desk, "gitlab look threads", &key.id.to_string(), THREADS * slower);
    let keys: Vec<&PrKey> = ask.threads.iter().filter(here).filter(due).collect();
    for (key, talk) in keys.iter().zip(par_map(&keys, |key| talked(desk, key))) {
        match talk {
            Ok(talk) => out.threads.push(talk),
            Err(error) => {
                back_off(desk, "gitlab look threads", &key.id.to_string(), &error);
                if !is_refused(&error) {
                    out.trouble = Some((error, false));
                }
            }
        }
    }
    out
}

pub(crate) fn pulse(web: &dyn Transport, found: &Import, ask: &PulseAsk) -> Pulse {
    let free = |c: &&Connection| !ask.skip.contains(&reader(&c.org, &c.key));
    let connections: Vec<&Connection> = found.connections.iter().filter(free).collect();
    let (desks, refused) = quick_desks(web, &connections);
    let slower = (desks.len() as u32).div_ceil(PROJECTS).max(1);
    let looks = par_map(&desks, |desk| look(desk, found, ask, slower));
    let trouble = |connection: &Connection, error: &AdoError, items_only: bool| Trouble {
        reader: reader(&connection.org, &connection.key),
        refused: is_refused(error),
        items_only,
        retry_after: error.retry_after,
    };
    let mut out = Pulse::default();
    out.trouble.extend(refused.iter().map(|(connection, error)| trouble(connection, error, false)));
    let mut lost = refused.len();
    for (desk, look) in desks.iter().zip(looks) {
        let fresh =
            |pr: &PullRequest, out: &Pulse| !out.prs.iter().flatten().any(|(p, _)| p.id == pr.id && p.org.eq_ignore_ascii_case(&pr.org));
        out.items.extend(look.items);
        out.looked.extend(look.looked.map(|newest| (reader(desk.org(), &desk.connection.key), newest)));
        if let Some(prs) = look.prs {
            let new: Vec<_> = prs.into_iter().filter(|(pr, _)| fresh(pr, &out)).collect();
            out.prs.get_or_insert_default().extend(new);
            out.whole.push(desk.org().to_lowercase());
        }
        out.threads.extend(look.threads);
        if let Some((error, items_only)) = look.trouble {
            lost += usize::from(!items_only);
            out.trouble.push(trouble(desk.connection, &error, items_only));
        }
    }
    out.failed = !connections.is_empty() && lost == connections.len();
    out
}
