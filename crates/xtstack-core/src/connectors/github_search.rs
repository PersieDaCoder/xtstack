//! Finds issues and pull requests: by number, by words, by a filter, by a change and by a mention.

use serde_json::Value;

use crate::accounts::credentials::{Connection, Import};
use crate::ado_http::client::{AdoError, Transport, segment};
use crate::ado_http::read_helpers::{is_expected, list, number, par_map, text};
use crate::connectors::github_client::{Hub, assigned_to_me, first, readers, second};
use crate::connectors::github_forms::item_set;
use crate::connectors::github_items::{CLOSED, OPEN, is_pull, issues, item_comments, raw_issue, work_item};
use crate::connectors::github_pulls::by_number;
use crate::connectors::github_text::names;
use crate::connectors::provider::org_name;
use crate::connectors::rest_client::PER_PAGE;
use crate::data::read_dispatch::Reply;
use crate::dates::{millis, now};
use crate::model::{ItemComment, ItemRef, ItemSet, Project};
use crate::work_items::read_item_lists::TaskFilter;
use crate::work_items::search_items::{Link, Matches};

const LIST_LIMIT: usize = 500;
const MENTION_ITEMS: usize = 50;
const DAY: i64 = 86_400_000;

fn look(web: &dyn Transport, found: &Import, org: &str, link: &Link) -> Matches {
    let mut out = Matches::default();
    let place = Project { org: org.to_owned(), ..Project::default() };
    let hubs = match readers(web, found, &place) {
        Ok(hubs) => hubs,
        Err(error) => {
            out.notes.push(error);
            return out;
        }
    };
    let (id, item, pr) = match link {
        Link::Item { id, .. } => (*id, true, false),
        Link::Pr { id, .. } => (*id, false, true),
        Link::Bare(id) => (*id, true, true),
    };
    let mut why: Vec<AdoError> = Vec::new();
    for hub in &hubs {
        // One number is an issue or a pull request, never both, and the issues endpoint knows which.
        let read = raw_issue(hub, id).and_then(|issue| {
            if !is_pull(&issue) {
                out.items.extend(work_item(hub, &issue).filter(|_| item));
            } else if pr {
                out.prs.extend(by_number(hub, &[id])?.into_iter().map(|(pull, _)| pull));
            }
            Ok(())
        });
        match read {
            Ok(()) => break,
            Err(error) => why.push(error),
        }
    }
    if out.items.is_empty() && out.prs.is_empty() {
        let bare = matches!(link, Link::Bare(_));
        out.notes.extend(why.iter().filter(|e| !bare || !is_expected(e)).map(AdoError::to_string));
        if out.notes.is_empty() {
            out.notes.push(format!("{} has no {id}, or it is hidden from your accounts", org_name(org)));
        }
    }
    out
}

pub(crate) fn load_any(web: &dyn Transport, found: &Import, link: &Link) -> Matches {
    let only = match link {
        Link::Item { org, .. } | Link::Pr { org, .. } => Some(org),
        Link::Bare(_) => None,
    };
    let mut orgs: Vec<&str> = Vec::new();
    for Connection { org, .. } in &found.connections {
        if only.is_none_or(|o| o.eq_ignore_ascii_case(org)) && !orgs.iter().any(|o| o.eq_ignore_ascii_case(org)) {
            orgs.push(org);
        }
    }
    let mut out = Matches::default();
    if let Some(org) = only.filter(|_| orgs.is_empty()) {
        out.notes.push(format!("There is no token for {}. Add it in Accounts.", org_name(org)));
    }
    for part in par_map(&orgs, |org| look(web, found, org, link)) {
        out.items.extend(part.items);
        out.prs.extend(part.prs);
        out.notes.extend(part.notes);
    }
    out
}

/// The search index of GitHub. A new issue can take a minute to get there.
pub(crate) fn load_words(web: &dyn Transport, found: &Import, place: &Project, words: &str) -> Result<ItemSet, String> {
    let words = words.trim();
    if words.is_empty() {
        return Err("Enter a word to search for.".into());
    }
    let hubs = readers(web, found, place)?;
    // A qualifier in the words, such as "repo:", would search another place.
    let plain: String = words.chars().map(|c| if c == ':' { ' ' } else { c }).collect();
    let read = |hub: &Hub| {
        let (owner, name) = hub.names();
        let query = format!("{plain} repo:{owner}/{name} is:issue");
        let path = format!("/search/issues?q={}&sort=updated&order=desc&per_page={PER_PAGE}", segment(&query));
        let reply = hub.client.get(&path, "search issues")?;
        let mut rows = list(&reply, "items").to_vec();
        // The number of an issue is not in the index.
        if let Some(id) =
            words.trim_start_matches('#').parse::<u32>().ok().filter(|id| !rows.iter().any(|r| number(r, "/number") == Some(*id)))
            && let Ok(issue) = raw_issue(hub, id)
        {
            rows.insert(0, issue);
        }
        Ok((rows, reply.get("total_count").and_then(Value::as_u64).unwrap_or_default()))
    };
    let ((rows, total), hub) = first(&hubs, read)?;
    let more = (total > PER_PAGE as u64).then(|| format!("GitHub found {total} issues and gave {PER_PAGE}. Add a word."));
    Ok(item_set(hub, &rows, more.into_iter().collect()))
}

fn filtered(web: &dyn Transport, found: &Import, place: &Project, filter: &TaskFilter) -> Result<ItemSet, String> {
    let hubs = readers(web, found, place)?;
    let fits = |state: &str| {
        let wanted: Vec<String> = filter.states.iter().map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()).collect();
        wanted.is_empty() || wanted.iter().any(|w| state.to_lowercase().contains(w))
    };
    let closed = [CLOSED, "Closed as not planned", "Closed as duplicate"].into_iter().any(fits);
    let state = match (fits(OPEN), closed) {
        (true, false) => "open",
        (false, true) => "closed",
        (false, false) => return Ok(ItemSet::default()),
        _ => "all",
    };
    let (rows, hub) = first(&hubs, |hub| issues(hub, &format!("state={state}"), "filter issues"))?;
    let cut = rows.len() >= LIST_LIMIT;
    let mut set = item_set(hub, &rows, Vec::new());
    set.items.retain(|item| filter.matches(item));
    set.rows.retain(|row| set.items.iter().any(|item| item.id == row.0));
    if cut {
        set.notes.push(format!("{}: only the {LIST_LIMIT} issues with the latest changes were read", org_name(&place.org)));
    }
    Ok(set)
}

pub(crate) fn load_filtered(web: &dyn Transport, found: &Import, places: &[Project], filter: &TaskFilter) -> Result<Reply, String> {
    if filter.is_empty() {
        return Err("Enter an assignee, tag, state, type or title word.".into());
    }
    let (mut out, mut failed, mut good) = (ItemSet::default(), Vec::new(), false);
    let mut names: Vec<String> = Vec::new();
    for set in par_map(places, |place| filtered(web, found, place, filter)) {
        match set {
            Ok(set) => {
                good = true;
                out.items.extend(set.items);
                out.rows.extend(set.rows);
                out.notes.extend(set.notes);
                names.extend(Some(set.reader).filter(|r| !r.is_empty() && !names.contains(r)));
            }
            Err(error) => failed.push(error),
        }
    }
    if !good && !failed.is_empty() {
        return Err(failed.join("; "));
    }
    out.notes.extend(failed);
    out.reader = names.join(", ");
    Ok(Reply::Items(out))
}

/// Your issues and the known ones that changed after this moment.
pub(crate) fn load_changed(web: &dyn Transport, found: &Import, place: &Project, since: &str, known: &[u32]) -> Result<ItemSet, String> {
    let at = millis(since).ok_or_else(|| format!("{since} is not a time."))?;
    let hubs = readers(web, found, place)?;
    let (mut rows, hub) = first(&hubs, |hub| issues(hub, &format!("state=all&since={}", second(at)), "list changed issues"))?;
    // GitHub also gives what changed in this very second.
    let later = |issue: &Value| millis(&text(issue, "/updated_at")).is_some_and(|when| when > at);
    rows.retain(|issue| later(issue) && (assigned_to_me(hub, issue) || number(issue, "/number").is_some_and(|id| known.contains(&id))));
    Ok(item_set(hub, &rows, Vec::new()))
}

/// The issues where somebody wrote your login, from this moment on.
pub(crate) fn mentioning(hub: &Hub, since: i64) -> Result<Vec<Value>, AdoError> {
    let filter = format!("state=all&mentioned={}&since={}", segment(&hub.login), second(since));
    issues(hub, &filter, "find mentions")
}

pub(crate) fn mentions_me(hub: &Hub, comment: &ItemComment) -> bool {
    comment.html.contains('@') && names(&crate::html::to_text(&comment.html), &hub.login)
}

pub(crate) fn load_mentions(
    web: &dyn Transport,
    found: &Import,
    place: &Project,
    days: u32,
) -> Result<Vec<(ItemRef, ItemComment)>, String> {
    let hubs = readers(web, found, place)?;
    let since = now() - i64::from(days) * DAY;
    let (mut rows, hub) = first(&hubs, |hub| mentioning(hub, since))?;
    rows.truncate(MENTION_ITEMS);
    let read = par_map(&rows, |issue| {
        let id = number(issue, "/number").unwrap_or_default();
        item_comments(hub, id, number(issue, "/comments").unwrap_or_default())
    });
    let mut out = Vec::new();
    for (issue, comments) in rows.iter().zip(read) {
        let Some(item) = work_item(hub, issue) else { continue };
        let comments = comments.map_err(|error| error.to_string())?;
        let recent = |c: &ItemComment| millis(&c.when).is_some_and(|when| when >= since);
        out.extend(comments.into_iter().filter(|c| !c.mine && recent(c) && mentions_me(hub, c)).map(|c| (item.reference(), c)));
    }
    out.sort_by_key(|(_, c)| std::cmp::Reverse(millis(&c.when)));
    Ok(out)
}
