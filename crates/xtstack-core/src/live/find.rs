use url::Url;

use super::form::item_comments;
use super::hub::{RESULT_LIMIT, Readers, base, notes, read_items};
use super::pull::raw_pr;
use crate::accounts::decode;
use super::*;
use crate::model::{Board, BoardColumn, ItemComment, ItemRef, ItemSet};

const MENTION_ITEMS: usize = 50;
const KNOWN_LIMIT: usize = 1000;
const SEARCH_CUT: usize = 200;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    Item { org: String, id: u32 },
    Pr { org: String, id: u32 },
    Bare(u32),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Matches {
    pub items: Vec<WorkItem>,
    pub prs: Vec<PullRequest>,
    pub notes: Vec<String>,
}

pub fn parse_link(typed: &str) -> Option<Link> {
    let typed = typed.trim().trim_matches(['<', '>', '"', '\'']);
    if let Ok(id) = typed.trim_start_matches(['#', '!']).parse() {
        return Some(Link::Bare(id));
    }
    let url = Url::parse(typed).ok().filter(|u| u.scheme() == "https")?;
    let host = url.host_str()?.to_lowercase();
    let mut path: Vec<&str> = url.path_segments()?.filter(|p| !p.is_empty()).collect();
    let org = match host.strip_suffix(".visualstudio.com") {
        Some(org) => org.to_string(),
        None if host == "dev.azure.com" && !path.is_empty() => path.remove(0).to_string(),
        None => return None,
    };
    let after = |name: &str| path.iter().position(|p| p.eq_ignore_ascii_case(name)).and_then(|at| path.get(at + 1)).and_then(|id| id.parse().ok());
    if let Some(id) = after("pullrequest") {
        return Some(Link::Pr { org, id });
    }
    let asked = url.query_pairs().find(|(name, _)| name.eq_ignore_ascii_case("workitem")).and_then(|(_, id)| id.parse().ok());
    let edit = path.iter().any(|p| p.eq_ignore_ascii_case("_workitems"));
    asked.or_else(|| after("edit").filter(|_| edit)).or_else(|| after("_workitems")).map(|id| Link::Item { org, id })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Remote {
    pub org: String,
    pub project: String,
    pub repo: String,
}

/// Reads an Azure DevOps git remote, HTTPS or SSH.
pub fn parse_remote(remote: &str) -> Option<Remote> {
    let remote = remote.trim().trim_end_matches('/');
    let bare = remote.strip_prefix("ssh://").unwrap_or(remote);
    let ssh = bare.split_once('@').and_then(|(_, at)| {
        let path = at.strip_prefix("ssh.dev.azure.com").or_else(|| at.strip_prefix("vs-ssh.visualstudio.com"))?;
        path.strip_prefix([':', '/'])?.strip_prefix("v3/")
    });
    let (org, project, repo) = if let Some(path) = ssh {
        let mut parts = path.split('/');
        let found = (parts.next()?, parts.next()?, parts.next()?);
        if parts.next().is_some() {
            return None;
        }
        (found.0.to_string(), found.1.to_string(), found.2.to_string())
    } else {
        let url = Url::parse(remote).ok().filter(|u| u.scheme() == "https")?;
        let host = url.host_str()?.to_lowercase();
        let mut path: Vec<&str> = url.path_segments()?.collect();
        let org = match host.strip_suffix(".visualstudio.com") {
            Some(org) => org.to_string(),
            None if host == "dev.azure.com" && !path.is_empty() => path.remove(0).to_string(),
            None => return None,
        };
        let at = path.iter().position(|p| *p == "_git")?;
        let repo = *path.get(at + 1)?;
        // A repository named like its project has no project segment.
        let project = path[..at].last().copied().filter(|p| *p != "DefaultCollection").unwrap_or(repo);
        (org, project.to_string(), repo.to_string())
    };
    if org.is_empty() || project.is_empty() || repo.is_empty() {
        return None;
    }
    Some(Remote { org, project: decode(&project), repo: decode(&repo) })
}

/// The work item ID a branch name starts with, as in `fix/25107-venue-check`.
pub fn branch_item(branch: &str) -> Option<u32> {
    let last = branch.rsplit('/').next()?;
    let end = last.find(|c: char| !c.is_ascii_digit()).unwrap_or(last.len());
    // shortcut: 5 to 7 digits so years and dates are not read as IDs; widen for organizations with shorter IDs.
    if !(5..=7).contains(&end) || !matches!(last[end..].chars().next(), None | Some('-' | '_')) {
        return None;
    }
    last[..end].parse().ok()
}

pub fn load_any_with(transport: &dyn Transport, found: Import, link: &Link) -> Matches {
    let (only, id, item, pr) = match link {
        Link::Item { org, id } => (Some(org), *id, true, false),
        Link::Pr { org, id } => (Some(org), *id, false, true),
        Link::Bare(id) => (None, *id, true, true),
    };
    let mut orgs: Vec<String> = Vec::new();
    for connection in &found.connections {
        let wanted = only.is_none_or(|o| o.eq_ignore_ascii_case(&connection.org));
        if wanted && !orgs.iter().any(|o| o.eq_ignore_ascii_case(&connection.org)) {
            orgs.push(connection.org.clone());
        }
    }
    let mut out = Matches::default();
    if orgs.is_empty() {
        out.notes.push(format!("no PAT for organization {}", only.map_or("", String::as_str)));
    }
    let read = par_map(&orgs, |org| {
        let mut part = Matches::default();
        let place = Project { org: org.clone(), ..Project::default() };
        let readers = match Readers::open(transport, &found, &place) {
            Ok(readers) => readers,
            Err(error) => {
                part.notes.push(error);
                return part;
            }
        };
        let mut failed = Vec::new();
        if item {
            match readers.first(|s| read_items(s, &[id])) {
                Ok(((items, _), _)) if !items.is_empty() => part.items = items,
                Ok(_) => {}
                Err(errors) => failed.extend(errors),
            }
        }
        if pr {
            let all: Vec<&Session> = readers.sessions.iter().collect();
            match readers.first(|s| raw_pr(s, id)) {
                Ok((value, session)) => part.prs.extend(pull_request(&value, &all, session)),
                Err(errors) => failed.extend(errors),
            }
        }
        let serious: Vec<AdoError> = failed.into_iter().filter(|e| only.is_some() || !is_expected(e)).collect();
        if part.items.is_empty() && part.prs.is_empty() {
            part.notes.extend(notes(&serious));
            if serious.is_empty() {
                part.notes.push(format!("{org} has no {id}, or it is hidden from your accounts"));
            }
        }
        part
    });
    for part in read {
        out.items.extend(part.items);
        out.prs.extend(part.prs);
        out.notes.extend(part.notes);
    }
    out
}

pub(super) fn quoted(text: &str) -> String {
    text.replace('\'', "''")
}

pub fn search_items_with(transport: &dyn Transport, found: Import, place: &Project, words: &str) -> Result<ItemSet, String> {
    let raw = words.trim();
    if raw.is_empty() {
        return Err("Enter a word to search for.".into());
    }
    let quoted_words = quoted(raw);
    let number = raw.bytes().all(|b| b.is_ascii_digit()).then(|| raw.parse::<u32>().ok()).flatten();
    let by_id = number.map_or_else(String::new, |id| format!(" OR [System.Id] = {id}"));
    let query = format!(
        "SELECT [System.Id] FROM WorkItems WHERE [System.TeamProject] = @project AND ([System.Title] CONTAINS WORDS '{quoted_words}' \
         OR [System.Description] CONTAINS WORDS '{quoted_words}'{by_id}) ORDER BY [System.ChangedDate] DESC"
    );
    let mut set = super::hub::run_query_with(transport, found, place, None, &query)?;
    if set.items.is_empty() && let Some(id) = number {
        set.notes.push(format!("No work item {id} was found in {}/{}; use `xtstack item show {id}` to open an ID in any project.", place.org, place.project));
    }
    if set.rows.len() == SEARCH_CUT {
        set.notes.push(format!("Azure DevOps gave {SEARCH_CUT} results, so there can be more. Add a word."));
    }
    Ok(set)
}

fn own<'r, 'a>(readers: &'r Readers<'a>, place: &Project) -> Result<&'r Session<'a>, String> {
    let is_mine = |s: &&Session| s.identity.sign_in_name.eq_ignore_ascii_case(&place.account);
    readers.sessions.iter().find(is_mine).ok_or_else(|| format!("no PAT of {} for organization {}", place.account, place.org))
}

pub fn load_changed_with(transport: &dyn Transport, found: Import, place: &Project, since: &str, known: &[u32]) -> Result<ItemSet, String> {
    let readers = Readers::open(transport, &found, place)?;
    let session = own(&readers, place)?;
    let ids: Vec<String> = known.iter().take(KNOWN_LIMIT).map(u32::to_string).collect();
    let listed = if ids.is_empty() { String::new() } else { format!(" OR [System.Id] IN ({})", ids.join(", ")) };
    let query = format!(
        "SELECT [System.Id] FROM WorkItems WHERE [System.TeamProject] = @project AND [System.ChangedDate] > '{}' \
         AND ([System.AssignedTo] = @Me{listed}) ORDER BY [System.ChangedDate] DESC",
        quoted(since)
    );
    let url = format!("{}/_apis/wit/wiql?timePrecision=true&$top={RESULT_LIMIT}&api-version=7.1", base(place, None));
    let read = || {
        let reply = session.client.post_read(&url, &json!({ "query": query }), "query changed work items", WORK)?;
        let ids: Vec<u32> = list(&reply, "workItems").iter().filter_map(|w| number(w, "/id")).collect();
        read_items(session, &ids)
    };
    let (items, parents) = read().map_err(|error: AdoError| error.to_string())?;
    let rows = items.iter().map(|i| (i.id, parents.get(&i.id).copied())).collect();
    Ok(ItemSet { rows, items, reader: session.identity.sign_in_name.clone(), notes: Vec::new() })
}

pub(super) fn mentions(comment: &ItemComment, id: &str) -> bool {
    let html = comment.html.to_lowercase();
    let id = id.to_lowercase();
    !id.is_empty() && (html.contains(&format!("version:2.0,{id}")) || html.contains(&format!("@<{id}>")) || html.contains(&format!("@&lt;{id}&gt;")))
}

pub fn load_mentions_with(transport: &dyn Transport, found: Import, place: &Project, days: u32) -> Result<Vec<(ItemRef, ItemComment)>, String> {
    let readers = Readers::open(transport, &found, place)?;
    let session = own(&readers, place)?;
    let query = format!(
        "SELECT [System.Id] FROM WorkItems WHERE [System.TeamProject] = @project AND [System.ChangedDate] >= @Today - {days} \
         AND [System.History] CONTAINS WORDS '{}' ORDER BY [System.ChangedDate] DESC",
        quoted(&session.identity.display_name)
    );
    let url = format!("{}/_apis/wit/wiql?$top={MENTION_ITEMS}&api-version=7.1", base(place, None));
    let read = || {
        let reply = session.client.post_read(&url, &json!({ "query": query }), "find mentions", WORK)?;
        let ids: Vec<u32> = list(&reply, "workItems").iter().filter_map(|w| number(w, "/id")).collect();
        Ok(read_items(session, &ids)?.0)
    };
    let items = read().map_err(|error: AdoError| error.to_string())?;
    let comments = par_map(&items, |item| item_comments(session, &item.project, item.id));
    let mut out = Vec::new();
    for (item, comments) in items.iter().zip(comments) {
        let comments = comments.map_err(|e| e.to_string())?;
        out.extend(comments.into_iter().filter(|c| !c.mine && mentions(c, &session.identity.id)).map(|c| (item.reference(), c)));
    }
    out.sort_by_key(|(_, c)| std::cmp::Reverse(crate::dates::millis(&c.when)));
    Ok(out)
}

pub fn load_boards_with(transport: &dyn Transport, found: Import, place: &Project, team: Option<&str>) -> Result<Vec<Board>, String> {
    let readers = Readers::open(transport, &found, place)?;
    let root = format!("{}/_apis/work/boards", base(place, team));
    let read = |s: &Session| {
        let reply = s.client.get_json(&format!("{root}?api-version=7.1"), "list boards", WORK)?;
        let mut boards = Vec::new();
        for board in list(&reply, "value") {
            let url = format!("{root}/{}?api-version=7.1", segment(&text(board, "/id")));
            let full = s.client.get_json(&url, "read board", WORK)?;
            let columns = list(&full, "columns").iter().map(|c| BoardColumn {
                name: text(c, "/name"),
                limit: number(c, "/itemLimit").unwrap_or_default(),
                states: c.get("stateMappings").and_then(Value::as_object).into_iter().flatten().map(|(k, v)| (k.clone(), super::form::plain(v))).collect(),
            });
            boards.push(Board { name: text(board, "/name"), columns: columns.collect() });
        }
        Ok(boards)
    };
    readers.first(read).map(|r| r.0).map_err(|failed| notes(&failed).join("; "))
}
