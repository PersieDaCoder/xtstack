//! One pull request of GitHub: its conversation, commits, checks and merge rules.
//!
//! GitHub has no numbered pushes. Each commit counts as one, and a force push adds 1000, so that new
//! commits are seen also when their number stays the same.

use serde_json::{Value, json};

use crate::accounts::credentials::Import;
use crate::ado_http::client::{AdoError, ErrorKind, Transport};
use crate::ado_http::read_helpers::{list, number, text};
use crate::connectors::github_client::{Hub, first, fold, login_of, person, readers, wait, whole};
use crate::connectors::github_items::{CLOSED, DUPLICATE, ISSUE, NOT_PLANNED, OPEN, keep};
use crate::connectors::github_pulls::{COMMITS, Extra, With, commits, contribute, fields, pull};
use crate::connectors::provider::pull_page;
use crate::dates::millis;
use crate::model::{
    Check, CheckState, ItemRef, Iteration, MergeStrategy, Person, PrComment, PrConflicts, PrKey, PrOverview, PrThread, PullRequest, Side,
    ThreadStatus,
};
use crate::pull_requests::read_pr_lists::keep_later;

/// The conversation of a pull request stands outside the files, and GitHub cannot resolve it. It shows
/// as one closed thread with this number.
pub(crate) const CONVERSATION: u32 = 1;

const FORCED: u32 = 1000;
const THREAD_PAGES: usize = 5;

const TALK: &str = "comments(last:100){nodes{fullDatabaseId body createdAt author{login}}} \
reviews(last:100){nodes{fullDatabaseId body state submittedAt author{login}}}";

const THREAD: &str = "pageInfo{hasNextPage endCursor} nodes{id isResolved isOutdated path line startLine diffSide \
comments(first:100){nodes{fullDatabaseId body createdAt state author{login} path}}}";

/// Where a thread is on the server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Root {
    pub(crate) thread: u32,
    /// The number of the first comment, for a reply.
    pub(crate) comment: u64,
    /// The name in GraphQL, to resolve it.
    pub(crate) node: String,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Talk {
    pub(crate) threads: Vec<PrThread>,
    pub(crate) roots: Vec<Root>,
    pub(crate) my_last: Option<String>,
}

impl Talk {
    pub(crate) fn open(&self) -> u32 {
        self.threads.iter().filter(|t| t.is_open()).count() as u32
    }

    pub(crate) fn latest(&self) -> String {
        let mut latest = String::new();
        self.threads.iter().flat_map(|t| &t.comments).for_each(|c| keep_later(&mut latest, &c.when));
        latest
    }
}

fn comment(hub: &Hub, value: &Value, when: &str, parent: u32) -> PrComment {
    let author = login_of(value.get("author"));
    PrComment {
        id: fold(whole(value, "/fullDatabaseId").unwrap_or_default()),
        parent,
        mine: hub.is_me(&author),
        author: person(&author),
        body: text(value, "/body"),
        when: text(value, when),
    }
}

fn thread(hub: &Hub, value: &Value) -> Option<(PrThread, Root)> {
    // Your review that is not sent yet is only on github.com.
    let sent: Vec<&Value> = value.pointer("/comments/nodes")?.as_array()?.iter().filter(|c| text(c, "/state") != "PENDING").collect();
    let comment_id = whole(sent.first()?, "/fullDatabaseId")?;
    let id = fold(comment_id);
    let comments: Vec<PrComment> =
        sent.iter().enumerate().map(|(at, c)| comment(hub, c, "/createdAt", if at == 0 { 0 } else { id })).collect();
    // The line of an old version says nothing about the new one.
    let line = number(value, "/line").filter(|_| value.get("isOutdated").and_then(Value::as_bool) != Some(true));
    let resolved = value.get("isResolved").and_then(Value::as_bool).unwrap_or_default();
    let thread = PrThread {
        id,
        path: Some(text(value, "/path")).filter(|p| !p.is_empty()),
        side: if text(value, "/diffSide") == "LEFT" { Side::Old } else { Side::New },
        first: line.and_then(|line| number(value, "/startLine").or(Some(line))),
        last: line,
        status: if resolved { ThreadStatus::Fixed } else { ThreadStatus::Active },
        updated: comments.last().map(|c| c.when.clone()).unwrap_or_default(),
        comments,
    };
    Some((thread, Root { thread: id, comment: comment_id, node: text(value, "/id") }))
}

/// All comments and review threads, and when you last said something.
pub(crate) fn talk_of(hub: &Hub, id: u32) -> Result<Talk, AdoError> {
    let mut talk = Talk::default();
    let mut general: Vec<PrComment> = Vec::new();
    let mut acted = String::new();
    let mut after = Value::Null;
    for page in 0..THREAD_PAGES {
        let rest = if page == 0 { TALK } else { "" };
        let query = format!(
            "query($owner:String!,$name:String!,$number:Int!,$after:String){{repository(owner:$owner,name:$name){{\
             pullRequest(number:$number){{reviewThreads(first:100,after:$after){{{THREAD}}} {rest}}}}}}}"
        );
        let (data, said) = hub.graph(&query, json!({"number": id, "after": after}), "read pull request threads")?;
        let Some(pull) = data.pointer("/repository/pullRequest").filter(|p| p.is_object()) else {
            return Err(lost(hub, "read pull request threads", &said));
        };
        let nodes = |path: &str| pull.pointer(path).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
        for (thread, root) in nodes("/reviewThreads/nodes").iter().filter_map(|t| thread(hub, t)) {
            talk.threads.push(thread);
            talk.roots.push(root);
        }
        general.extend(nodes("/comments/nodes").iter().map(|c| comment(hub, c, "/createdAt", 0)));
        for review in nodes("/reviews/nodes").iter().filter(|r| text(r, "/state") != "PENDING") {
            let said = comment(hub, review, "/submittedAt", 0);
            if said.mine {
                keep_later(&mut acted, &said.when);
            }
            general.extend(Some(said).filter(|c| !c.body.trim().is_empty()));
        }
        if pull.pointer("/reviewThreads/pageInfo/hasNextPage").and_then(Value::as_bool) != Some(true) {
            break;
        }
        after = pull.pointer("/reviewThreads/pageInfo/endCursor").cloned().unwrap_or_default();
    }
    general.sort_by_key(|c| millis(&c.when));
    if let Some(start) = general.first().map(|c| c.when.clone()) {
        talk.threads.insert(
            0,
            PrThread {
                id: CONVERSATION,
                path: None,
                side: Side::New,
                first: None,
                last: None,
                status: ThreadStatus::Closed,
                // A later time would say that somebody closed it after your comment.
                updated: start,
                comments: general,
            },
        );
    }
    talk.threads.iter().flat_map(|t| &t.comments).filter(|c| c.mine).for_each(|c| keep_later(&mut acted, &c.when));
    talk.my_last = Some(acted).filter(|when| !when.is_empty());
    Ok(talk)
}

pub(crate) fn lost(hub: &Hub, operation: &'static str, said: &[String]) -> AdoError {
    let why =
        if said.is_empty() { "there is no pull request with this number".to_owned() } else { format!("GitHub says: {}", said.join(". ")) };
    hub.client.error(ErrorKind::NotFound, operation, why)
}

pub(crate) fn iterations(node: &Value) -> Vec<Iteration> {
    let all = commits(node);
    let total = number(node, "/commits/totalCount").unwrap_or_default().max(all.len() as u32);
    let forced = number(node, "/timelineItems/filteredCount").unwrap_or_default();
    let start = forced * FORCED + total - all.len() as u32;
    let row = |(at, commit): (usize, &crate::model::CommitInfo)| Iteration {
        id: start + at as u32 + 1,
        author: person(&commit.author),
        when: commit.when.clone(),
        commit: commit.sha.clone(),
    };
    all.iter().enumerate().map(row).collect()
}

/// A pull request as it is now, for the page and before each write.
pub(crate) struct Now {
    pub(crate) pr: PullRequest,
    pub(crate) extra: Extra,
    pub(crate) pushes: Vec<Iteration>,
    /// The pull request in GraphQL.
    pub(crate) node: Value,
    /// The repository in GraphQL.
    pub(crate) repo: Value,
}

impl Now {
    pub(crate) fn latest(&self) -> u32 {
        self.pushes.last().map(|p| p.id).unwrap_or_default()
    }

    /// Line ends as the app has them.
    pub(crate) fn body(&self) -> String {
        text(&self.node, "/body").replace("\r\n", "\n")
    }

    pub(crate) fn strategies(&self) -> Vec<MergeStrategy> {
        [
            ("mergeCommitAllowed", MergeStrategy::NoFastForward),
            ("squashMergeAllowed", MergeStrategy::Squash),
            ("rebaseMergeAllowed", MergeStrategy::Rebase),
        ]
        .into_iter()
        .filter(|(name, _)| self.repo.get(name).and_then(Value::as_bool) == Some(true))
        .map(|(_, strategy)| strategy)
        .collect()
    }

    pub(crate) fn merge(&self) -> String {
        match text(&self.node, "/mergeable").as_str() {
            "CONFLICTING" => "conflicts",
            "MERGEABLE" => "succeeded",
            // GitHub is still working on it.
            _ => "",
        }
        .to_owned()
    }
}

pub(crate) fn now_of(hub: &Hub, id: u32) -> Result<Now, AdoError> {
    const RULES: &str = "databaseId mergeCommitAllowed squashMergeAllowed rebaseMergeAllowed deleteBranchOnMerge nameWithOwner \
                         defaultBranchRef{name}";
    const MORE: &str = "id body baseRefOid reviewDecision mergeStateStatus headRepository{nameWithOwner} \
                        timelineItems(itemTypes:[HEAD_REF_FORCE_PUSHED_EVENT],first:1){filteredCount} \
                        closingIssuesReferences(first:50){nodes{number title state stateReason issueType{name} \
                        repository{name nameWithOwner} assignees(first:1){nodes{login}}}}";
    let query = format!(
        "query($owner:String!,$name:String!,$number:Int!){{repository(owner:$owner,name:$name){{{RULES} \
         pullRequest(number:$number){{{} {MORE}{COMMITS}}}}}}}",
        fields(With::default())
    );
    let (mut data, said) = hub.graph(&query, json!({"number": id}), "read pull request")?;
    let mut repo = data["repository"].take();
    let node = repo["pullRequest"].take();
    let Some((pr, mut extra)) = pull(hub, &node) else { return Err(lost(hub, "read pull request", &said)) };
    extra.repo_id = whole(&repo, "/databaseId").map(|id| id.to_string()).unwrap_or_default();
    Ok(Now { pushes: iterations(&node), pr, extra, node, repo })
}

fn check(value: &Value) -> Option<Check> {
    let run = text(value, "/__typename") == "CheckRun";
    let state = if run {
        match (text(value, "/status").as_str(), text(value, "/conclusion").as_str()) {
            ("COMPLETED", "SUCCESS") => CheckState::Approved,
            ("COMPLETED", "NEUTRAL" | "SKIPPED") => CheckState::NotApplicable,
            ("COMPLETED", "CANCELLED" | "STALE" | "STARTUP_FAILURE") => CheckState::Broken,
            ("COMPLETED", _) => CheckState::Rejected,
            ("IN_PROGRESS", _) => CheckState::Running,
            _ => CheckState::Queued,
        }
    } else {
        match text(value, "/state").as_str() {
            "SUCCESS" => CheckState::Approved,
            "FAILURE" => CheckState::Rejected,
            "ERROR" => CheckState::Broken,
            _ => CheckState::Queued,
        }
    };
    let name = text(value, if run { "/name" } else { "/context" });
    let group = text(value, "/checkSuite/workflowRun/workflow/name");
    let url = text(value, if run { "/detailsUrl" } else { "/targetUrl" });
    (!name.is_empty()).then(|| Check {
        // The same for each run of a check, so that a second failure is no news.
        id: format!("{group}/{name}"),
        name: if group.is_empty() { name.clone() } else { format!("{group} / {name}") },
        state,
        blocking: value.get("isRequired").and_then(Value::as_bool).unwrap_or_default(),
        build: Some(url.split('/').filter_map(|part| part.parse::<u64>().ok()).next_back().map(fold).unwrap_or_default()),
        url: Some(url).filter(|u| u.starts_with("https://")),
    })
}

/// The checks of the last commit, and the review that the branch rules ask for.
pub(crate) fn checks_of(hub: &Hub, id: u32) -> Result<(Vec<Check>, Vec<String>), AdoError> {
    const QUERY: &str = "query($owner:String!,$name:String!,$number:Int!){repository(owner:$owner,name:$name){\
        pullRequest(number:$number){reviewDecision mergeStateStatus commits(last:1){nodes{commit{statusCheckRollup{\
        contexts(first:100){nodes{__typename \
        ... on CheckRun{name status conclusion detailsUrl isRequired(pullRequestNumber:$number) \
        checkSuite{workflowRun{workflow{name}}}} \
        ... on StatusContext{context state targetUrl isRequired(pullRequestNumber:$number)}}}}}}}}}}";
    let (data, said) = hub.graph(QUERY, json!({"number": id}), "read checks")?;
    let Some(pull) = data.pointer("/repository/pullRequest").filter(|p| p.is_object()) else { return Err(lost(hub, "read checks", &said)) };
    let rows = pull.pointer("/commits/nodes/0/commit/statusCheckRollup/contexts/nodes").and_then(Value::as_array);
    let mut checks: Vec<Check> = Vec::new();
    for check in rows.into_iter().flatten().filter_map(check) {
        match checks.iter_mut().find(|c| c.id == check.id) {
            // A later run of the same check.
            Some(old) => *old = check,
            None => checks.push(check),
        }
    }
    let decision = text(pull, "/reviewDecision");
    if !decision.is_empty() {
        checks.push(Check {
            id: "review".into(),
            name: "Approving review".into(),
            state: if decision == "APPROVED" { CheckState::Approved } else { CheckState::Queued },
            blocking: decision == "REVIEW_REQUIRED" || text(pull, "/mergeStateStatus") == "BLOCKED",
            build: None,
            url: None,
        });
    }
    let notes = said.into_iter().map(|line| format!("GitHub does not show all checks to this token: {line}")).collect();
    Ok((checks, notes))
}

/// The issues that a merge closes.
fn linked(hub: &Hub, node: &Value) -> Vec<ItemRef> {
    let rows = node.pointer("/closingIssuesReferences/nodes").and_then(Value::as_array);
    rows.into_iter()
        .flatten()
        .filter_map(|issue| {
            let place = text(issue, "/repository/nameWithOwner");
            let org = format!("github:{place}");
            let same = org.eq_ignore_ascii_case(&hub.connection.org) || place.is_empty();
            let kind = text(issue, "/issueType/name");
            Some(ItemRef {
                org: if same { hub.connection.org.clone() } else { org },
                project: if same { hub.connection.project.clone() } else { text(issue, "/repository/name") },
                account: hub.login.clone(),
                id: number(issue, "/number")?,
                kind: if kind.is_empty() { ISSUE.to_owned() } else { kind },
                title: text(issue, "/title"),
                state: match (text(issue, "/state").as_str(), text(issue, "/stateReason").as_str()) {
                    ("CLOSED", "NOT_PLANNED") => NOT_PLANNED,
                    ("CLOSED", "DUPLICATE") => DUPLICATE,
                    ("CLOSED", _) => CLOSED,
                    _ => OPEN,
                }
                .to_owned(),
                assigned_to: text(issue, "/assignees/nodes/0/login"),
                remaining: None,
            })
        })
        .collect()
}

/// The names of the teams that were asked. REST shows them to every token.
fn teams(hub: &Hub, id: u32) -> Result<Vec<Person>, AdoError> {
    let reply = hub.client.get(&hub.at(&format!("/pulls/{id}/requested_reviewers")), "read requested teams")?;
    Ok(list(&reply, "teams").iter().map(|t| Person { id: text(t, "/slug"), name: text(t, "/name"), unique: String::new() }).collect())
}

pub(crate) fn load_overview(web: &dyn Transport, found: &Import, key: &PrKey) -> Result<PrOverview, String> {
    let hubs = readers(web, found, &key.place)?;
    let (now, hub) = first(&hubs, |hub| now_of(hub, key.id))?;
    let (talk, checks) = std::thread::scope(|scope| {
        let talk = scope.spawn(|| talk_of(hub, key.id));
        let checks = checks_of(hub, key.id);
        (wait(talk), checks)
    });
    let mut notes = Vec::new();
    let mut pr = now.pr.clone();
    pr.threads_loaded = talk.is_ok();
    let talk = keep(talk, &mut notes);
    let (checks, hidden) = keep(checks, &mut notes);
    notes.extend(hidden);
    pr.open_threads = talk.open();
    let commits = commits(&now.node);
    contribute(&mut pr, &commits);
    let mut reviewers = now.extra.reviewers.clone();
    if reviewers.iter().any(|r| r.person.id == "team") {
        let names = keep(teams(hub, key.id), &mut notes);
        for (row, team) in reviewers.iter_mut().filter(|r| r.person.id == "team").zip(names) {
            row.person = team;
        }
    }
    if pr.conflicts {
        notes.push("GitHub does not say which files are in conflict.".to_owned());
    }
    if !hub.is_me(&key.place.account) && !key.place.account.is_empty() {
        notes.push(format!("read with {}; {} could not read it", hub.login, key.place.account));
    }
    let last = talk.my_last.as_deref().and_then(millis);
    let before = |p: &&Iteration| last.is_some() && millis(&p.when) <= last;
    Ok(PrOverview {
        status: pr.status,
        description: now.body(),
        creator: person(&now.extra.creator),
        url: pull_page(&pr.org, &pr.project, &pr.repo, pr.id),
        repo_id: now.extra.repo_id.clone(),
        project_id: now.extra.repo_id.clone(),
        head: now.extra.head.clone(),
        merge: now.merge(),
        auto_complete: now.extra.auto.clone(),
        reviewers,
        checks,
        commits,
        items: linked(hub, &now.node),
        strategies: now.strategies(),
        conflicts: PrConflicts::default(),
        reviewed: now.pushes.iter().filter(before).map(|p| p.id).max(),
        iterations: now.pushes,
        threads: talk.threads,
        my_last: talk.my_last,
        reader: hub.login.clone(),
        notes,
        pr,
    })
}
