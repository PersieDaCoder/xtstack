//! What changed since the last look. The app asks every few seconds; Jira is asked less often, and
//! still less after an error, because its limit counts all requests of the site.

use std::time::Duration;

use crate::accounts::credentials::{Connection, Import};
use crate::ado_http::client::{AdoError, ErrorKind, Transport};
use crate::ado_http::read_helpers::{is_expected, is_refused, par_map, text};
use crate::connectors::jira_client::{Site, updated_since};
use crate::connectors::jira_fields::work_item;
use crate::connectors::jira_sprint::RESULTS;
use crate::connectors::provider::host_and_path;
use crate::connectors::rest_client::{RestClient, Sign};
use crate::data::live_pulse::{Pulse, PulseAsk, Trouble, reader};
use crate::model::WorkItem;

const PACE: Duration = Duration::from_secs(20);
const LONGEST: Duration = Duration::from_secs(10 * 60);

/// Until this is forgotten, the project is not asked.
const REST: &str = "jira pulse rest";
/// How long the last rest after an error was.
const SLOW: &str = "jira pulse slow";

#[derive(Clone, Copy)]
struct Wait(Duration);

/// The items that the app shows and that changed, and the time of the newest change in the project.
type Look = (Vec<WorkItem>, Option<i64>);

pub(crate) fn pulse(web: &dyn Transport, found: &Import, ask: &PulseAsk) -> Pulse {
    let named = |c: &Connection| reader(&c.org, &c.key);
    let connections: Vec<&Connection> =
        found.connections.iter().filter(|c| !ask.skip.contains(&named(c)) && !ask.skip_items.contains(&named(c))).collect();
    let mut out = Pulse::default();
    for (connection, look) in connections.iter().zip(par_map(&connections, |c| paced(web, c, ask))) {
        match look {
            None => {}
            Some(Ok((items, newest))) => {
                out.looked.push((named(connection), newest));
                for item in items {
                    if !out.items.iter().any(|i| i.id == item.id && i.org.eq_ignore_ascii_case(&item.org)) {
                        out.items.push(item);
                    }
                }
            }
            Some(Err(error)) => out.trouble.push(Trouble {
                reader: named(connection),
                refused: is_refused(&error),
                items_only: is_expected(&error) && error.kind != ErrorKind::Unauthorized,
                retry_after: error.retry_after,
            }),
        }
    }
    out.failed = out.looked.is_empty() && out.trouble.iter().any(|t| !t.items_only);
    out
}

/// `None`: it is too early to ask again.
fn paced(web: &dyn Transport, connection: &Connection, ask: &PulseAsk) -> Option<Result<Look, AdoError>> {
    let clock = RestClient::new(web, connection, format!("https://{}", host_and_path(&connection.org).0), Sign::Bearer);
    if clock.recall::<Wait>(REST, "").is_some() {
        return None;
    }
    // Before the request, so that a slow answer does not start a second one.
    clock.remember(REST, "", PACE, Wait(PACE));
    let look = Site::open_with(web, connection, true).and_then(|site| changed(&site, ask));
    match &look {
        Ok(_) => clock.remember(SLOW, "", LONGEST, Wait(Duration::ZERO)),
        Err(error) => {
            let last = clock.recall::<Wait>(SLOW, "").map_or(Duration::ZERO, |wait| wait.0);
            let asked = Duration::from_secs(error.retry_after.unwrap_or_default().into());
            let rest = (last * 2).max(PACE * 2).min(LONGEST).max(asked);
            clock.remember(REST, "", rest, Wait(rest));
            clock.remember(SLOW, "", rest + LONGEST, Wait(rest.min(LONGEST)));
        }
    }
    Some(look)
}

/// Asks for all changes of the project and keeps what the app shows. A list of the numbers in the query
/// is no option: Jira refuses all of it when one issue is gone.
fn changed(site: &Site, ask: &PulseAsk) -> Result<Look, AdoError> {
    let org = &site.connection.org;
    let since = ask.since_by.get(&reader(org, &site.connection.key)).unwrap_or(&ask.since);
    let shape = site.shape()?;
    let jql = format!("{} AND {} ORDER BY updated DESC", site.in_project(), updated_since(since));
    let found = site.search(&jql, &shape.fields(&[]), RESULTS, "look for changed issues")?;
    let sprint = ask.sprint.as_ref().filter(|(o, _)| o.eq_ignore_ascii_case(org)).map(|(_, path)| path.as_str());
    let (mut items, mut newest) = (Vec::new(), None);
    for issue in &found.issues {
        let Some(item) = work_item(site, &shape, issue) else { continue };
        newest = newest.max(crate::dates::millis(&item.changed));
        let mine = text(issue, "/fields/assignee/accountId") == site.me.id;
        let shown = ask.items.iter().any(|(o, id)| *id == item.id && o.eq_ignore_ascii_case(&item.org));
        if mine || shown || sprint.is_some_and(|path| path == item.iteration) {
            items.push(item);
        }
    }
    Ok((items, newest))
}
