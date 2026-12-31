//! The lists of pull requests, with votes, conflicts and open threads, for one GraphQL request.

use std::collections::HashSet;

use serde_json::{Value, json};

use crate::accounts::credentials::Import;
use crate::ado_http::client::{AdoError, Transport};
use crate::ado_http::read_helpers::{number, par_map, text};
use crate::connectors::github_client::{Hub, first, login_of, person, readers, whole};
use crate::model::{CommitInfo, Person, PrKey, PrStatus, PullRequest, Reviewer, Vote, main_contributor};
use crate::pull_requests::read_pr::ContributorReply;

/// GraphQL gives at most 100, and each pull request has lists of its own.
pub(crate) const PAGE: usize = 50;

/// The parts of a pull request that every list needs. A team has a name only for tokens with `read:org`,
/// so only its type is asked for.
const PULL: &str = "number title isDraft state createdAt updatedAt closedAt headRefName baseRefName headRefOid mergeable \
author{login} autoMergeRequest{enabledBy{login}} \
reviewRequests(first:30){nodes{requestedReviewer{__typename ... on User{login} ... on Bot{login} ... on Mannequin{login}}}} \
latestOpinionatedReviews(first:30){nodes{author{login} state submittedAt}}";

const THREADS: &str = " reviewThreads(first:100){nodes{isResolved}}";

pub(crate) const COMMITS: &str =
    " commits(last:100){totalCount nodes{commit{oid message committedDate authoredDate author{name email user{login}}}}}";

/// What a list knows of a pull request beside the common fields.
#[derive(Clone, Debug, Default)]
pub(crate) struct Extra {
    pub(crate) head: String,
    pub(crate) creator: String,
    pub(crate) reviewers: Vec<Reviewer>,
    pub(crate) auto: Option<Person>,
    pub(crate) closed: Option<String>,
    pub(crate) commits: Option<Vec<CommitInfo>>,
    /// You wrote a review, also when it was only a comment.
    pub(crate) reviewed: bool,
    pub(crate) repo_id: String,
}

/// What to read with the lists.
#[derive(Clone, Copy, Default)]
pub(crate) struct With {
    pub(crate) threads: bool,
    pub(crate) commits: bool,
}

pub(crate) fn fields(with: With) -> String {
    format!("{PULL}{}{}", if with.threads { THREADS } else { "" }, if with.commits { COMMITS } else { "" })
}

pub(crate) fn status(node: &Value) -> PrStatus {
    match text(node, "/state").as_str() {
        "MERGED" => PrStatus::Completed,
        "CLOSED" => PrStatus::Abandoned,
        _ => PrStatus::Active,
    }
}

pub(crate) fn vote(state: &str) -> Vote {
    match state {
        "APPROVED" => Vote::Approved,
        "CHANGES_REQUESTED" => Vote::Waiting,
        _ => Vote::NoVote,
    }
}

/// Who was asked for a review, and who gave one. Somebody who is asked again has no vote any more.
fn reviewers(hub: &Hub, node: &Value) -> Vec<Reviewer> {
    let nodes = |path: &str| node.pointer(path).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    let mut out: Vec<Reviewer> = Vec::new();
    for request in nodes("/reviewRequests/nodes") {
        let Some(asked) = request.get("requestedReviewer").filter(|r| r.is_object()) else { continue };
        let login = text(asked, "/login");
        let person =
            if login.is_empty() { Person { id: "team".into(), name: "A team".into(), unique: String::new() } } else { person(&login) };
        out.push(Reviewer { me: hub.is_me(&person.id), person, vote: Vote::NoVote, required: true, declined: false });
    }
    for review in nodes("/latestOpinionatedReviews/nodes") {
        let login = login_of(review.get("author"));
        if !out.iter().any(|r| r.person.id.eq_ignore_ascii_case(&login)) {
            let vote = vote(&text(review, "/state"));
            out.push(Reviewer { me: hub.is_me(&login), person: person(&login), vote, required: false, declined: false });
        }
    }
    out
}

pub(crate) fn commits(node: &Value) -> Vec<CommitInfo> {
    let rows = node.pointer("/commits/nodes").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    rows.iter()
        .filter_map(|row| row.get("commit"))
        .map(|c| {
            let login = text(c, "/author/user/login");
            CommitInfo {
                sha: text(c, "/oid"),
                author: if login.is_empty() { text(c, "/author/name") } else { login },
                email: text(c, "/author/email").to_lowercase(),
                message: text(c, "/message"),
                when: text(c, "/committedDate"),
            }
        })
        .collect()
}

pub(crate) fn pull(hub: &Hub, node: &Value) -> Option<(PullRequest, Extra)> {
    let id = number(node, "/number")?;
    let reviewers = reviewers(hub, node);
    let me = reviewers.iter().find(|r| r.me);
    let threads = node.pointer("/reviewThreads/nodes").and_then(Value::as_array);
    let creator = login_of(node.get("author"));
    let open = |t: &&Value| t.get("isResolved").and_then(Value::as_bool) == Some(false);
    let mut pr = PullRequest {
        org: hub.connection.org.clone(),
        project: hub.connection.project.clone(),
        repo: hub.connection.project.clone(),
        account: hub.login.clone(),
        id,
        title: text(node, "/title"),
        author: creator.clone(),
        source_branch: text(node, "/headRefName"),
        target_branch: text(node, "/baseRefName"),
        created: text(node, "/createdAt"),
        updated: text(node, "/updatedAt"),
        status: status(node),
        draft: node.get("isDraft").and_then(Value::as_bool).unwrap_or_default(),
        auto_complete: node.get("autoMergeRequest").is_some_and(Value::is_object),
        my_vote: me.map(|r| r.vote),
        required: me.is_some_and(|r| r.required),
        conflicts: text(node, "/mergeable") == "CONFLICTING",
        open_threads: threads.into_iter().flatten().filter(open).count() as u32,
        threads_loaded: threads.is_some(),
        main_contributor: String::new(),
        main_contributor_commits: 0,
        contributors_loaded: false,
    };
    let commits = node.get("commits").is_some_and(Value::is_object).then(|| commits(node));
    if let Some(commits) = &commits {
        contribute(&mut pr, commits);
    }
    let auto = node.pointer("/autoMergeRequest/enabledBy").filter(|_| pr.auto_complete).map(|by| person(&login_of(Some(by))));
    let extra = Extra {
        head: text(node, "/headRefOid"),
        reviewed: me.is_some_and(|r| r.vote != Vote::NoVote),
        reviewers,
        auto,
        closed: node.get("closedAt").and_then(Value::as_str).map(str::to_owned),
        commits,
        creator,
        repo_id: String::new(),
    };
    Some((pr, extra))
}

pub(crate) fn contribute(pr: &mut PullRequest, commits: &[CommitInfo]) {
    pr.contributors_loaded = true;
    if let Some((name, count)) = main_contributor(commits) {
        (pr.main_contributor, pr.main_contributor_commits) = (name, count);
    }
}

/// One search among the pull requests of the repository.
#[derive(Clone, Debug)]
pub(crate) struct Search {
    words: String,
    /// All that it finds waits for your review, also when a team was asked.
    asks_me: bool,
    reviewed: bool,
}

/// Your open pull requests: you made them, they are assigned to you, or your review is asked for or given.
pub(crate) fn my_open(hub: &Hub) -> Vec<Search> {
    let me = &hub.login;
    let search = |words: String| Search { words, asks_me: false, reviewed: false };
    vec![
        Search { asks_me: true, ..search(format!("is:open review-requested:{me}")) },
        search(format!("is:open author:{me}")),
        Search { reviewed: true, ..search(format!("is:open reviewed-by:{me}")) },
        search(format!("is:open assignee:{me}")),
    ]
}

/// What ended: merged only, or everything. `since` is a time in ISO, or empty.
pub(crate) fn my_done(hub: &Hub, merged: bool, since: &str) -> Vec<Search> {
    let state = if merged { "is:merged" } else { "is:closed" };
    let since = since.get(..10).map(|day| format!(" closed:>={day}")).unwrap_or_default();
    ["author", "reviewed-by"]
        .into_iter()
        .map(|role| Search { words: format!("{state}{since} {role}:{}", hub.login), asks_me: false, reviewed: role != "author" })
        .collect()
}

/// Each pull request once, in the order of the searches.
pub(crate) fn find(hub: &Hub, searches: &[Search], with: With, operation: &'static str) -> Result<Vec<(PullRequest, Extra)>, AdoError> {
    let (owner, name) = hub.names();
    let mut variables = json!({});
    let (mut heads, mut parts) = (String::new(), String::new());
    for (at, search) in searches.iter().enumerate() {
        variables[format!("q{at}")] = json!(format!("repo:{owner}/{name} is:pr {} sort:updated-desc", search.words));
        heads.push_str(&format!(",$q{at}:String!"));
        parts.push_str(&format!(" s{at}:search(type:ISSUE,query:$q{at},first:{PAGE}){{nodes{{...Pull}}}}"));
    }
    let query = format!(
        "query($owner:String!,$name:String!{heads}){{repository(owner:$owner,name:$name){{databaseId}}{parts}}} \
         fragment Pull on PullRequest{{{}}}",
        fields(with)
    );
    let (data, _) = hub.graph(&query, variables, operation)?;
    let repo_id = whole(&data, "/repository/databaseId").map(|id| id.to_string()).unwrap_or_default();
    let mut seen = HashSet::new();
    let mut out: Vec<(PullRequest, Extra)> = Vec::new();
    for (at, search) in searches.iter().enumerate() {
        let nodes = data.pointer(&format!("/s{at}/nodes")).and_then(Value::as_array);
        for (mut pr, mut extra) in nodes.into_iter().flatten().filter_map(|node| pull(hub, node)) {
            if !seen.insert(pr.id) {
                if let Some(old) = out.iter_mut().find(|o| o.0.id == pr.id) {
                    old.1.reviewed |= search.reviewed;
                }
                continue;
            }
            if search.asks_me && !extra.reviewers.iter().any(|r| r.me) {
                // Only a team of yours was asked.
                extra.reviewers.push(Reviewer {
                    person: person(&hub.login),
                    vote: Vote::NoVote,
                    required: true,
                    declined: false,
                    me: true,
                });
                (pr.my_vote, pr.required) = (Some(Vote::NoVote), true);
            }
            extra.reviewed |= search.reviewed;
            extra.repo_id.clone_from(&repo_id);
            out.push((pr, extra));
        }
    }
    Ok(out)
}

/// Pull requests by their numbers. One that is not there is left out.
pub(crate) fn by_number(hub: &Hub, ids: &[u32]) -> Result<Vec<(PullRequest, Extra)>, AdoError> {
    let with = With { threads: true, commits: true };
    let (data, _) = numbered(hub, ids, &fields(with), "read pull requests")?;
    let repo_id = whole(&data, "/databaseId").map(|id| id.to_string()).unwrap_or_default();
    let nodes = ids.iter().filter_map(|id| pull(hub, data.get(format!("p{id}"))?));
    Ok(nodes.map(|(pr, extra)| (pr, Extra { repo_id: repo_id.clone(), ..extra })).collect())
}

/// The same fields of some pull requests, under the names `p1`, `p2` and so on.
fn numbered(hub: &Hub, ids: &[u32], fields: &str, operation: &'static str) -> Result<(Value, Vec<String>), AdoError> {
    let parts: String = ids.iter().map(|id| format!(" p{id}:pullRequest(number:{id}){{{fields}}}")).collect();
    let query = format!("query($owner:String!,$name:String!){{repository(owner:$owner,name:$name){{databaseId{parts}}}}}");
    let (mut data, said) = hub.graph(&query, json!({}), operation)?;
    Ok((data["repository"].take(), said))
}

/// The commits of some pull requests.
pub(crate) fn commit_lists(hub: &Hub, ids: &[u32]) -> Result<Vec<(u32, Vec<CommitInfo>)>, AdoError> {
    let mut out = Vec::new();
    for ids in ids.chunks(PAGE) {
        let (data, _) = numbered(hub, ids, COMMITS, "read pull request commits")?;
        let node = |id: &u32| data.get(format!("p{id}")).filter(|n| n.is_object());
        out.extend(ids.iter().filter_map(|id| Some((*id, commits(node(id)?)))));
    }
    Ok(out)
}

/// One request for all pull requests of a repository.
pub(crate) fn contributors(web: &dyn Transport, found: &Import, keys: &[PrKey]) -> Vec<ContributorReply> {
    let mut orgs: Vec<&PrKey> = Vec::new();
    for key in keys {
        if !orgs.iter().any(|k| k.place.org.eq_ignore_ascii_case(&key.place.org)) {
            orgs.push(key);
        }
    }
    let read = par_map(&orgs, |key| {
        let ids: Vec<u32> = keys.iter().filter(|k| k.place.org.eq_ignore_ascii_case(&key.place.org)).map(|k| k.id).collect();
        let hubs = readers(web, found, &key.place)?;
        let (all, _) = first(&hubs, |hub| commit_lists(hub, &ids))?;
        Ok::<_, String>(all.into_iter().map(|(id, commits)| (id, main_contributor(&commits))).collect::<Vec<_>>())
    });
    keys.iter()
        .map(|key| {
            let at = orgs.iter().position(|k| k.place.org.eq_ignore_ascii_case(&key.place.org)).unwrap_or_default();
            let reply = match &read[at] {
                Ok(all) => {
                    let row = all.iter().find(|row| row.0 == key.id).map(|row| row.1.clone());
                    row.ok_or_else(|| format!("pull request {} was not found", key.id))
                }
                Err(error) => Err(error.clone()),
            };
            (key.clone(), reply)
        })
        .collect()
}
