//! The small question that the app asks every few seconds, at the pace of GitHub.
//!
//! A token has 5000 requests and 5000 points of GraphQL for an hour, for all of its repositories
//! together. So each part of the question has a pace of its own, which gets slower with more
//! repositories, and in between the answer is empty. When GitHub says that there were too many
//! requests, all repositories of the token wait.

use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::Duration;

use serde_json::Value;

use crate::accounts::credentials::{Connection, Import};
use crate::ado_http::client::{AdoError, ErrorKind, Transport};
use crate::ado_http::read_helpers::{is_expected, is_refused, number, par_map, text};
use crate::connectors::github_client::{Hub, assigned_to_me, client, is_chosen, second, sign_in, switched_off, wait};
use crate::connectors::github_items::work_item;
use crate::connectors::github_pull_detail::talk_of;
use crate::connectors::github_pulls::{Extra, PAGE, With, find, my_open};
use crate::connectors::rest_client::RestClient;
use crate::data::live_pulse::{Pulse, PulseAsk, Talked, Trouble, reader};
use crate::dates::{millis, now};
use crate::model::{PrKey, PullRequest, WorkItem};

const ITEMS: Duration = Duration::from_secs(10);
const ITEMS_EACH: Duration = Duration::from_secs(4);
const PULLS: Duration = Duration::from_secs(30);
const PULLS_EACH: Duration = Duration::from_secs(10);
const THREADS: Duration = Duration::from_secs(20);

const FIRST_HOLD: u64 = 60;
const LONGEST_HOLD: u64 = 15 * 60;
const HOLD_KEPT: Duration = Duration::from_secs(60 * 60);

/// A token that GitHub asked to wait.
#[derive(Clone, Copy, Debug, Default)]
struct Hold {
    until: i64,
    strikes: u32,
}

const HOLD: &str = "github hold";

fn mark(value: impl std::fmt::Debug) -> u64 {
    let mut hasher = DefaultHasher::new();
    format!("{value:?}").hash(&mut hasher);
    hasher.finish()
}

/// Whether it is time for this part. The moment counts from the question, not from the answer.
fn is_due(client: &RestClient, topic: &'static str, about: &str, pace: Duration) -> bool {
    if client.recall::<()>(topic, about).is_some() {
        return false;
    }
    client.remember(topic, about, pace, ());
    true
}

fn is_limit(error: &AdoError) -> bool {
    error.kind == ErrorKind::Throttled || error.retry_after.is_some()
}

/// Holds every repository of the token, longer each time. The answer is the wait in seconds.
fn hold(web: &dyn Transport, found: &Import, by: &Connection, error: &AdoError) -> u32 {
    let old = client(web, by).recall::<Hold>(HOLD, "").unwrap_or_default();
    if old.until > now() {
        // Another part of the same question was refused a moment ago.
        return u32::try_from((old.until - now()) / 1000 + 1).unwrap_or(u32::MAX);
    }
    let grown = FIRST_HOLD.saturating_mul(1 << old.strikes.min(8)).min(LONGEST_HOLD);
    let wait = u64::from(error.retry_after.unwrap_or_default()).max(grown);
    let hold = Hold { until: now() + wait as i64 * 1000, strikes: old.strikes + 1 };
    for connection in found.connections.iter().filter(|c| c.token == by.token) {
        client(web, connection).remember(HOLD, "", HOLD_KEPT.max(Duration::from_secs(wait * 2)), hold);
    }
    u32::try_from(wait).unwrap_or(u32::MAX)
}

/// The issues that changed, and the time of the newest change.
type Changed = (Vec<WorkItem>, Option<i64>);
type Pulls = Vec<(PullRequest, Extra)>;

#[derive(Default)]
struct Look {
    items: Option<Result<Changed, AdoError>>,
    pulls: Option<Result<Pulls, AdoError>>,
    threads: Vec<Result<Talked, AdoError>>,
}

fn changed(hub: &Hub, ask: &PulseAsk) -> Result<Changed, AdoError> {
    let org = &hub.connection.org;
    let since = ask.since_by.get(&hub.reader()).unwrap_or(&ask.since);
    let since = millis(since).map(|at| format!("&since={}", second(at))).unwrap_or_default();
    let path = hub.at(&format!("/issues?state=all&sort=updated&direction=desc{since}"));
    let rows = switched_off(hub.client.list(&path, "look for changed issues"))?;
    let newest = rows.iter().filter_map(|row| millis(&text(row, "/updated_at"))).max();
    let sprint = ask.sprint.as_ref().filter(|(o, _)| o.eq_ignore_ascii_case(org)).map(|s| s.1.as_str());
    let wanted = |issue: &&Value| {
        let known = |id: u32| ask.items.iter().any(|(o, i)| *i == id && o.eq_ignore_ascii_case(org));
        let planned = sprint.is_some_and(|sprint| text(issue, "/milestone/title") == sprint);
        planned || assigned_to_me(hub, issue) || number(issue, "/number").is_some_and(known)
    };
    Ok((rows.iter().filter(wanted).filter_map(|issue| work_item(hub, issue)).collect(), newest))
}

fn talked(hub: &Hub, key: &PrKey) -> Result<Talked, AdoError> {
    let talk = talk_of(hub, key.id)?;
    Ok(Talked { key: key.clone(), open: talk.open(), latest: talk.latest(), mark: mark(&talk.threads) })
}

fn look(hub: &Hub, found: &Import, ask: &PulseAsk, keys: &[&PrKey]) -> Look {
    let repos = found.connections.iter().filter(|c| c.token == hub.connection.token).count().max(1) as u32;
    let work = is_chosen(found, hub, false) && !ask.skip_items.contains(&hub.reader());
    let items = work && is_due(&hub.client, "github items look", "", ITEMS.max(ITEMS_EACH * repos));
    let pulls = ask.prs && is_chosen(found, hub, true) && is_due(&hub.client, "github pulls look", "", PULLS.max(PULLS_EACH * repos));
    let due: Vec<&PrKey> =
        keys.iter().copied().filter(|key| is_due(&hub.client, "github threads look", &key.id.to_string(), THREADS)).collect();
    std::thread::scope(|scope| {
        let items = items.then(|| scope.spawn(|| changed(hub, ask)));
        let pulls =
            pulls.then(|| scope.spawn(|| find(hub, &my_open(hub), With { threads: true, ..With::default() }, "list pull requests")));
        let threads = par_map(&due, |key| talked(hub, key));
        Look { items: items.map(wait), pulls: pulls.map(wait), threads }
    })
}

pub(crate) fn load_pulse(web: &dyn Transport, found: &Import, ask: &PulseAsk) -> Pulse {
    let skipped = |c: &Connection| ask.skip.contains(&reader(&c.org, &c.key));
    let held = |c: &Connection| client(web, c).recall::<Hold>(HOLD, "").is_some_and(|hold| hold.until > now());
    let asked: Vec<&Connection> = found.connections.iter().filter(|c| !skipped(c) && !held(c)).collect();
    let mut out = Pulse::default();
    let trouble = |connection: &Connection, error: &AdoError, items_only: bool| Trouble {
        reader: reader(&connection.org, &connection.key),
        refused: is_refused(error),
        items_only,
        retry_after: if is_limit(error) { Some(hold(web, found, connection, error)) } else { None },
    };
    let signed = par_map(&asked, |connection| sign_in(client(web, connection).once(), connection));
    let mut hubs: Vec<Hub> = Vec::new();
    for (connection, result) in asked.iter().zip(signed) {
        match result {
            Ok(hub) => hubs.push(hub),
            Err(error) => out.trouble.push(trouble(connection, &error, false)),
        }
    }
    // One reader for the threads of a pull request: the account that the user sees it with.
    let mine = |at: usize, key: &PrKey| {
        let here = |hub: &Hub| hub.connection.org.eq_ignore_ascii_case(&key.place.org);
        let named = hubs.iter().position(|h| here(h) && h.is_me(&key.place.account));
        named.or_else(|| hubs.iter().position(here)) == Some(at)
    };
    let numbers: Vec<usize> = (0..hubs.len()).collect();
    let looks = par_map(&numbers, |at| {
        let keys: Vec<&PrKey> = ask.threads.iter().filter(|key| mine(*at, key)).collect();
        look(&hubs[*at], found, ask, &keys)
    });

    // A repository is whole when every account that is chosen for it gave its complete list now.
    let codes = |c: &Connection| {
        let route = found.routes.iter().find(|p| p.is(&c.org, &c.project));
        let same = |code: &String| c.account.as_ref().is_none_or(|a| a.eq_ignore_ascii_case(code));
        route.is_none_or(|p| p.code.as_ref().is_some_and(same))
    };
    let orgs: Vec<String> = found.connections.iter().filter(|c| codes(c)).map(|c| c.org.to_lowercase()).collect();
    let mut left = orgs.clone();
    let (mut items, mut pulls) = (HashSet::new(), HashSet::new());
    for (hub, look) in hubs.iter().zip(looks) {
        let connection = hub.connection;
        let org = connection.org.to_lowercase();
        let fine = !matches!(look.items, Some(Err(_))) && !matches!(look.pulls, Some(Err(_))) && look.threads.iter().all(Result::is_ok);
        let looked = look.items.is_some() || look.pulls.is_some() || !look.threads.is_empty();
        match look.items {
            Some(Ok((changed, newest))) => {
                out.looked.push((hub.reader(), newest));
                out.items.extend(changed.into_iter().filter(|w| items.insert((org.clone(), w.id))));
            }
            Some(Err(error)) => out.trouble.push(trouble(connection, &error, is_expected(&error))),
            None => {}
        }
        match look.pulls {
            Some(Ok(active)) => {
                if active.len() < PAGE
                    && let Some(at) = left.iter().position(|o| *o == org)
                {
                    left.remove(at);
                }
                let rows = active.into_iter().filter(|(pr, _)| pulls.insert((org.clone(), pr.id)));
                out.prs.get_or_insert_default().extend(rows.map(|(pr, extra)| {
                    let mark = mark((&pr, &extra));
                    (pr, mark)
                }));
            }
            // The items of this reader are fine, so only a request to wait slows it down.
            Some(Err(error)) if is_limit(&error) => out.trouble.push(trouble(connection, &error, false)),
            _ => {}
        }
        for read in look.threads {
            match read {
                Ok(talked) => out.threads.push(talked),
                Err(error) if is_limit(&error) => out.trouble.push(trouble(connection, &error, false)),
                Err(_) => {}
            }
        }
        if fine && looked && hub.client.recall::<Hold>(HOLD, "").is_some_and(|hold| hold.strikes > 0) {
            hub.client.remember(HOLD, "", HOLD_KEPT, Hold::default());
        }
    }
    if out.prs.is_some() {
        out.whole = orgs.into_iter().filter(|org| !left.contains(org)).collect();
        out.whole.sort();
        out.whole.dedup();
    }
    out.failed = out.looked.is_empty() && out.trouble.iter().any(|t| !t.items_only);
    out
}
