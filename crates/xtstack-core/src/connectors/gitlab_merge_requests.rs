//! Merge requests of GitLab as pull requests: the lists, the threads, the checks and the overview.

use std::time::Duration;

use serde_json::Value;

use crate::ado_http::client::{AdoError, ErrorKind, segment};
use crate::ado_http::read_helpers::{is_expected, list, number, par_map, text};
use crate::connectors::gitlab_changes::{Version, iterations, versions};
use crate::connectors::gitlab_client::{Desk, person, short};
use crate::connectors::gitlab_issues::{is_system, note_id, work_item};
use crate::connectors::provider::pull_page_of;
use crate::dates::millis;
use crate::model::{
    Branch, BuildInfo, Check, CheckState, Comment, CommitInfo, ItemRef, MergeStrategy, PrComment, PrConflicts, PrKey, PrOverview, PrStatus,
    PrThread, PullRequest, Repo, Reviewer, Side, Thread, ThreadStatus, Vote, main_contributor,
};
use crate::pull_requests::read_pr_lists::keep_later;

const VOTES_KEPT: Duration = Duration::from_secs(10 * 60);
const LISTED: usize = 500;

pub(crate) fn flag(value: &Value, path: &str) -> bool {
    value.pointer(path).and_then(Value::as_bool).unwrap_or_default()
}

const DRAFTS: [&str; 3] = ["draft:", "[draft]", "(draft)"];

/// The title without the word that makes it a draft.
pub(crate) fn bare_title(title: &str) -> &str {
    let mut rest = title.trim();
    while let Some(mark) = DRAFTS.iter().find(|d| rest.get(..d.len()).is_some_and(|start| start.eq_ignore_ascii_case(d))) {
        rest = rest[mark.len()..].trim_start();
    }
    rest
}

pub(crate) fn status(value: &Value) -> PrStatus {
    match text(value, "/state").as_str() {
        "merged" => PrStatus::Completed,
        "closed" => PrStatus::Abandoned,
        _ => PrStatus::Active,
    }
}

/// In the words of Azure DevOps, because the screens compare them.
pub(crate) fn merge_state(value: &Value) -> &'static str {
    let detail = text(value, "/detailed_merge_status");
    if flag(value, "/has_conflicts") || detail == "conflict" {
        return "conflicts";
    }
    if ["checking", "unchecked", "preparing", "approvals_syncing"].contains(&detail.as_str()) { "queued" } else { "succeeded" }
}

fn is_reviewer(desk: &Desk, value: &Value) -> bool {
    list(value, "reviewers").iter().any(|r| desk.is_me(Some(r)))
}

pub(crate) fn is_mine(desk: &Desk, value: &Value) -> bool {
    desk.is_me(value.get("author")) || list(value, "assignees").iter().any(|a| desk.is_me(Some(a)))
}

pub(crate) fn raw_merge_request(desk: &Desk, id: u32) -> Result<Value, AdoError> {
    let value = desk.get(&format!("/merge_requests/{id}"), "read the merge request")?;
    if number(&value, "/iid") != Some(id) {
        return Err(desk.rest.error(ErrorKind::Unexpected, "read the merge request", "the reply has no merge request"));
    }
    Ok(value)
}

/// The merge requests that you wrote, that are assigned to you or that you review. `more` narrows the list.
pub(crate) fn my_merge_requests(desk: &Desk, more: &str) -> Result<Vec<Value>, AdoError> {
    let operation = "list merge requests";
    let all = desk.list(&format!("/merge_requests?scope=all&order_by=updated_at&{more}"), operation)?;
    if all.len() < LISTED {
        return Ok(all.into_iter().filter(|v| is_mine(desk, v) || is_reviewer(desk, v)).collect());
    }
    // One list for everybody is cut in a busy project, so ask for each role.
    let asks = ["author_id", "assignee_id", "reviewer_id"];
    let read =
        par_map(&asks, |role| desk.list(&format!("/merge_requests?scope=all&order_by=updated_at&{role}={}&{more}", desk.me.id), operation));
    let mut out: Vec<Value> = Vec::new();
    for part in read {
        for value in part? {
            if !out.iter().any(|v| number(v, "/iid") == number(&value, "/iid")) {
                out.push(value);
            }
        }
    }
    Ok(out)
}

fn vote_of(state: &str) -> Vote {
    match state {
        "approved" => Vote::Approved,
        "requested_changes" => Vote::Waiting,
        _ => Vote::NoVote,
    }
}

fn review_states(desk: &Desk, id: u32) -> Result<Vec<Value>, AdoError> {
    let reply = desk.get(&format!("/merge_requests/{id}/reviewers"), "read the reviewers")?;
    Ok(reply.as_array().cloned().unwrap_or_default())
}

/// Your vote when you are a reviewer. It is read again only when the merge request changed.
pub(crate) fn my_vote(desk: &Desk, value: &Value) -> Option<Vote> {
    let id = number(value, "/iid").filter(|_| is_reviewer(desk, value))?;
    if status(value) != PrStatus::Active {
        return Some(Vote::NoVote);
    }
    let (about, stamp) = (id.to_string(), text(value, "/updated_at"));
    let kept = desk.rest.recall::<(String, Vote)>("gitlab vote", &about);
    if let Some((_, vote)) = kept.filter(|k| k.0 == stamp) {
        return Some(vote);
    }
    let states = review_states(desk, id).ok()?;
    let vote = states.iter().find(|r| desk.is_me(r.get("user"))).map_or(Vote::NoVote, |r| vote_of(&text(r, "/state")));
    desk.rest.remember("gitlab vote", &about, VOTES_KEPT, (stamp, vote));
    Some(vote)
}

/// After a vote of this app, the next list reads the vote again.
pub(crate) fn forget_vote(desk: &Desk, id: u32) {
    desk.rest.remember("gitlab vote", &id.to_string(), Duration::ZERO, (String::new(), Vote::NoVote));
}

pub(crate) fn pull_request(desk: &Desk, value: &Value, my_vote: Option<Vote>) -> Option<PullRequest> {
    Some(PullRequest {
        org: desk.org().to_owned(),
        project: desk.project().to_owned(),
        repo: desk.project().to_owned(),
        account: desk.me.username.clone(),
        id: number(value, "/iid")?,
        title: bare_title(&text(value, "/title")).to_owned(),
        author: text(value, "/author/name"),
        source_branch: text(value, "/source_branch"),
        target_branch: text(value, "/target_branch"),
        created: text(value, "/created_at"),
        updated: text(value, "/updated_at"),
        status: status(value),
        draft: flag(value, "/draft") || flag(value, "/work_in_progress"),
        auto_complete: flag(value, "/merge_when_pipeline_succeeds") && status(value) == PrStatus::Active,
        my_vote,
        // Approval rules count approvals. They do not ask for one person.
        required: false,
        conflicts: merge_state(value) == "conflicts",
        open_threads: 0,
        threads_loaded: false,
        main_contributor: String::new(),
        main_contributor_commits: 0,
        contributors_loaded: false,
    })
}

/// Markdown names an uploaded file without the project. The app needs the whole address, and the server the short one.
pub(crate) fn with_addresses(desk: &Desk, markdown: &str) -> String {
    markdown.replace("](/uploads/", &format!("]({}/uploads/", desk.page()))
}

pub(crate) fn without_addresses(desk: &Desk, markdown: &str) -> String {
    markdown.replace(&format!("]({}/uploads/", desk.page()), "](/uploads/")
}

pub(crate) fn raw_discussions(desk: &Desk, id: u32) -> Result<Vec<Value>, AdoError> {
    desk.list(&format!("/merge_requests/{id}/discussions"), "read the threads")
}

/// The number of a thread is the number of its first comment, because the name of a GitLab thread is a long text.
pub(crate) fn thread_id(discussion: &Value) -> Option<u32> {
    list(discussion, "notes").first().map(|n| short(note_id(n)))
}

fn line_of(place: &Value) -> (Side, Option<u32>) {
    match (number(place, "/new_line"), number(place, "/old_line")) {
        (Some(line), _) => (Side::New, Some(line)),
        (None, Some(line)) => (Side::Old, Some(line)),
        (None, None) => (Side::New, None),
    }
}

pub(crate) fn pr_thread(desk: &Desk, discussion: &Value) -> Option<PrThread> {
    let said: Vec<&Value> = list(discussion, "notes").iter().filter(|n| !is_system(n)).collect();
    let id = short(note_id(said.first()?));
    let place = said[0].get("position").filter(|p| p.is_object());
    let (side, last) = place.map_or((Side::New, None), line_of);
    let first = place.and_then(|p| p.pointer("/line_range/start")).filter(|_| last.is_some()).and_then(|start| {
        // The two ends can be on different sides. Then only the last line is sure.
        number(start, if side == Side::New { "/new_line" } else { "/old_line" }).filter(|n| Some(*n) <= last)
    });
    let can_close: Vec<&&Value> = said.iter().filter(|n| flag(n, "/resolvable")).collect();
    let status = if can_close.is_empty() || flag(discussion, "/individual_note") && !flag(said[0], "/resolvable") {
        // A comment without a thread asks for nothing.
        ThreadStatus::Closed
    } else if can_close.iter().all(|n| flag(n, "/resolved")) {
        ThreadStatus::Fixed
    } else {
        ThreadStatus::Active
    };
    let mut updated = String::new();
    for note in &said {
        keep_later(&mut updated, &text(note, "/updated_at"));
        keep_later(&mut updated, &text(note, "/resolved_at"));
    }
    let comments = said.iter().map(|n| PrComment {
        id: short(note_id(n)),
        parent: if short(note_id(n)) == id { 0 } else { id },
        author: n.get("author").map(person).unwrap_or_default(),
        body: with_addresses(desk, &text(n, "/body")),
        when: text(n, "/created_at"),
        mine: desk.is_me(n.get("author")),
    });
    let path = place.map(|p| text(p, if side == Side::New { "/new_path" } else { "/old_path" })).filter(|p| !p.is_empty());
    Some(PrThread { id, path, side, first: first.or(last), last, status, updated, comments: comments.collect() })
}

pub(crate) fn threads(desk: &Desk, id: u32) -> Result<Vec<PrThread>, AdoError> {
    Ok(raw_discussions(desk, id)?.iter().filter_map(|d| pr_thread(desk, d)).collect())
}

pub(crate) fn open_count(threads: &[PrThread]) -> u32 {
    threads.iter().filter(|t| t.is_open()).count() as u32
}

/// The time of the newest comment.
pub(crate) fn last_said(threads: &[PrThread]) -> String {
    let mut latest = String::new();
    threads.iter().for_each(|t| keep_later(&mut latest, &t.updated));
    latest
}

pub(crate) fn my_last(threads: &[PrThread]) -> Option<String> {
    let mine = threads.iter().flat_map(|t| &t.comments).filter(|c| c.mine);
    mine.max_by_key(|c| millis(&c.when)).map(|c| c.when.clone())
}

pub(crate) fn plain_thread(thread: PrThread) -> Thread {
    Thread {
        id: thread.id,
        path: thread.path,
        side: thread.side,
        line: thread.first,
        status: thread.status,
        comments: thread.comments.into_iter().map(|c| Comment { author: c.author.name, body: c.body, when: c.when }).collect(),
    }
}

pub(crate) fn commits(desk: &Desk, id: u32) -> Result<Vec<CommitInfo>, AdoError> {
    let all = desk.list(&format!("/merge_requests/{id}/commits"), "read the commits")?;
    Ok(all
        .iter()
        .map(|c| CommitInfo {
            sha: text(c, "/id"),
            author: text(c, "/author_name"),
            email: text(c, "/author_email").to_lowercase(),
            message: text(c, "/message"),
            when: text(c, "/authored_date"),
        })
        .collect())
}

pub(crate) fn contributor(desk: &Desk, id: u32) -> Result<Option<(String, u32)>, AdoError> {
    commits(desk, id).map(|all| main_contributor(&all))
}

fn pipeline_state(status: &str) -> CheckState {
    match status {
        "success" => CheckState::Approved,
        "failed" => CheckState::Rejected,
        "canceled" | "canceling" => CheckState::Broken,
        "running" => CheckState::Running,
        "skipped" => CheckState::NotApplicable,
        _ => CheckState::Queued,
    }
}

/// Reasons of GitLab that no other check names.
const REASONS: [(&str, &str); 14] = [
    ("not_approved", "Approvals"),
    ("ci_must_pass", "Pipeline must succeed"),
    ("ci_still_running", "Pipeline is running"),
    ("discussions_not_resolved", "All threads resolved"),
    ("requested_changes", "A reviewer asked for changes"),
    ("need_rebase", "Rebase onto the target branch"),
    ("merge_request_blocked", "Another merge request blocks this one"),
    ("status_checks_must_pass", "External status checks"),
    ("security_policy_violations", "Security policies"),
    ("security_policy_pipeline_check", "Pipelines of the security policies"),
    ("jira_association_missing", "Jira issue in the title or description"),
    ("title_regex", "Pattern of the title"),
    ("locked_paths", "Locked files"),
    ("merge_time", "Date of the merge"),
];

pub(crate) fn approvals(desk: &Desk, id: u32) -> Result<Value, AdoError> {
    desk.get(&format!("/merge_requests/{id}/approvals"), "read the approvals")
}

/// `value` is one merge request, not a row of a list: only that has the pipeline.
pub(crate) fn checks(value: &Value, settings: &Value, approvals: &Value) -> Vec<Check> {
    let mut out = Vec::new();
    let mut add = |id: &str, name: String, state: CheckState, blocking: bool, build: Option<u32>, url: Option<String>| {
        out.push(Check { id: id.to_owned(), name, state, blocking, build, url });
    };
    let must_pass = flag(settings, "/only_allow_merge_if_pipeline_succeeds");
    match value.get("head_pipeline").filter(|p| p.is_object()) {
        Some(pipeline) => {
            let build = pipeline.get("id").and_then(Value::as_u64).map(short);
            let url = Some(text(pipeline, "/web_url")).filter(|u| !u.is_empty());
            add("pipeline", "Pipeline".into(), pipeline_state(&text(pipeline, "/status")), must_pass, build, url);
        }
        None if must_pass => add("pipeline", "Pipeline (none has run)".into(), CheckState::Queued, true, None, None),
        None => {}
    }
    let (needed, left) = (number(approvals, "/approvals_required").unwrap_or_default(), number(approvals, "/approvals_left"));
    if needed > 0 {
        let left = left.unwrap_or_default().min(needed);
        let state = if left == 0 { CheckState::Approved } else { CheckState::Queued };
        add("approvals", format!("Approvals: {} of {needed}", needed - left), state, true, None, None);
    }
    if flag(settings, "/only_allow_merge_if_all_discussions_are_resolved") {
        let done = value.get("blocking_discussions_resolved").and_then(Value::as_bool).unwrap_or(true);
        let state = if done { CheckState::Approved } else { CheckState::Queued };
        add("threads", "All threads resolved".into(), state, true, None, None);
    }
    let detail = text(value, "/detailed_merge_status");
    if let Some((id, name)) = REASONS.iter().find(|r| r.0 == detail) {
        let twin = match *id {
            "not_approved" => "approvals",
            "ci_must_pass" | "ci_still_running" => "pipeline",
            "discussions_not_resolved" => "threads",
            _ => "",
        };
        if !out.iter().any(|c| c.id == twin && c.blocking && !c.passes()) {
            out.push(Check { id: (*id).into(), name: (*name).into(), state: CheckState::Queued, blocking: true, build: None, url: None });
        }
    }
    out
}

pub(crate) fn strategies(settings: &Value) -> Vec<MergeStrategy> {
    let plain = match text(settings, "/merge_method").as_str() {
        "ff" => MergeStrategy::Rebase,
        "rebase_merge" => MergeStrategy::RebaseMerge,
        _ => MergeStrategy::NoFastForward,
    };
    match text(settings, "/squash_option").as_str() {
        "never" => vec![plain],
        "always" => vec![MergeStrategy::Squash],
        "default_on" => vec![MergeStrategy::Squash, plain],
        _ => vec![plain, MergeStrategy::Squash],
    }
}

/// The reviewers, and everybody else who approved.
pub(crate) fn reviewers(desk: &Desk, value: &Value, states: &[Value], approvals: &Value) -> Vec<Reviewer> {
    let approved: Vec<&Value> = list(approvals, "approved_by").iter().filter_map(|a| a.get("user")).collect();
    let id = |v: &Value| v.get("id").and_then(Value::as_u64);
    let row =
        |user: &Value, vote: Vote| Reviewer { person: person(user), vote, required: false, declined: false, me: desk.is_me(Some(user)) };
    let mut out: Vec<Reviewer> = list(value, "reviewers")
        .iter()
        .map(|user| {
            let state = states.iter().find(|s| s.get("user").and_then(id) == id(user)).map(|s| vote_of(&text(s, "/state")));
            let has = approved.iter().any(|a| id(a) == id(user));
            // Before GitLab 17 the state does not say who approved.
            row(user, if has { Vote::Approved } else { state.filter(|v| *v != Vote::Approved).unwrap_or(Vote::NoVote) })
        })
        .collect();
    let known: Vec<String> = out.iter().map(|r| r.person.id.clone()).collect();
    out.extend(approved.into_iter().filter(|a| !known.contains(&person(a).id)).map(|a| row(a, Vote::Approved)));
    out
}

/// The review of one merge request: who, and the approvals. An older server has only a part of it.
pub(crate) fn votes(desk: &Desk, value: &Value) -> (Vec<Reviewer>, Value, Vec<AdoError>) {
    let id = number(value, "/iid").unwrap_or_default();
    let (states, approvals) = std::thread::scope(|scope| {
        let states = scope.spawn(|| if list(value, "reviewers").is_empty() { Ok(Vec::new()) } else { review_states(desk, id) });
        let approvals = approvals(desk, id);
        (states.join().expect("a read ended early"), approvals)
    });
    let mut failed = Vec::new();
    let mut keep = |error: AdoError| {
        if !is_expected(&error) {
            failed.push(error);
        }
    };
    let states = states.map_err(&mut keep).unwrap_or_default();
    let approvals = approvals.map_err(&mut keep).unwrap_or_default();
    (reviewers(desk, value, &states, &approvals), approvals, failed)
}

/// The issues that the merge closes, and those that it only names.
pub(crate) fn linked_issues(desk: &Desk, id: u32) -> Result<(Vec<ItemRef>, Vec<ItemRef>), AdoError> {
    let read =
        par_map(&["closes_issues", "related_issues"], |name| desk.list(&format!("/merge_requests/{id}/{name}"), "read the linked issues"));
    let mut lists = Vec::new();
    for part in read {
        let part = match part {
            Ok(part) => part,
            Err(error) if is_expected(&error) => Vec::new(),
            Err(error) => return Err(error),
        };
        // Issues of an external tracker have no number.
        lists.push(part.iter().filter_map(|v| work_item(desk, v)).map(|i| i.reference()).collect::<Vec<ItemRef>>());
    }
    let related = lists.pop().unwrap_or_default();
    let closes = lists.pop().unwrap_or_default();
    let known = |i: &ItemRef| closes.iter().any(|c| c.id == i.id && c.org == i.org);
    let related = related.into_iter().filter(|i| !known(i)).collect();
    Ok((closes, related))
}

pub(crate) fn overview(desk: &Desk, key: &PrKey) -> Result<PrOverview, AdoError> {
    let value = raw_merge_request(desk, key.id)?;
    let id = key.id;
    let mut notes: Vec<String> = Vec::new();
    let wait = "a read ended early";
    let (settings, threads, (reviewers, approvals, failed), commits, turns, items) = std::thread::scope(|scope| {
        let settings = scope.spawn(|| desk.settings());
        let threads = scope.spawn(|| threads(desk, id));
        let votes = scope.spawn(|| votes(desk, &value));
        let commits = scope.spawn(|| commits(desk, id));
        let turns = scope.spawn(|| versions(desk, id));
        let items = linked_issues(desk, id);
        (
            settings.join().expect(wait),
            threads.join().expect(wait),
            votes.join().expect(wait),
            commits.join().expect(wait),
            turns.join().expect(wait),
            items,
        )
    });
    fn keep<T: Default>(result: Result<T, AdoError>, notes: &mut Vec<String>) -> T {
        result.unwrap_or_else(|error| {
            notes.push(error.to_string());
            T::default()
        })
    }
    notes.extend(failed.iter().map(AdoError::to_string));
    let settings = keep(settings, &mut notes);
    let loaded = threads.is_ok();
    let threads = keep(threads, &mut notes);
    let commits = keep(commits, &mut notes);
    let turns: Vec<Version> = keep(turns, &mut notes);
    let (closes, related) = keep(items, &mut notes);
    let mine = reviewers.iter().find(|r| r.me).map(|r| r.vote);
    let mut pr = pull_request(desk, &value, mine)
        .ok_or_else(|| desk.rest.error(ErrorKind::Unexpected, "read the merge request", "the reply has no merge request"))?;
    (pr.open_threads, pr.threads_loaded) = (open_count(&threads), loaded);
    keep_later(&mut pr.updated, &last_said(&threads));
    if let Some((name, count)) = main_contributor(&commits) {
        (pr.main_contributor, pr.main_contributor_commits, pr.contributors_loaded) = (name, count, true);
    }
    let creator = value.get("author").map(person).unwrap_or_default();
    let last = my_last(&threads);
    let at = last.as_deref().and_then(millis);
    let turns = iterations(&turns, &creator);
    let reviewed = at.and_then(|at| turns.iter().filter(|t| millis(&t.when).is_some_and(|w| w <= at)).map(|t| t.id).max());
    let project = value.get("project_id").and_then(Value::as_u64).map(|id| id.to_string()).unwrap_or_default();
    Ok(PrOverview {
        status: pr.status,
        description: with_addresses(desk, &text(&value, "/description")),
        url: pull_page_of(key),
        repo_id: project.clone(),
        project_id: project,
        head: text(&value, "/sha"),
        merge: merge_state(&value).into(),
        auto_complete: pr.auto_complete.then(|| value.get("merge_user").filter(|u| u.is_object()).map(person).unwrap_or_default()),
        checks: checks(&value, &settings, &approvals),
        reviewers,
        commits,
        iterations: turns,
        items: closes.into_iter().chain(related).collect(),
        strategies: strategies(&settings),
        threads,
        // GitLab says that there are conflicts, but not in which files.
        conflicts: PrConflicts::default(),
        my_last: last,
        reviewed,
        reader: desk.me.username.clone(),
        notes,
        creator,
        pr,
    })
}

pub(crate) fn builds(desk: &Desk, id: u32) -> Result<Vec<BuildInfo>, AdoError> {
    let reply = desk.get(&format!("/merge_requests/{id}/pipelines"), "read the pipelines")?;
    let row = |p: &Value| {
        let state = text(p, "/status");
        let (status, result) = match state.as_str() {
            "success" => ("completed", "succeeded"),
            "failed" => ("completed", "failed"),
            "canceled" => ("completed", "canceled"),
            "skipped" => ("completed", "skipped"),
            "running" | "canceling" => ("inProgress", ""),
            _ => ("notStarted", ""),
        };
        let id = p.get("id").and_then(Value::as_u64)?;
        Some(BuildInfo {
            id: short(id),
            name: "Pipeline".into(),
            number: number(p, "/iid").map_or_else(|| id.to_string(), |n| n.to_string()),
            status: status.into(),
            result: result.into(),
            finished: if status == "completed" { text(p, "/updated_at") } else { String::new() },
            url: text(p, "/web_url"),
        })
    };
    Ok(reply.as_array().into_iter().flatten().filter_map(row).collect())
}

pub(crate) fn repo(desk: &Desk) -> Result<Repo, AdoError> {
    let value = desk.settings()?;
    let id = value.get("id").and_then(Value::as_u64).unwrap_or_default().to_string();
    Ok(Repo { id: id.clone(), name: desk.project().to_owned(), project_id: id, default_branch: text(&value, "/default_branch") })
}

pub(crate) fn branches(desk: &Desk, wanted: &str) -> Result<Vec<Branch>, AdoError> {
    let query = if wanted.trim().is_empty() { String::new() } else { format!("?search={}", segment(wanted.trim())) };
    let all = desk.list(&format!("/repository/branches{query}"), "read the branches")?;
    Ok(all.iter().map(|b| Branch { name: text(b, "/name"), commit: text(b, "/commit/id") }).collect())
}
