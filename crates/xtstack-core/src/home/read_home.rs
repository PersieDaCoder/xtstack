use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use serde_json::{Value, json};

use crate::accounts::credentials::{Connection, Import};
use crate::accounts::session::{BASE, Session, sessions};
use crate::ado_http::client::{AdoError, ErrorKind, Transport, segment};
use crate::ado_http::read_helpers::{CODE, PAGE, WORK, is_expected, is_routed, list, number, par_map, text};
use crate::connectors::provider::Provider;
use crate::home::home_data::{CurrentSprint, HomeData, ItemWatch, LinkedPr, Me, PrWatch, Said, Source, SourceState};
use crate::home::home_events::Marks;
use crate::model::{ItemComment, LinkTarget, PrStatus, Project, Sprint, WorkItem, main_contributor};
use crate::pull_requests::read_pr::{commits, iterations, open_checks, pr_root, pr_status, raw_pr, reviewers, threads_of};
use crate::pull_requests::read_pr_lists::{all_pull_requests, my_pull_requests, pull_request};
use crate::sprint::read_sprints::{base, read_kinds};
use crate::work_items::read_item::artifact;
use crate::work_items::read_item_form::item_comments;
use crate::work_items::read_item_lists::{FIELDS, MINE, WORK_ITEM_LIMIT, batch, current_items, work_item};
use crate::work_items::search_items::{Link, mentions, parse_link};
use crate::work_items::sync_items;

const DONE_LIMIT: usize = 100;

const DONE: &str = "SELECT [System.Id] FROM WorkItems WHERE [System.TeamProject] = @project AND [System.AssignedTo] = @Me \
AND [Microsoft.VSTS.Common.StateChangeDate] >= @Today ORDER BY [System.ChangedDate] DESC";

const COUNT: &str = "System.CommentCount";
const MOVED: &str = "Microsoft.VSTS.Common.StateChangeDate";
const CHANGED_BY: &str = "System.ChangedBy";
const MENTION_LIMIT: usize = 100;

const MENTIONED: &str = "SELECT [System.Id] FROM WorkItems WHERE [System.Id] IN (@RecentMentions) \
AND [System.ChangedDate] >= @Today - 7 ORDER BY [System.ChangedDate] DESC";

#[derive(Clone, Debug, Default)]
pub struct HomeAsk {
    pub emails: Vec<(String, String)>,
    pub since: String,
    pub deep: bool,
    /// Only the pull requests: no work items and no sprints.
    pub prs_only: bool,
    /// Include closed pull requests (active, completed and abandoned) in the pull request read.
    pub include_closed: bool,
    pub marks: Marks,
    /// Pull requests (organization, id) that changed: read their threads and checks also when not `deep`.
    pub changed: Vec<(String, u32)>,
    pub before: Option<Box<HomeData>>,
}

#[derive(Clone, Debug, Default)]
pub struct HomeLoad {
    pub data: HomeData,
    pub retry_after: Option<u32>,
}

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

struct Org<'s, 'a> {
    name: String,
    sessions: Vec<&'s Session<'a>>,
    ids: Vec<String>,
}

pub fn load_home_with(transport: &dyn Transport, found: Import, ask: &HomeAsk) -> HomeLoad {
    let trouble = Trouble(Mutex::new((found.problems.clone(), None)));
    let connections: Vec<&Connection> = found.connections.iter().collect();
    let mut refused = Vec::new();
    let sessions = sessions(transport, &connections, &mut refused);
    refused.iter().for_each(|error| trouble.add(error, false));
    let orgs = organizations(&sessions);
    let me = identities(&orgs, &ask.emails);

    let work: Vec<&Session> = sessions.iter().filter(|s| !ask.prs_only && is_routed(&found.routes, s, false)).collect();
    // The three do not need one another. Only the links from work items to pull requests need both lists.
    let (pulls, sprints, listed) = std::thread::scope(|scope| {
        let sprints = scope.spawn(|| current_sprints(&work, ask, &trouble));
        let listed = scope.spawn(|| list_items(&work, ask, &trouble));
        let others = scope.spawn(|| list_mentions(&work, &trouble));
        let pulls = par_map(&orgs, |org| pull_requests(org, &found, ask, &me, &trouble));
        let sprints = sprints.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic));
        let listed = listed.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic));
        let others = others.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic));
        let listed = (listed, others);
        (pulls, sprints, listed)
    });
    let mut data = HomeData { me, ..HomeData::default() };
    let mut names: Vec<String> = Vec::new();
    for connection in &found.connections {
        if !names.iter().any(|n| n.eq_ignore_ascii_case(&connection.org)) {
            names.push(connection.org.clone());
        }
    }
    let mut code: HashMap<String, SourceState> = HashMap::new();
    for (org, (prs, state)) in orgs.iter().zip(pulls) {
        code.insert(org.name.to_lowercase(), state);
        data.prs.extend(prs);
    }
    data.sources = names
        .into_iter()
        .map(|name| {
            let lost = refused.iter().find(|e| *e.org == *name).map(|e| SourceState::Failed(e.to_string()));
            let state = code.remove(&name.to_lowercase()).or(lost).unwrap_or(SourceState::Failed("not signed in".into()));
            let mut accounts: Vec<String> =
                data.me.iter().filter(|m| m.org.eq_ignore_ascii_case(&name)).map(|m| m.account.clone()).collect();
            accounts.dedup();
            Source { org: name, accounts, state }
        })
        .collect();

    data.sprints = sprints;
    let (listed, others) = listed;
    data.items = items(listed, &orgs, ask, &data.prs, &trouble);
    data.mentions = mentioned(others, &work, &data.items, ask, &trouble);
    let (problems, retry_after) = trouble.0.into_inner().unwrap_or_else(|e| e.into_inner());
    data.problems = problems;
    if let Some(cache) = transport.cache() {
        cache.save();
    }
    HomeLoad { data, retry_after }
}

fn organizations<'s, 'a>(sessions: &'s [Session<'a>]) -> Vec<Org<'s, 'a>> {
    let mut orgs: Vec<Org> = Vec::new();
    for session in sessions {
        let name = &session.connection.org;
        let at = orgs.iter().position(|o| o.name.eq_ignore_ascii_case(name)).unwrap_or_else(|| {
            orgs.push(Org { name: name.clone(), sessions: Vec::new(), ids: Vec::new() });
            orgs.len() - 1
        });
        orgs[at].sessions.push(session);
        if !orgs[at].ids.contains(&session.identity.id) {
            orgs[at].ids.push(session.identity.id.clone());
        }
    }
    orgs
}

fn identities(orgs: &[Org], emails: &[(String, String)]) -> Vec<Me> {
    let mut out: Vec<Me> = Vec::new();
    for org in orgs {
        for session in &org.sessions {
            let account = &session.identity.sign_in_name;
            if out.iter().any(|m| m.org.eq_ignore_ascii_case(&org.name) && m.id == session.identity.id) {
                continue;
            }
            let own = emails.iter().filter(|(a, _)| a.eq_ignore_ascii_case(account)).map(|(_, email)| email.trim().to_lowercase());
            let mut emails: Vec<String> = own.filter(|e| !e.is_empty()).collect();
            if emails.is_empty() {
                emails.push(account.to_lowercase());
            }
            out.push(Me { org: org.name.clone(), account: account.clone(), id: session.identity.id.clone(), emails });
        }
    }
    out
}

impl<'s, 'a> Org<'s, 'a> {
    fn first<T>(&self, read: impl Fn(&Session) -> Result<T, AdoError>) -> Result<T, AdoError> {
        self.first_from(None, read)
    }

    /// Starts with the session that is known to see the resource. Another PAT often gets a 404, which costs a round trip.
    fn first_from<T>(&self, knows: Option<&Session>, read: impl Fn(&Session) -> Result<T, AdoError>) -> Result<T, AdoError> {
        let mut failed = None;
        let mut tried: Vec<&Connection> = Vec::new();
        for session in knows.into_iter().chain(self.sessions.iter().copied()) {
            if tried.iter().any(|c| c.token == session.connection.token) {
                continue;
            }
            tried.push(session.connection);
            match read(session) {
                Ok(value) => return Ok(value),
                Err(error) => failed = failed.or(Some(error)),
            }
        }
        Err(failed.unwrap_or_else(|| self.sessions[0].client.error(ErrorKind::Unexpected, "read", "no reader".into())))
    }
}

fn completed(session: &Session, project: Option<&str>, ids: &[String], since: &str) -> Result<Vec<Value>, AdoError> {
    let scope = project.map(|p| format!("/{}", segment(p))).unwrap_or_default();
    let replies = par_map(ids, |id| {
        let url = format!(
            "{BASE}/{}{scope}/_apis/git/pullrequests?searchCriteria.status=completed&searchCriteria.creatorId={}\
             &searchCriteria.queryTimeRangeType=closed&searchCriteria.minTime={}&$top={PAGE}&api-version=7.1",
            session.connection.org,
            segment(id),
            segment(since)
        );
        session.client.get_json(&url, "list merged pull requests", CODE)
    });
    let mut out = Vec::new();
    for reply in replies {
        out.extend_from_slice(list(&reply?, "value"));
    }
    Ok(out)
}

fn pull_requests(org: &Org, found: &Import, ask: &HomeAsk, me: &[Me], trouble: &Trouble) -> (Vec<PrWatch>, SourceState) {
    let ids: Vec<&str> = org.ids.iter().map(String::as_str).collect();
    let mut readers: Vec<&Session> = Vec::new();
    for session in &org.sessions {
        if !readers.iter().any(|r| r.connection.token == session.connection.token) {
            readers.push(session);
        }
    }
    let codes = |session: &Session| {
        org.sessions.iter().any(|s| s.connection.token == session.connection.token && is_routed(&found.routes, s, true))
    };
    readers.sort_by_key(|s| !codes(s));
    let (mut values, mut failures, mut read) = (Vec::new(), Vec::new(), false);
    for session in &readers {
        let mut projects: Vec<String> =
            org.sessions.iter().filter(|s| s.connection.token == session.connection.token).map(|s| s.connection.project.clone()).collect();
        projects.dedup();
        let only = if found.routes.is_empty() { &[][..] } else { &projects[..] };
        let (mine, failed) =
            if ask.include_closed { all_pull_requests(session, &ids, only) } else { my_pull_requests(session, &ids, only) };
        read |= failed.is_empty() || !mine.is_empty();
        values.extend(mine.into_iter().map(|v| (v, *session)));
        failures.extend(failed.into_iter().map(|e| (e, codes(session))));
        // Closed pull requests already came back with the open ones.
        if ask.include_closed || ask.since.is_empty() || !codes(session) {
            continue;
        }
        // As for the open ones: one list of the organization, and project by project if it is refused.
        if projects.len() > 1
            && let Ok(done) = completed(session, None, &org.ids, &ask.since)
        {
            let wanted = |v: &Value| projects.iter().any(|p| text(v, "/repository/project/name").eq_ignore_ascii_case(p));
            values.extend(done.into_iter().filter(wanted).map(|v| (v, *session)));
            continue;
        }
        for done in par_map(&projects, |project| completed(session, Some(project), &org.ids, &ask.since)) {
            match done {
                Ok(done) => values.extend(done.into_iter().map(|v| (v, *session))),
                Err(error) => failures.push((error, false)),
            }
        }
    }
    let state = match failures.first() {
        Some((error, _)) if !read && is_expected(error) => SourceState::NoCode,
        Some((error, _)) if !read => SourceState::Failed(error.to_string()),
        _ => SourceState::Ok,
    };
    failures.iter().for_each(|(error, loud)| trouble.add(error, is_expected(error) && (!loud || state == SourceState::NoCode)));
    let mut seen = HashSet::new();
    values.retain(|(value, _)| number(value, "/pullRequestId").is_some_and(|id| seen.insert(id)));
    let gone: Vec<u32> =
        ask.marks.tracked().into_iter().filter(|(o, id)| o.eq_ignore_ascii_case(&org.name) && !seen.contains(id)).map(|t| t.1).collect();
    if state == SourceState::Ok {
        for (at, value) in par_map(&gone, |id| org.first(|s| raw_pr(s, *id))).into_iter().enumerate() {
            match value {
                Ok(value) => values.push((value, org.sessions[0])),
                Err(error) => trouble.add(&AdoError { target: format!("PR {}", gone[at]).into(), ..error }, false),
            }
        }
    }
    let watched = par_map(&values, |(value, session)| watch(org, session, value, ask, me, trouble));
    (watched.into_iter().flatten().collect(), state)
}

fn watch(org: &Org, session: &Session, value: &Value, ask: &HomeAsk, me: &[Me], trouble: &Trouble) -> Option<PrWatch> {
    let mut pr = pull_request(value, &org.sessions, session)?;
    let status = pr_status(value);
    let head = text(value, "/lastMergeSourceCommit/commitId");
    let old = ask.before.iter().flat_map(|b| &b.prs).find(|w| w.pr.id == pr.id && w.pr.org.eq_ignore_ascii_case(&pr.org));
    let root = pr_root(&session.connection.org, value);
    let emails: Vec<&String> = me.iter().filter(|m| m.org.eq_ignore_ascii_case(&org.name)).flat_map(|m| &m.emails).collect();
    let same = old.filter(|o| o.head == head && !head.is_empty());
    let mine = match same.filter(|o| o.pr.contributors_loaded) {
        Some(old) => {
            pr.main_contributor = old.pr.main_contributor.clone();
            pr.main_contributor_commits = old.pr.main_contributor_commits;
            pr.contributors_loaded = true;
            old.mine
        }
        None => {
            // Reuse this read for the main contributor; an old cache without contributors refills once.
            match trouble.keep(org.first_from(Some(session), |s| commits(s, &root))) {
                Some(all) => {
                    if let Some((name, count)) = main_contributor(&all) {
                        pr.main_contributor = name;
                        pr.main_contributor_commits = count;
                    }
                    pr.contributors_loaded = true;
                    all.iter().any(|c| emails.iter().any(|e| **e == c.email))
                }
                None => {
                    if let Some(old) = old {
                        pr.main_contributor = old.pr.main_contributor.clone();
                        pr.main_contributor_commits = old.pr.main_contributor_commits;
                    }
                    old.is_some_and(|o| o.mine)
                }
            }
        }
    };
    let mut watch = PrWatch {
        status,
        creator: text(value, "/createdBy/id"),
        repo_id: text(value, "/repository/id"),
        project_id: text(value, "/repository/project/id"),
        mine,
        auto_complete: value.get("autoCompleteSetBy").is_some_and(Value::is_object),
        reviewers: reviewers(value, &org.ids),
        checks: old.and_then(|o| o.checks.clone()),
        threads: old.and_then(|o| o.threads.clone()),
        my_last: old.and_then(|o| o.my_last.clone()),
        pushed: old.and_then(|o| o.pushed.clone()),
        closed: value.get("closedDate").and_then(Value::as_str).map(str::to_string),
        pr: pr.clone(),
        head,
    };
    let reviewing = !mine && watch.reviewers.iter().any(|r| r.me);
    let read = ask.deep || old.is_none() || ask.changed.iter().any(|(o, id)| *id == pr.id && o.eq_ignore_ascii_case(&pr.org));
    if status != PrStatus::Active || !read || !(mine || reviewing) {
        watch.pr.open_threads = old.map_or(0, |o| o.pr.open_threads);
        return Some(watch);
    }
    if let Some(talk) = trouble.keep(org.first_from(Some(session), |s| threads_of(s, &root, &org.ids))) {
        pr.open_threads = talk.threads.iter().filter(|t| t.is_open()).count() as u32;
        (watch.threads, watch.my_last, watch.pr) = (Some(talk.threads), talk.my_last, pr);
    }
    let checks = trouble.keep(org.first_from(Some(session), |s| open_checks(s, &watch.project_id, watch.pr.id)));
    watch.checks = checks.or(watch.checks);
    if !mine
        && watch.my_last.is_some()
        && let Some(turns) = trouble.keep(org.first_from(Some(session), |s| iterations(s, &root)))
    {
        watch.pushed = turns.last().filter(|t| t.id > 1).map(|t| t.when.clone());
    }
    Some(watch)
}

fn current_sprints(work: &[&Session], ask: &HomeAsk, trouble: &Trouble) -> Vec<CurrentSprint> {
    if let Some(before) = ask.before.as_ref().filter(|_| !ask.deep) {
        // `before` holds the sprints of all services, and each connector gives its own.
        return before.sprints.iter().filter(|s| Provider::of(&s.place.org) == Provider::AzureDevOps).cloned().collect();
    }
    let mut places: Vec<(Project, &Session)> = Vec::new();
    for session in work {
        let place = Project {
            org: session.connection.org.clone(),
            project: session.connection.project.clone(),
            account: session.identity.sign_in_name.clone(),
        };
        if !places.iter().any(|(p, _)| p.org.eq_ignore_ascii_case(&place.org) && p.project.eq_ignore_ascii_case(&place.project)) {
            places.push((place, session));
        }
    }
    let read = par_map(&places, |(place, session)| {
        let url = format!("{}/_apis/work/teamsettings/iterations?$timeframe=current&api-version=7.1", base(place, None));
        session.client.get_json(&url, "read current sprint", WORK)
    });
    let day = |value: &Value, name: &str| value.pointer(name).and_then(Value::as_str).map(str::to_owned);
    let mut out = Vec::new();
    for ((place, _), reply) in places.into_iter().zip(read) {
        let reply = match reply {
            Ok(reply) => reply,
            Err(error) => {
                trouble.add(&error, is_expected(&error));
                continue;
            }
        };
        out.extend(list(&reply, "value").iter().map(|s| CurrentSprint {
            place: place.clone(),
            sprint: Sprint {
                id: text(s, "/id"),
                name: text(s, "/name"),
                path: text(s, "/path"),
                start: day(s, "/attributes/startDate"),
                finish: day(s, "/attributes/finishDate"),
            },
        }));
    }
    out
}

type Found<'s, 'a> = Vec<(ItemWatch, &'s Session<'a>)>;

fn list_items<'s, 'a>(work: &[&'s Session<'a>], ask: &HomeAsk, trouble: &Trouble) -> (Found<'s, 'a>, Links) {
    let lists = par_map(work, |session| {
        let followed = sync_items::follow(session);
        let queries = [(MINE, "", WORK_ITEM_LIMIT), (DONE, ask.since.as_str(), DONE_LIMIT)];
        let mut ids: Vec<u64> = par_map(&queries, |(query, day, top)| sync_items::wiql_since(session, followed.as_ref(), query, day, *top))
            .into_iter()
            .flat_map(|found| trouble.keep(found).unwrap_or_default())
            .collect();
        ids.sort_unstable();
        ids.dedup();
        read_items(session, &ids, ask, trouble)
    });
    let mut seen = HashSet::new();
    let mut found = Found::new();
    let mut links = Links::new();
    for (session, items) in work.iter().zip(lists) {
        for (watch, linked) in items {
            let key = (watch.item.org.to_lowercase(), watch.item.id);
            if seen.insert(key.clone()) {
                links.insert(key, linked);
                found.push((watch, *session));
            }
        }
    }
    (found, links)
}

type Mentions<'s, 'a> = Vec<(&'s Session<'a>, Vec<u64>)>;

/// The ids of the items where somebody mentioned you. One request for each PAT and organization.
fn list_mentions<'s, 'a>(work: &[&'s Session<'a>], trouble: &Trouble) -> Mentions<'s, 'a> {
    let mut readers: Vec<&'s Session<'a>> = Vec::new();
    for session in work {
        let same =
            |r: &&Session| r.connection.org.eq_ignore_ascii_case(&session.connection.org) && r.connection.token == session.connection.token;
        if !readers.iter().any(same) {
            readers.push(session);
        }
    }
    let read = par_map(&readers, |session| {
        let url = format!("{BASE}/{}/_apis/wit/wiql?$top={MENTION_LIMIT}&api-version=7.1", session.connection.org);
        let reply = session.client.post_read(&url, &json!({ "query": MENTIONED }), "find mentions", WORK);
        // Only for notifications. A server that does not know the macro makes no noise.
        let reply = reply.map_err(|error| trouble.add(&error, true)).unwrap_or_default();
        list(&reply, "workItems").iter().filter_map(|w| w.get("id")?.as_u64()).collect()
    });
    readers.into_iter().zip(read).collect()
}

/// The items of other people where somebody mentioned you, in the projects of the app.
fn mentioned(found: Mentions, work: &[&Session], mine: &[ItemWatch], ask: &HomeAsk, trouble: &Trouble) -> Vec<ItemWatch> {
    let is_mine = |org: &str, id: u64| mine.iter().any(|w| u64::from(w.item.id) == id && w.item.org.eq_ignore_ascii_case(org));
    let is_here = |item: &WorkItem| {
        work.iter().any(|s| s.connection.org.eq_ignore_ascii_case(&item.org) && s.connection.project.eq_ignore_ascii_case(&item.project))
    };
    let mut fields = FIELDS.to_vec();
    fields.extend([COUNT, CHANGED_BY]);
    let mut seen = HashSet::new();
    let mut items: Vec<(ItemWatch, &Session)> = Vec::new();
    for (session, mut ids) in found {
        ids.retain(|id| !is_mine(&session.connection.org, *id));
        if ids.is_empty() {
            continue;
        }
        let values = batch(session, &ids, &fields, "read mentions").map_err(|error| trouble.add(&error, true)).unwrap_or_default();
        for value in &values {
            let Some(item) = work_item(session, value).filter(is_here) else { continue };
            if !seen.insert((item.org.to_lowercase(), item.id)) {
                continue;
            }
            let field = |name: &str| value.get("fields").and_then(|f| f.get(name));
            let watch = ItemWatch {
                comments: field(COUNT).and_then(Value::as_u64).unwrap_or_default() as u32,
                changed_by: field(CHANGED_BY).and_then(|who| someone_else(who, session)),
                category: String::new(),
                others: None,
                prs: None,
                screenshot: None,
                done: None,
                item,
            };
            items.push((watch, session));
        }
    }
    let before: Vec<&ItemWatch> = ask.before.iter().flat_map(|b| b.mentions.iter().chain(&b.items)).collect();
    let read = par_map(&items, |(watch, session)| {
        let (org, id) = (&watch.item.org, watch.item.id);
        let old = before.iter().find(|w| w.item.id == id && w.item.org.eq_ignore_ascii_case(org));
        if let Some(old) = old.filter(|o| o.comments == watch.comments && o.others.is_some()) {
            return old.others.clone();
        }
        // The first look at an organization only learns how many comments there are.
        let new = ask.marks.comment_count(org, id).map_or(ask.marks.knows(org), |known| watch.comments > known);
        let comments = new.then(|| trouble.keep(item_comments(session, &watch.item.project, id)))??;
        Some(said_by_others(&comments, session))
    });
    items.into_iter().zip(read).map(|((watch, _), others)| ItemWatch { others, ..watch }).collect()
}

fn said_by_others(comments: &[ItemComment], session: &Session) -> Vec<Said> {
    let said = |c: &ItemComment| Said { when: c.when.clone(), mentions_me: mentions(c, &session.identity.id), by: c.author.name.clone() };
    comments.iter().filter(|c| !c.mine).map(said).collect()
}

fn items((mut found, links): (Found, Links), orgs: &[Org], ask: &HomeAsk, prs: &[PrWatch], trouble: &Trouble) -> Vec<ItemWatch> {
    link_pull_requests(&mut found, &links, orgs, prs, ask, trouble);
    let read = par_map(&found, |(watch, session)| {
        let known = ask.marks.comment_count(&watch.item.org, watch.item.id);
        let old = old_item(ask, watch);
        let same = old.filter(|o| o.comments == watch.comments && o.others.is_some());
        // An item that is new to you can come with a comment for you.
        let grew = known.map_or(watch.comments > 0 && ask.marks.knows(&watch.item.org), |known| watch.comments > known);
        let ready = watch.done.is_none()
            && watch.prs.as_ref().is_some_and(|p| !p.is_empty() && p.iter().all(|p| p.status == Some(PrStatus::Completed)));
        if let Some(old) = same.filter(|o| !ready || o.screenshot.is_some()) {
            return Some((old.others.clone(), old.screenshot));
        }
        if !grew && !ready {
            return None;
        }
        let comments = trouble.keep(item_comments(session, &watch.item.project, watch.item.id))?;
        let picture = comments.iter().any(|c| c.html.to_lowercase().contains("<img"));
        Some((Some(said_by_others(&comments, session)), Some(picture)))
    });
    let mut out = Vec::new();
    for ((mut watch, _), read) in found.into_iter().zip(read) {
        if let Some((others, picture)) = read {
            let file = watch.screenshot == Some(true);
            (watch.others, watch.screenshot) = (others, picture.map(|p| p || file));
        }
        out.push(watch);
    }
    out
}

fn old_item<'b>(ask: &'b HomeAsk, watch: &ItemWatch) -> Option<&'b ItemWatch> {
    ask.before.iter().flat_map(|b| &b.items).find(|w| w.item.id == watch.item.id && w.item.org.eq_ignore_ascii_case(&watch.item.org))
}

/// The name of the person, when it is not you.
fn someone_else(who: &Value, session: &Session) -> Option<String> {
    let part = |name: &str| who.get(name).and_then(Value::as_str).unwrap_or_default();
    let me = &session.identity;
    let mine = part("id").eq_ignore_ascii_case(&me.id) || part("uniqueName").eq_ignore_ascii_case(&me.sign_in_name);
    (!mine && !part("displayName").is_empty()).then(|| part("displayName").to_string())
}

type Linked = (Vec<(String, u32)>, bool);
type Links = HashMap<(String, u32), Linked>;

fn read_items(session: &Session, ids: &[u64], ask: &HomeAsk, trouble: &Trouble) -> Vec<(ItemWatch, Linked)> {
    if ids.is_empty() {
        return Vec::new();
    }
    let mut fields = FIELDS.to_vec();
    fields.extend([COUNT, MOVED, CHANGED_BY]);
    let Some(found) = trouble.keep(current_items(session, ids, &fields, true, "read work items")) else { return Vec::new() };
    if let Some(error) = &found.links_failed {
        trouble.add(error, false);
    }
    let place = Project { org: session.connection.org.clone(), project: session.connection.project.clone(), account: String::new() };
    let kinds = trouble.keep(read_kinds(session, &place)).unwrap_or_default();
    let today = crate::dates::millis(&ask.since);
    let mut out = Vec::new();
    for value in &found.values {
        let Some(item) = work_item(session, value) else { continue };
        let kind = kinds.iter().find(|k| k.kind.eq_ignore_ascii_case(&item.kind));
        let category =
            kind.and_then(|k| k.states.iter().find(|s| s.0.eq_ignore_ascii_case(&item.state))).map(|s| s.1.clone()).unwrap_or_default();
        let field = |name: &str| value.get("fields").and_then(|f| f.get(name));
        let moved = field(MOVED).and_then(Value::as_str).map(str::to_string);
        let closed =
            ["Completed", "Resolved"].iter().any(|c| category.eq_ignore_ascii_case(c)) || item.state.eq_ignore_ascii_case("Closed");
        let recent = moved.as_deref().and_then(crate::dates::millis) >= today && today.is_some();
        let testing = item.state.to_lowercase().contains("test");
        if closed && !recent {
            continue;
        }
        if category.eq_ignore_ascii_case("Removed") {
            continue;
        }
        let links = linked(&session.connection.org, value);
        let watch = ItemWatch {
            comments: field(COUNT).and_then(Value::as_u64).unwrap_or_default() as u32,
            others: None,
            prs: None,
            screenshot: None,
            done: moved.filter(|_| recent && (closed || testing)),
            changed_by: field(CHANGED_BY).and_then(|who| someone_else(who, session)),
            category,
            item,
        };
        out.push((watch, links));
    }
    out
}

fn link_pull_requests(found: &mut [(ItemWatch, &Session)], links: &Links, orgs: &[Org], prs: &[PrWatch], ask: &HomeAsk, trouble: &Trouble) {
    let mut states: HashMap<(String, u32), (Option<PrStatus>, Option<String>)> =
        prs.iter().map(|w| ((w.pr.org.to_lowercase(), w.pr.id), (Some(w.status), w.closed.clone()))).collect();
    let old = ask
        .before
        .iter()
        .flat_map(|b| &b.items)
        .flat_map(|i| i.prs.iter().flatten())
        .filter(|p| p.status == Some(PrStatus::Completed) || !ask.deep && p.status == Some(PrStatus::Abandoned));
    for pr in old {
        states.entry((pr.org.to_lowercase(), pr.id)).or_insert((pr.status, pr.closed.clone()));
    }
    let mut missing: Vec<(String, u32)> =
        links.values().flat_map(|l| &l.0).map(|(org, id)| (org.to_lowercase(), *id)).filter(|k| !states.contains_key(k)).collect();
    missing.sort();
    missing.dedup();
    let read = par_map(&missing, |(name, id)| {
        let org = orgs.iter().find(|o| o.name.eq_ignore_ascii_case(name))?;
        org.first(|s| raw_pr(s, *id)).map_err(|error| trouble.add(&error, is_expected(&error))).ok()
    });
    for (key, value) in missing.into_iter().zip(read) {
        let closed = value.as_ref().and_then(|v| v.get("closedDate")?.as_str().map(str::to_string));
        states.insert(key, (value.as_ref().map(pr_status), closed));
    }
    for (watch, _) in found {
        let Some((prs, picture)) = links.get(&(watch.item.org.to_lowercase(), watch.item.id)) else { continue };
        watch.screenshot = picture.then_some(true);
        let state = |(org, id): &(String, u32)| {
            let (status, closed) = states.get(&(org.to_lowercase(), *id)).cloned().unwrap_or_default();
            LinkedPr { org: org.clone(), id: *id, status, closed }
        };
        watch.prs = Some(prs.iter().map(state).collect());
    }
}

fn linked(org: &str, value: &Value) -> Linked {
    let mut out: Vec<(String, u32)> = Vec::new();
    let mut picture = false;
    for relation in list(value, "relations") {
        let url = text(relation, "/url");
        let pr = match text(relation, "/rel").as_str() {
            "ArtifactLink" => match artifact(&url) {
                LinkTarget::PullRequest { id, .. } => Some((org.to_string(), id)),
                _ => None,
            },
            "Hyperlink" => match parse_link(&url) {
                Some(Link::Pr { org, id }) if Provider::of(&org) == Provider::AzureDevOps => Some((org, id)),
                _ => None,
            },
            "AttachedFile" => {
                let name = text(relation, "/attributes/name").to_lowercase();
                picture |= [".png", ".jpg", ".jpeg", ".gif", ".webp"].iter().any(|end| name.ends_with(end));
                None
            }
            _ => None,
        };
        out.extend(pr.filter(|pr| !out.contains(pr)));
    }
    (out, picture)
}
