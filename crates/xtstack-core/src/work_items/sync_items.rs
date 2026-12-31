//! Incremental reads of work items. The reporting revisions of a project say what changed since the
//! last watermark; only that is read again. Without a syncing [`crate::ado_http::cache::Cached`] transport, or
//! when Azure DevOps refuses the revisions, every read goes to the server as before.

use serde_json::Value;

use crate::accounts::session::{BASE, Session};
use crate::ado_http::cache::Cache;
use crate::ado_http::client::{AdoError, segment};
use crate::ado_http::read_helpers::{WORK, is_expected, list, text};
use crate::work_items::read_item_lists::{batch, wiql};

const CHANGE_PAGES: usize = 10;

/// The first watermark starts a little in the past, so a wrong local clock hides no change.
const CLOCK_SKEW: i64 = 5 * 60_000;

pub(crate) struct Followed<'a> {
    cache: &'a Cache,
    key: String,
    version: u64,
}

pub(crate) fn follow<'a>(session: &Session<'a>) -> Option<Followed<'a>> {
    let cache = session.client.cache().filter(|c| c.syncs())?;
    let connection = session.connection;
    let org = connection.org.to_lowercase();
    let key = format!("{org}|{}|{}", connection.project, session.identity.sign_in_name).to_lowercase();
    if cache.unsupported(&key) {
        return None;
    }
    let mut token = cache.mark(&key);
    let mut changed = Vec::new();
    for _ in 0..CHANGE_PAGES {
        let from = match &token {
            Some(token) => format!("continuationToken={}", segment(token)),
            None => format!("startDateTime={}", segment(&crate::dates::iso(cache.now() - CLOCK_SKEW))),
        };
        let url = format!(
            "{BASE}/{}/{}/_apis/wit/reporting/workitemrevisions?fields=System.Id&includeDeleted=true&includeLatestOnly=true&{from}&api-version=7.1",
            connection.org,
            segment(&connection.project)
        );
        let reply = match session.client.get_json(&url, "read work item changes", WORK) {
            Ok(reply) => reply,
            Err(error) => {
                let off = is_expected(&error) || error.status == Some(400);
                cache.lose(&key, &org, off);
                return None;
            }
        };
        changed.extend(list(&reply, "values").iter().filter_map(|v| v.get("id")?.as_u64()));
        let next = text(&reply, "/continuationToken");
        if next.is_empty() {
            break;
        }
        token = Some(next);
        if reply.get("isLastBatch").and_then(Value::as_bool) == Some(true) {
            let version = cache.advance(&key, &org, token?, &changed);
            return Some(Followed { cache, key, version });
        }
    }
    cache.lose(&key, &org, false);
    None
}

/// The ids of `query`. They are asked again only when the project changed. `day` is for `@Today`.
pub(crate) fn wiql_since(session: &Session, followed: Option<&Followed>, query: &str, day: &str, top: usize) -> Result<Vec<u64>, AdoError> {
    let Some(followed) = followed else { return wiql(session, query, top) };
    let key = format!("{}|{top}|{day}|{query}", followed.key);
    if let Some(ids) = followed.cache.list(&key, followed.version) {
        return Ok(ids);
    }
    let ids = wiql(session, query, top)?;
    followed.cache.keep_list(key, followed.version, &ids);
    Ok(ids)
}

/// The work items of `ids`, reading only those that are not kept or changed since they were.
pub(crate) fn batch_since(
    session: &Session,
    followed: Option<&Followed>,
    ids: &[u64],
    fields: &[&str],
    operation: &'static str,
) -> Result<Vec<Value>, AdoError> {
    let Some(followed) = followed else { return batch(session, ids, fields, operation) };
    let key = format!("{}|{}|{}", session.connection.org, session.identity.sign_in_name, fields.join(",")).to_lowercase();
    let mut have = followed.cache.items(&key, ids);
    let missing: Vec<u64> = ids.iter().copied().filter(|id| !have.contains_key(id)).collect();
    if !missing.is_empty() {
        let epoch = followed.cache.epoch();
        let read = batch(session, &missing, fields, operation)?;
        followed.cache.keep_items(&key, epoch, &read);
        have.extend(read.into_iter().filter_map(|v| Some((v.get("id")?.as_u64()?, v))));
    }
    Ok(ids.iter().filter_map(|id| have.remove(id)).collect())
}
