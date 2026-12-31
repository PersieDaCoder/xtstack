use std::collections::{BTreeMap, HashMap, HashSet};

use serde_json::Value;

use crate::accounts::credentials::Import;
use crate::accounts::session::{BASE, Session};
use crate::ado_http::client::{AdoError, ErrorKind, Transport, segment};
use crate::ado_http::read_helpers::{CODE, Limits, list, number, par_map, text};
use crate::dates::millis;
use crate::model::{
    Branch, BuildInfo, Check, CheckState, CommitInfo, ItemRef, Iteration, MergeStrategy, PrComment, PrConflict, PrConflicts, PrDetail,
    PrKey, PrOverview, PrStatus, PrThread, Project, PullRequest, Repo, Reviewer, Side, ThreadStatus, main_contributor,
};
use crate::pull_requests::read_pr_files::pr_detail;
use crate::pull_requests::read_pr_lists::{pr_url, pull_request, status, vote};
use crate::sprint::read_sprints::{Readers, base, notes};
use crate::work_items::read_item::references;
use crate::work_items::read_item_form::person;

const MERGE_POLICY: &str = "fa4e907d-c16b-4a4c-9dfa-4916e5d171ab";
const BUILD: &str = "Build (read)";
const COMMITS: usize = 1000;
const CONFLICTS: usize = 500;

pub(crate) fn status_name(status: ThreadStatus) -> &'static str {
    match status {
        ThreadStatus::Active => "active",
        ThreadStatus::Fixed => "fixed",
        ThreadStatus::WontFix => "wontFix",
        ThreadStatus::Closed => "closed",
        ThreadStatus::ByDesign => "byDesign",
        ThreadStatus::Pending => "pending",
    }
}

pub(crate) fn pr_status(value: &Value) -> PrStatus {
    match text(value, "/status").as_str() {
        "completed" => PrStatus::Completed,
        "abandoned" => PrStatus::Abandoned,
        _ => PrStatus::Active,
    }
}

pub(crate) fn pr_root(org: &str, value: &Value) -> String {
    format!(
        "{BASE}/{org}/_apis/git/repositories/{}/pullRequests/{}",
        segment(&text(value, "/repository/id")),
        number(value, "/pullRequestId").unwrap_or_default()
    )
}

pub(crate) fn raw_pr(session: &Session, id: u32) -> Result<Value, AdoError> {
    let url = format!("{BASE}/{}/_apis/git/pullrequests/{id}?api-version=7.1", session.connection.org);
    let value = session.client.get_json(&url, "read pull request", CODE)?;
    if number(&value, "/pullRequestId") != Some(id) {
        return Err(session.client.error(ErrorKind::Unexpected, "read pull request", "the reply has no pull request".into()));
    }
    Ok(value)
}

fn conflict(value: &Value) -> Option<PrConflict> {
    let path =
        ["/conflictPath", "/originalPath"].into_iter().map(|field| text(value, field)).find(|path| !path.trim_matches('/').is_empty())?;
    Some(PrConflict { path: path.trim_start_matches('/').to_string(), kind: text(value, "/conflictType") })
}

fn conflicts_of(session: &Session, url: &str) -> Result<PrConflicts, AdoError> {
    let reply = session.client.get_json(url, "read pull request conflicts", CODE)?;
    let mut files = Vec::new();
    let mut seen = HashSet::new();
    for value in list(&reply, "value") {
        let Some(conflict) = conflict(value) else { continue };
        if seen.insert(conflict.path.clone()) {
            files.push(conflict);
        }
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    files.truncate(CONFLICTS);
    let total = number(&reply, "/count").unwrap_or(files.len() as u32).max(files.len() as u32);
    Ok(PrConflicts { total, files })
}

pub(crate) fn iterations(session: &Session, root: &str) -> Result<Vec<Iteration>, AdoError> {
    let reply = session.client.get_json(&format!("{root}/iterations?api-version=7.1"), "read pull request iterations", CODE)?;
    let mut all: Vec<Iteration> = list(&reply, "value")
        .iter()
        .filter_map(|i| {
            Some(Iteration {
                id: number(i, "/id")?,
                author: i.get("author").map(person).unwrap_or_default(),
                when: text(i, "/createdDate"),
                commit: text(i, "/sourceRefCommit/commitId"),
            })
        })
        .collect();
    all.sort_by_key(|i| i.id);
    Ok(all)
}

fn check(value: &Value, org: &str, project: &str) -> Option<Check> {
    let on = |path: &str, default: bool| value.pointer(path).and_then(Value::as_bool).unwrap_or(default);
    if !on("/configuration/isEnabled", true) || on("/configuration/isDeleted", false) {
        return None;
    }
    let named = text(value, "/configuration/settings/displayName");
    let name = if named.is_empty() { text(value, "/configuration/type/displayName") } else { named };
    let build = number(value, "/context/buildId");
    Some(Check {
        id: text(value, "/evaluationId"),
        name,
        state: match text(value, "/status").as_str() {
            "approved" => CheckState::Approved,
            "running" => CheckState::Running,
            "rejected" => CheckState::Rejected,
            "broken" => CheckState::Broken,
            "notApplicable" => CheckState::NotApplicable,
            _ => CheckState::Queued,
        },
        blocking: on("/configuration/isBlocking", false),
        url: build.map(|id| format!("{BASE}/{org}/{}/_build/results?buildId={id}", segment(project))),
        build,
    })
}

pub(crate) fn checks(session: &Session, project_id: &str, id: u32) -> Result<Vec<Check>, AdoError> {
    evaluations(session, project_id, id, |_| true)
}

/// Azure DevOps rejects the merge strategy policy until a merge type is chosen, so an open pull request has not failed it.
pub(crate) fn open_checks(session: &Session, project_id: &str, id: u32) -> Result<Vec<Check>, AdoError> {
    evaluations(session, project_id, id, |v| text(v, "/configuration/type/id") != MERGE_POLICY)
}

fn evaluations(session: &Session, project_id: &str, id: u32, keep: fn(&Value) -> bool) -> Result<Vec<Check>, AdoError> {
    let org = &session.connection.org;
    let artifact = segment(&format!("vstfs:///CodeReview/CodeReviewId/{project_id}/{id}"));
    let url =
        format!("{BASE}/{org}/{}/_apis/policy/evaluations?artifactId={artifact}&$top=200&api-version=7.1-preview.1", segment(project_id));
    let reply = session.client.get_json(&url, "read branch policies", CODE)?;
    Ok(list(&reply, "value").iter().filter(|v| keep(v)).filter_map(|v| check(v, org, project_id)).collect())
}

fn statuses(session: &Session, root: &str) -> Result<Vec<Check>, AdoError> {
    let reply = session.client.get_json(&format!("{root}/statuses?api-version=7.1"), "read pull request statuses", CODE)?;
    let mut latest: BTreeMap<String, &Value> = BTreeMap::new();
    for value in list(&reply, "value") {
        let key = format!("{}/{}", text(value, "/context/genre"), text(value, "/context/name"));
        if latest.get(&key).is_none_or(|old| number(old, "/id") <= number(value, "/id")) {
            latest.insert(key, value);
        }
    }
    Ok(latest
        .into_iter()
        .map(|(key, value)| Check {
            id: format!("status:{key}"),
            name: text(value, "/context/name"),
            state: match text(value, "/state").as_str() {
                "succeeded" => CheckState::Approved,
                "failed" => CheckState::Rejected,
                "error" => CheckState::Broken,
                "notApplicable" => CheckState::NotApplicable,
                _ => CheckState::Queued,
            },
            blocking: false,
            build: None,
            url: Some(text(value, "/targetUrl")).filter(|u| u.starts_with("https://")),
        })
        .collect())
}

pub(crate) fn strategies(session: &Session, value: &Value) -> Result<Vec<MergeStrategy>, AdoError> {
    let url = format!(
        "{BASE}/{}/{}/_apis/git/policy/configurations?repositoryId={}&refName={}&api-version=7.1",
        session.connection.org,
        segment(&text(value, "/repository/project/id")),
        segment(&text(value, "/repository/id")),
        segment(&text(value, "/targetRefName"))
    );
    let reply = session.client.get_json(&url, "read merge rules", CODE)?;
    let mut allowed = vec![MergeStrategy::NoFastForward, MergeStrategy::Squash, MergeStrategy::Rebase, MergeStrategy::RebaseMerge];
    for rule in list(&reply, "value") {
        let on = |path: &str| rule.pointer(path).and_then(Value::as_bool).unwrap_or_default();
        if text(rule, "/type/id") != MERGE_POLICY || !on("/isEnabled") || !on("/isBlocking") || on("/isDeleted") {
            continue;
        }
        if rule.pointer("/settings/useSquashMerge").is_some() {
            let squash = on("/settings/useSquashMerge");
            allowed.retain(|s| (*s == MergeStrategy::Squash) == squash);
            continue;
        }
        allowed.retain(|s| {
            on(match s {
                MergeStrategy::NoFastForward => "/settings/allowNoFastForward",
                MergeStrategy::Squash => "/settings/allowSquash",
                MergeStrategy::Rebase => "/settings/allowRebase",
                MergeStrategy::RebaseMerge => "/settings/allowRebaseMerge",
            })
        });
    }
    Ok(allowed)
}

pub(crate) fn commits(session: &Session, root: &str) -> Result<Vec<CommitInfo>, AdoError> {
    let reply = session.client.get_json(&format!("{root}/commits?$top={COMMITS}&api-version=7.1"), "read pull request commits", CODE)?;
    Ok(list(&reply, "value")
        .iter()
        .map(|c| CommitInfo {
            sha: text(c, "/commitId"),
            author: text(c, "/author/name"),
            email: text(c, "/author/email").to_lowercase(),
            message: text(c, "/comment"),
            when: text(c, "/author/date"),
        })
        .collect())
}

pub(crate) fn work_item_ids(session: &Session, root: &str) -> Result<Vec<u32>, AdoError> {
    let reply = session.client.get_json(&format!("{root}/workitems?$top=200&api-version=7.1"), "read linked work items", CODE)?;
    Ok(list(&reply, "value").iter().filter_map(|w| text(w, "/id").parse().ok().or_else(|| number(w, "/id"))).collect())
}

#[derive(Default)]
pub(crate) struct Talk {
    pub(crate) threads: Vec<PrThread>,
    pub(crate) my_last: Option<String>,
}

pub(crate) fn threads_of(session: &Session, root: &str, mine: &[String]) -> Result<Talk, AdoError> {
    let reply = session.client.get_json(&format!("{root}/threads?api-version=7.1"), "read pull request threads", CODE)?;
    let is_mine = |id: &str| mine.iter().any(|m| m.eq_ignore_ascii_case(id));
    let gone = |v: &Value| v.get("isDeleted").and_then(Value::as_bool).unwrap_or_default();
    let mut talk = Talk::default();
    let mut acted = |when: String| {
        if millis(&when) > talk.my_last.as_deref().and_then(millis) {
            talk.my_last = Some(when);
        }
    };
    let mut threads = Vec::new();
    for value in list(&reply, "value") {
        let all = list(value, "comments");
        if text(value, "/properties/CodeReviewThreadType/$value") == "VoteUpdate" {
            let voter = value
                .pointer("/properties/CodeReviewVotedByIdentity/$value")
                .map(crate::work_items::read_item_form::plain)
                .unwrap_or_default();
            let voter = value
                .pointer(&format!("/identities/{voter}"))
                .map(person)
                .or_else(|| all.first()?.get("author").map(person))
                .unwrap_or_default();
            if is_mine(&voter.id) {
                acted(text(value, "/publishedDate"));
            }
            continue;
        }
        let comments: Vec<PrComment> = all
            .iter()
            .filter(|c| !gone(c) && text(c, "/commentType") != "system")
            .map(|c| {
                let author = c.get("author").map(person).unwrap_or_default();
                PrComment {
                    id: number(c, "/id").unwrap_or_default(),
                    parent: number(c, "/parentCommentId").unwrap_or_default(),
                    mine: is_mine(&author.id),
                    author,
                    body: text(c, "/content"),
                    when: text(c, "/publishedDate"),
                }
            })
            .collect();
        comments.iter().filter(|c| c.mine).for_each(|c| acted(c.when.clone()));
        let Some(id) = number(value, "/id").filter(|_| !gone(value) && !comments.is_empty()) else { continue };
        let line = |name: &str| number(value, &format!("/threadContext/{name}/line"));
        let old = line("rightFileStart").is_none() && line("leftFileStart").is_some();
        let (first, last) = if old { (line("leftFileStart"), line("leftFileEnd")) } else { (line("rightFileStart"), line("rightFileEnd")) };
        threads.push(PrThread {
            id,
            path: value.pointer("/threadContext/filePath").and_then(Value::as_str).map(|p| p.trim_start_matches('/').to_string()),
            side: if old { Side::Old } else { Side::New },
            first,
            last: last.or(first),
            status: status(&text(value, "/status")),
            updated: text(value, "/lastUpdatedDate"),
            comments,
        });
    }
    talk.threads = threads;
    Ok(talk)
}

pub(crate) fn reviewers(value: &Value, mine: &[String]) -> Vec<Reviewer> {
    let on = |r: &Value, key: &str| r.get(key).and_then(Value::as_bool).unwrap_or_default();
    list(value, "reviewers")
        .iter()
        .map(|r| {
            let person = person(r);
            Reviewer {
                me: mine.iter().any(|m| m.eq_ignore_ascii_case(&person.id)),
                person,
                vote: vote(r.get("vote").and_then(Value::as_i64).unwrap_or_default()),
                required: on(r, "isRequired"),
                declined: on(r, "hasDeclined"),
            }
        })
        .collect()
}

fn linked_items(readers: &Readers, pr: &PullRequest, ids: &[u32], problems: &mut Vec<String>) -> Vec<ItemRef> {
    if ids.is_empty() {
        return Vec::new();
    }
    let found = readers.first(|s| references(s, ids)).map(|r| r.0).unwrap_or_else(|failed| {
        problems.extend(notes(&failed));
        HashMap::new()
    });
    let empty = |id: u32| ItemRef {
        org: pr.org.clone(),
        project: pr.project.clone(),
        account: pr.account.clone(),
        id,
        kind: String::new(),
        title: String::new(),
        state: String::new(),
        assigned_to: String::new(),
        remaining: None,
    };
    ids.iter().map(|id| found.get(id).cloned().unwrap_or_else(|| empty(*id))).collect()
}

pub fn load_overview_with(transport: &dyn Transport, found: Import, key: &PrKey) -> Result<PrOverview, String> {
    let readers = Readers::open(transport, &found, &key.place)?;
    let (value, session) = readers.first(|s| raw_pr(s, key.id)).map_err(|failed| notes(&failed).join("; "))?;
    let mine: Vec<String> = readers.sessions.iter().map(|s| s.identity.id.clone()).collect();
    let all: Vec<&Session> = readers.sessions.iter().collect();
    let Some(mut pr) = pull_request(&value, &all, session) else { return Err(format!("the reply has no pull request {}", key.id)) };
    let root = pr_root(&session.connection.org, &value);
    let project_id = text(&value, "/repository/project/id");
    let has_conflicts = text(&value, "/mergeStatus") == "conflicts";
    let conflicts_url = format!(
        "{BASE}/{}/_apis/git/repositories/{}/pullRequests/{}/conflicts?api-version=7.1",
        session.connection.org,
        segment(&text(&value, "/repository/id")),
        key.id
    );
    let (mut policies, mut status, mut changes, mut turns, mut items, mut merge, mut talk) =
        (Ok(Vec::new()), Ok(Vec::new()), Ok(Vec::new()), Ok(Vec::new()), Ok(Vec::new()), Ok(Vec::new()), Ok(Talk::default()));
    let mut conflicts = Ok::<PrConflicts, AdoError>(PrConflicts::default());
    std::thread::scope(|scope| {
        scope.spawn(|| policies = checks(session, &project_id, key.id));
        scope.spawn(|| status = statuses(session, &root));
        scope.spawn(|| changes = commits(session, &root));
        scope.spawn(|| turns = iterations(session, &root));
        scope.spawn(|| items = work_item_ids(session, &root));
        scope.spawn(|| merge = strategies(session, &value));
        scope.spawn(|| talk = threads_of(session, &root, &mine));
        if has_conflicts {
            scope.spawn(|| conflicts = conflicts_of(session, &conflicts_url));
        }
    });
    let mut problems = Vec::new();
    fn keep<T: Default>(result: Result<T, AdoError>, problems: &mut Vec<String>) -> T {
        result.unwrap_or_else(|error| {
            problems.push(error.to_string());
            T::default()
        })
    }
    let threads_loaded = talk.is_ok();
    let talk = keep(talk, &mut problems);
    let turns = keep(turns, &mut problems);
    let contributors_loaded = changes.is_ok();
    let all_commits = keep(changes, &mut problems);
    if contributors_loaded {
        pr.contributors_loaded = true;
        if let Some((name, count)) = main_contributor(&all_commits) {
            pr.main_contributor = name;
            pr.main_contributor_commits = count;
        }
    }
    let mut checks = keep(policies, &mut problems);
    checks.extend(keep(status, &mut problems));
    let ids = keep(items, &mut problems);
    let items = linked_items(&readers, &pr, &ids, &mut problems);
    pr.open_threads = talk.threads.iter().filter(|t| t.is_open()).count() as u32;
    pr.threads_loaded = threads_loaded;
    let last = talk.my_last.as_deref().and_then(millis);
    let reviewed = last.and_then(|last| turns.iter().filter(|t| millis(&t.when).is_some_and(|at| at <= last)).map(|t| t.id).max());
    if !session.identity.sign_in_name.eq_ignore_ascii_case(&key.place.account) {
        problems.push(format!("read with {}; {} could not read it", session.identity.sign_in_name, key.place.account));
    }
    Ok(PrOverview {
        status: pr_status(&value),
        description: text(&value, "/description"),
        creator: value.get("createdBy").map(person).unwrap_or_default(),
        url: web(&pr),
        repo_id: text(&value, "/repository/id"),
        project_id,
        head: text(&value, "/lastMergeSourceCommit/commitId"),
        merge: text(&value, "/mergeStatus"),
        auto_complete: value.get("autoCompleteSetBy").filter(|v| v.is_object()).map(person),
        reviewers: reviewers(&value, &mine),
        checks,
        commits: all_commits,
        iterations: turns,
        items,
        strategies: keep(merge, &mut problems),
        threads: talk.threads,
        conflicts: keep(conflicts, &mut problems),
        my_last: talk.my_last,
        reviewed,
        reader: session.identity.sign_in_name.clone(),
        notes: problems,
        pr,
    })
}

pub(crate) fn web(pr: &PullRequest) -> String {
    web_of(&pr.key())
}

/// The page of a pull request in the browser.
pub fn web_of(key: &PrKey) -> String {
    format!("{BASE}/{}/{}/_git/{}/pullrequest/{}", key.place.org, segment(&key.place.project), segment(&key.repo), key.id)
}

pub fn load_compare_with(
    transport: &dyn Transport,
    found: Import,
    pr: &PullRequest,
    from: u32,
    to: u32,
    limits: Limits,
) -> Result<PrDetail, String> {
    if from >= to {
        return Err("Choose an older iteration on the left.".into());
    }
    pr_detail(transport, found, pr, Some((from, to)), limits)
}

fn read_code<T>(
    transport: &dyn Transport,
    found: &Import,
    place: &Project,
    read: impl Fn(&Session) -> Result<T, AdoError>,
) -> Result<T, String> {
    let readers = Readers::open(transport, found, place)?;
    readers.first(read).map(|r| r.0).map_err(|failed| notes(&failed).join("; "))
}

/// One pull request with its main contributor and their commit count, or why the read failed.
pub type ContributorReply = (PrKey, Result<Option<(String, u32)>, String>);

/// Reads the main contributor for a batch of pull requests, one commit read per pull request.
/// Each entry is independent: one failed read leaves only that pull request unloaded for now.
pub fn load_contributors_with(transport: &dyn Transport, found: Import, keys: &[PrKey]) -> Vec<ContributorReply> {
    par_map(keys, |key| {
        let read = || -> Result<Option<(String, u32)>, String> {
            let readers = Readers::open(transport, &found, &key.place)?;
            let root = format!("{}/pullRequests/{}", pr_url(&key.place.org, &key.place.project, &key.repo), key.id);
            let (all, _) = readers.first(|s| commits(s, &root)).map_err(|failed| notes(&failed).join("; "))?;
            Ok(main_contributor(&all))
        };
        (key.clone(), read())
    })
}

pub fn load_repos_with(transport: &dyn Transport, found: Import, place: &Project) -> Result<Vec<Repo>, String> {
    let url = format!("{}/_apis/git/repositories?api-version=7.1", base(place, None));
    let mut repos = read_code(transport, &found, place, |s| {
        let reply = s.client.get_json(&url, "list repositories", CODE)?;
        Ok(list(&reply, "value")
            .iter()
            .filter(|r| !r.get("isDisabled").and_then(Value::as_bool).unwrap_or_default())
            .map(|r| Repo {
                id: text(r, "/id"),
                name: text(r, "/name"),
                project_id: text(r, "/project/id"),
                default_branch: text(r, "/defaultBranch").trim_start_matches("refs/heads/").to_string(),
            })
            .collect::<Vec<_>>())
    })?;
    repos.sort_by_key(|r| r.name.to_lowercase());
    Ok(repos)
}

pub fn load_branches_with(
    transport: &dyn Transport,
    found: Import,
    place: &Project,
    repo: &str,
    wanted: &str,
) -> Result<Vec<Branch>, String> {
    let only = if wanted.trim().is_empty() { String::new() } else { format!("&filterContains={}", segment(wanted.trim())) };
    let url = format!("{}/refs?filter=heads/{only}&$top=1000&api-version=7.1", pr_url(&place.org, &place.project, repo));
    read_code(transport, &found, place, |s| {
        let reply = s.client.get_json(&url, "list branches", CODE)?;
        Ok(list(&reply, "value")
            .iter()
            .map(|r| Branch { name: text(r, "/name").trim_start_matches("refs/heads/").to_string(), commit: text(r, "/objectId") })
            .collect())
    })
}

pub fn load_builds_with(transport: &dyn Transport, found: Import, key: &PrKey) -> Result<Vec<BuildInfo>, String> {
    let url = format!("{}/_apis/build/builds?branchName=refs/pull/{}/merge&$top=20&api-version=7.1", base(&key.place, None), key.id);
    read_code(transport, &found, &key.place, |s| {
        let reply = s.client.get_json(&url, "read builds", BUILD)?;
        Ok(list(&reply, "value")
            .iter()
            .filter_map(|b| {
                let id = number(b, "/id")?;
                Some(BuildInfo {
                    id,
                    name: text(b, "/definition/name"),
                    number: text(b, "/buildNumber"),
                    status: text(b, "/status"),
                    result: text(b, "/result"),
                    finished: text(b, "/finishTime"),
                    url: format!("{}/_build/results?buildId={id}", base(&key.place, None)),
                })
            })
            .collect())
    })
}
