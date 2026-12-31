mod support;

use serde_json::{Value, json};
use support::{Fake, bytes, identity, json as ok, status};
use xtstack_core::accounts::credentials::{Connection, Import, Secret, parse};
use xtstack_core::ado_http::client::{ErrorKind, HttpResponse, Method};
use xtstack_core::ado_http::read_helpers::Limits;
use xtstack_core::data::read_snapshot::load_snapshot_with;
use xtstack_core::home::read_home::{HomeAsk, load_home_with};
use xtstack_core::model::{
    Area, CommitInfo, Hours, PrConflict, PrConflicts, PrKey, PrStatus, Project, PullRequest, Side, ThreadStatus, Vote, main_contributor,
};
use xtstack_core::pull_requests::read_pr::{load_contributors_with, load_overview_with};
use xtstack_core::pull_requests::read_pr_files::load_pr_detail_with;

const CREDS: &str = r#"{"tenants":{
    "a-work":{"org":"contoso","project":"Alpha","token":"tok-work"},
    "b-code":{"org":"contoso","project":"Alpha","token":"tok-code"},
    "c-dead":{"org":"fabrikam","project":"Beta","token":"tok-dead"}
}}"#;

fn item(id: u32, title: &str) -> Value {
    json!({"id": id, "rev": 3, "fields": {
        "System.WorkItemType": "Task", "System.Title": title, "System.State": "New",
        "System.TeamProject": "Alpha", "System.IterationPath": "Alpha\\S1",
        "System.ChangedDate": "2026-02-01T00:00:00Z",
        "System.AssignedTo": {"displayName": "Dev Person"},
        "System.Description": "<p>d</p>",
        "Microsoft.VSTS.Scheduling.RemainingWork": 2.6
    }})
}

fn pr(id: u32, creator: &str, reviewers: Value) -> Value {
    json!({
        "pullRequestId": id, "title": format!("PR {id}"),
        "createdBy": {"id": creator, "displayName": "Someone"},
        "sourceRefName": "refs/heads/feature/x", "targetRefName": "refs/heads/develop",
        "creationDate": format!("2026-02-0{}T00:00:00Z", id % 9 + 1), "isDraft": false,
        "autoCompleteSetBy": {"id": "someone"},
        "mergeStatus": "conflicts", "reviewers": reviewers,
        "repository": {"id": "repo-guid", "name": "Web App", "project": {"name": "Alpha"}}
    })
}

fn threads() -> Value {
    json!({"value": [
        {"id": 1, "status": "active", "lastUpdatedDate": "2026-02-09T12:00:00Z",
         "threadContext": {"filePath": "/src/a.ts", "rightFileStart": {"line": 3, "offset": 1}},
         "comments": [{"author": {"displayName": "R"}, "content": "why", "publishedDate": "2026-02-02", "commentType": "text"}]},
        {"id": 2, "status": "fixed",
         "threadContext": {"filePath": "/src/a.ts", "leftFileStart": {"line": 9, "offset": 1}},
         "comments": [{"author": {"displayName": "R"}, "content": "ok", "publishedDate": "2026-02-02", "commentType": "text"}]},
        {"id": 3, "comments": [{"author": {"displayName": "sys"}, "content": "voted", "commentType": "system"}]},
        {"id": 4, "status": "active", "isDeleted": true, "comments": [{"content": "x", "commentType": "text"}]},
        {"id": 5, "status": "pending", "comments": [{"author": {"displayName": "R"}, "content": "general", "commentType": "text"}]}
    ]})
}

fn snapshot_fake() -> Fake {
    let reviewers = json!([{"id": "id-code", "vote": -5, "isRequired": true}]);
    Fake::default()
        .on(Method::Get, "contoso/_apis/connectionData as tok-work", identity("id-work", "work@example.com", "Work"))
        .on(Method::Get, "contoso/_apis/connectionData as tok-code", identity("id-code", "code@example.com", "Code"))
        .on(Method::Get, "fabrikam/_apis/connectionData", status(401))
        .on(Method::Post, "_apis/wit/wiql", ok(json!({"workItems": [{"id": 7}, {"id": 8}]})))
        .on(Method::Post, "_apis/wit/workitemsbatch", ok(json!({"value": [item(7, "seven"), item(8, "eight"), null]})))
        .on(Method::Get, "_apis/projects as tok-work", status(401))
        .on(Method::Get, "_apis/projects as tok-code", ok(json!({"value": [{"name": "Alpha"}]})))
        .on(Method::Get, "_apis/git/pullrequests as tok-work", status(401))
        .on(Method::Get, "reviewerId=id-code", ok(json!({"value": [pr(11, "id-other", reviewers.clone())]})))
        .on(Method::Get, "creatorId=id-work", ok(json!({"value": [pr(12, "id-work", json!([]))]})))
        .on(Method::Get, "creatorId=id-code", ok(json!({"value": [pr(11, "id-other", reviewers)]})))
        .on(Method::Get, "reviewerId=id-work", ok(json!({"value": []})))
        .on(Method::Get, "/threads", ok(threads()))
}

#[test]
fn snapshot_merges_accounts_dedupes_and_isolates_failures() {
    let fake = snapshot_fake();
    let (snapshot, errors) = load_snapshot_with(&fake, parse(CREDS).unwrap());

    let names: Vec<&str> = snapshot.accounts.iter().map(|a| a.sign_in_name.as_str()).collect();
    assert_eq!(names, ["work@example.com", "code@example.com"]);

    let projects: Vec<(&str, &str, &str)> =
        snapshot.projects.iter().map(|p| (p.org.as_str(), p.project.as_str(), p.account.as_str())).collect();
    assert_eq!(projects, [("contoso", "Alpha", "work@example.com"), ("contoso", "Alpha", "code@example.com")]);

    let ids: Vec<u32> = snapshot.work_items.iter().map(|w| w.id).collect();
    assert_eq!(ids, [7, 8]);
    let first = &snapshot.work_items[0];
    assert_eq!((first.rev, first.remaining_work.map(Hours::get), first.assigned_to.as_str()), (3, Some(2.6), "Dev Person"));
    assert_eq!(first.account, "work@example.com");

    let prs: Vec<u32> = snapshot.pull_requests.iter().map(|p| p.id).collect();
    assert_eq!(prs, [11, 12]);
    let review = &snapshot.pull_requests[0];
    assert_eq!(review.account, "code@example.com");
    assert_eq!((review.my_vote, review.required, review.conflicts), (Some(Vote::Waiting), true, true));
    assert_eq!((review.source_branch.as_str(), review.target_branch.as_str()), ("feature/x", "develop"));
    assert_eq!((review.repo.as_str(), review.open_threads), ("Web App", 2));
    assert_eq!(review.updated, "2026-02-09T12:00:00Z");
    assert!(review.threads_loaded);
    assert!(review.auto_complete);
    assert_eq!(snapshot.pull_requests[1].account, "work@example.com");
    assert_eq!(snapshot.pull_requests[1].my_vote, None);

    assert!(errors.iter().any(|e| &*e.org == "fabrikam" && e.kind == ErrorKind::Unauthorized));
    assert!(errors.iter().any(|e| &*e.org == "contoso" && &*e.account == "work@example.com"));
    assert_eq!(snapshot.errors.len(), errors.len());
    let faults: Vec<(&str, Area, bool)> = snapshot.faults.iter().map(|f| (f.org.as_str(), f.area, f.refused)).collect();
    assert!(faults.contains(&("fabrikam", Area::SignIn, true)), "{faults:?}");
    assert!(snapshot.faults.iter().zip(&snapshot.errors).all(|(f, e)| f.text == *e));
    let old = json!({"accounts": [], "projects": [], "work_items": [], "pull_requests": [], "errors": []});
    assert!(serde_json::from_value::<xtstack_core::model::Snapshot>(old).unwrap().faults.is_empty());
    assert!(snapshot.errors.iter().all(|e| !e.contains("tok-")));
    assert!(fake.urls().iter().all(|u| u.starts_with("https://dev.azure.com/")));
    let wiql = fake
        .seen
        .lock()
        .unwrap()
        .iter()
        .find(|r| r.url.contains("wiql"))
        .and_then(|r| r.body.clone())
        .map(|b| String::from_utf8(b).unwrap())
        .unwrap();
    assert!(wiql.contains("@Me") && wiql.contains("'Closed'") && wiql.contains("'Removed'"));
}

fn target(account: &str) -> PullRequest {
    PullRequest {
        org: "contoso".into(),
        project: "Alpha".into(),
        repo: "Web App".into(),
        account: account.into(),
        id: 11,
        title: "PR 11".into(),
        author: "Someone".into(),
        source_branch: "feature/x".into(),
        target_branch: "develop".into(),
        created: "2026-02-01".into(),
        updated: "2026-02-01".into(),
        status: xtstack_core::model::PrStatus::Active,
        draft: false,
        auto_complete: false,
        my_vote: None,
        required: false,
        conflicts: false,
        open_threads: 0,
        threads_loaded: false,
        main_contributor: String::new(),
        main_contributor_commits: 0,
        contributors_loaded: false,
    }
}

fn change(kind: &str, path: &str, old: Option<&str>, new: Option<&str>) -> Value {
    json!({"changeType": kind, "item": {"path": path, "originalObjectId": old, "objectId": new}})
}

const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const C: &str = "cccccccccccccccccccccccccccccccccccccccc";
const D: &str = "dddddddddddddddddddddddddddddddddddddddd";

fn detail_fake() -> Fake {
    Fake::default()
        .on(Method::Get, "connectionData as tok-work", identity("id-work", "work@example.com", "Work"))
        .on(Method::Get, "connectionData as tok-code", identity("id-code", "code@example.com", "Code"))
        .on(Method::Get, "/iterations?", ok(json!({"value": [{"id": 1}, {"id": 2}]})))
        .on(
            Method::Get,
            "/iterations/2/changes",
            ok(json!({"changeEntries": [
                change("edit", "/src/a.ts", Some(A), Some(B)),
                change("add", "/src/new.ts", None, Some(B)),
                change("delete", "/src/old.ts", Some(A), None),
                change("edit", "/img/logo.png", Some(A), Some(C)),
                change("add", "/big.txt", None, Some(D)),
                {"changeType": "add", "item": {"path": "/dir", "isFolder": true}}
            ]})),
        )
        .on(Method::Get, &format!("blobs/{A}"), bytes(b"one\n"))
        .on(Method::Get, &format!("blobs/{B}"), bytes(b"<html>two</html>\n"))
        .on(Method::Get, &format!("blobs/{C}"), bytes(b"\x89PNG\0"))
        .on(Method::Get, &format!("blobs/{D}"), HttpResponse { too_large: true, ..bytes(b"xx") })
        .on(Method::Get, "/threads", ok(threads()))
}

#[test]
fn detail_reads_files_and_threads_with_the_pr_account_first() {
    let fake = detail_fake();
    let detail = load_pr_detail_with(&fake, parse(CREDS).unwrap(), &target("code@example.com"), Limits::default()).unwrap();

    let files: Vec<(&str, &str, &str)> = detail.files.iter().map(|f| (f.path.as_str(), f.old_text.as_str(), f.new_text.as_str())).collect();
    assert_eq!(
        files,
        [
            ("src/a.ts", "one\n", "<html>two</html>\n"),
            ("src/new.ts", "", "<html>two</html>\n"),
            ("src/old.ts", "one\n", ""),
            ("img/logo.png", "", ""),
            ("big.txt", "", ""),
        ]
    );
    assert_eq!((detail.from, detail.seen), (0, 2));
    let notes = detail.errors.join("\n");
    assert!(notes.contains("img/logo.png") && notes.contains("binary"), "{notes}");
    assert!(notes.contains("big.txt") && notes.contains("larger than"), "{notes}");

    type Row<'a> = (u32, Option<&'a str>, Side, Option<u32>, ThreadStatus);
    let threads: Vec<Row> = detail.threads.iter().map(|t| (t.id, t.path.as_deref(), t.side, t.line, t.status)).collect();
    assert_eq!(
        threads,
        [
            (1, Some("src/a.ts"), Side::New, Some(3), ThreadStatus::Active),
            (2, Some("src/a.ts"), Side::Old, Some(9), ThreadStatus::Fixed),
            (5, None, Side::New, None, ThreadStatus::Pending),
        ]
    );
    assert_eq!(detail.pr.open_threads, 2);
    assert_eq!(detail.pr.updated, "2026-02-09T12:00:00Z");
    assert!(detail.pr.threads_loaded);
    let seen = fake.seen.lock().unwrap();
    let first_read = seen.iter().find(|r| r.url.contains("/iterations?")).unwrap();
    assert!(first_read.url.contains("/repositories/Web%20App/"));
    assert!(first_read.headers.iter().any(|h| h.1 == support::basic("tok-code")));
}

#[test]
fn detail_caps_the_file_count_and_says_so() {
    let limits = Limits { max_files: 2, ..Limits::default() };
    let detail = load_pr_detail_with(&detail_fake(), parse(CREDS).unwrap(), &target("code@example.com"), limits).unwrap();
    assert_eq!(detail.files.len(), 2);
    assert!(detail.errors.iter().any(|e| e.contains("first 2")), "{:?}", detail.errors);
}

#[test]
fn detail_fails_with_account_and_org_when_nothing_can_read() {
    let fake = Fake::default().on(Method::Get, "connectionData as tok-code", identity("id-code", "code@example.com", "Code")).on(
        Method::Get,
        "connectionData",
        status(401),
    );
    let error = load_pr_detail_with(&fake, parse(CREDS).unwrap(), &target("code@example.com"), Limits::default()).unwrap_err();
    assert!(error.contains("code@example.com") && error.contains("contoso"), "{error}");
    let other = PullRequest { org: "unknown".into(), ..target("code@example.com") };
    let error = load_pr_detail_with(&fake, parse(CREDS).unwrap(), &other, Limits::default()).unwrap_err();
    assert!(error.contains("unknown"));
}

#[test]
fn old_pull_requests_fall_back_to_their_creation_date_for_last_updated() {
    let mut value = serde_json::to_value(target("code@example.com")).unwrap();
    value.as_object_mut().unwrap().remove("updated");
    let old: PullRequest = serde_json::from_value(value).unwrap();
    assert_eq!(old.updated, "");
    assert_eq!(old.last_updated(), old.created);
}

fn overview_found() -> Import {
    Import {
        connections: vec![Connection {
            key: "work".into(),
            org: "contoso".into(),
            project: "Alpha".into(),
            token: Secret::new("tok-work".into()),
            account: Some("work@example.com".into()),
        }],
        ..Import::default()
    }
}

fn overview_key() -> PrKey {
    PrKey {
        place: Project { org: "contoso".into(), project: "Alpha".into(), account: "work@example.com".into() },
        repo: "Web App".into(),
        id: 7,
    }
}

fn overview_fake(merge_status: &str) -> Fake {
    overview_fake_with(merge_status, ok(json!({"value": []})))
}

fn overview_fake_with(merge_status: &str, commits: HttpResponse) -> Fake {
    let pr = json!({
        "pullRequestId": 7, "status": "active", "title": "T", "description": "Why", "mergeStatus": merge_status,
        "createdBy": {"id": "id-work", "displayName": "Work"},
        "repository": {"id": "repo-guid", "name": "Web App", "project": {"id": "proj-guid", "name": "Alpha"}},
        "lastMergeSourceCommit": {"commitId": "abc"}, "reviewers": []
    });
    Fake::default()
        .on(Method::Get, "connectionData as tok-work", identity("id-work", "work@example.com", "Work"))
        .on(Method::Get, "/git/pullrequests/7?", ok(pr))
        .on(Method::Get, "policy/evaluations", ok(json!({"value": []})))
        .on(Method::Get, "policy/configurations", ok(json!({"value": []})))
        .on(Method::Get, "/statuses?", ok(json!({"value": []})))
        .on(Method::Get, "/commits?", commits)
        .on(Method::Get, "/iterations?", ok(json!({"value": []})))
        .on(Method::Get, "/workitems?", ok(json!({"value": []})))
        .on(Method::Get, "/threads?", ok(json!({"value": []})))
}

#[test]
fn conflict_pr_loads_conflict_files_sorted_with_kinds_and_total() {
    let fake = overview_fake("conflicts").on(
        Method::Get,
        "/pullRequests/7/conflicts?api-version=7.1",
        ok(json!({
            "count": 6,
            "value": [
                {"conflictPath": "/src/z.ts", "conflictType": "edit"},
                {"conflictPath": "/src/a.ts", "conflictType": "edit"},
                {"conflictPath": "src/a.ts", "conflictType": "edit"},
                {"conflictPath": "/", "originalPath": "/docs/readme.md", "conflictType": "delete"},
                {"originalPath": "/lib/fallback.rs", "conflictType": "add"},
                {"conflictType": "edit"}
            ]
        })),
    );
    let overview = load_overview_with(&fake, overview_found(), &overview_key()).unwrap();
    assert_eq!(overview.notes, Vec::<String>::new());
    assert_eq!(overview.pr.id, 7);
    assert_eq!(overview.merge, "conflicts");
    assert_eq!(overview.conflicts.total, 6);
    assert_eq!(
        overview.conflicts.files,
        [
            PrConflict { path: "docs/readme.md".into(), kind: "delete".into() },
            PrConflict { path: "lib/fallback.rs".into(), kind: "add".into() },
            PrConflict { path: "src/a.ts".into(), kind: "edit".into() },
            PrConflict { path: "src/z.ts".into(), kind: "edit".into() },
        ]
    );
    let seen = fake.seen.lock().unwrap();
    let conflict_reads: Vec<_> = seen.iter().filter(|r| r.url.contains("/conflicts")).collect();
    assert_eq!(conflict_reads.len(), 1);
    assert_eq!(
        conflict_reads[0].url,
        "https://dev.azure.com/contoso/_apis/git/repositories/repo-guid/pullRequests/7/conflicts?api-version=7.1"
    );
    assert!(conflict_reads[0].headers.iter().any(|h| h.1 == support::basic("tok-work")));
}

#[test]
fn conflict_pr_caps_files_at_500_while_keeping_the_reported_total() {
    let files: Vec<Value> = (0..600).map(|i| json!({"conflictPath": format!("/f/{i:04}.txt"), "conflictType": "edit"})).collect();
    let fake =
        overview_fake("conflicts").on(Method::Get, "/pullRequests/7/conflicts?api-version=7.1", ok(json!({"count": 600, "value": files})));
    let overview = load_overview_with(&fake, overview_found(), &overview_key()).unwrap();
    assert_eq!(overview.conflicts.files.len(), 500);
    assert_eq!(overview.conflicts.total, 600);
    assert_eq!((overview.conflicts.files[0].path.as_str(), overview.conflicts.files[499].path.as_str()), ("f/0000.txt", "f/0499.txt"));
    assert_eq!(overview.notes, Vec::<String>::new());
}

#[test]
fn non_conflict_pr_never_requests_conflicts() {
    let fake = overview_fake("succeeded");
    let overview = load_overview_with(&fake, overview_found(), &overview_key()).unwrap();
    assert_eq!(overview.merge, "succeeded");
    assert_eq!(overview.conflicts, PrConflicts::default());
    assert_eq!(overview.notes, Vec::<String>::new());
    assert!(fake.urls().iter().all(|url| !url.contains("/conflicts")), "{:?}", fake.urls());
}

#[test]
fn conflict_fetch_failure_keeps_the_overview_with_a_note() {
    for code in [500u16, 404] {
        let fake = overview_fake("conflicts").on(Method::Get, "/pullRequests/7/conflicts?api-version=7.1", status(code));
        let overview = load_overview_with(&fake, overview_found(), &overview_key()).unwrap();
        assert_eq!((overview.pr.id, overview.merge.as_str()), (7, "conflicts"));
        assert_eq!(overview.conflicts, PrConflicts::default());
        let note = overview
            .notes
            .iter()
            .find(|note| note.contains("read pull request conflicts"))
            .unwrap_or_else(|| panic!("no conflict note for HTTP {code}: {:?}", overview.notes));
        assert!(note.contains(&format!("HTTP {code}")), "{note}");
    }
}

fn commit(sha: &str, author: &str, email: &str, when: &str) -> CommitInfo {
    CommitInfo { sha: sha.into(), author: author.into(), email: email.into(), message: String::new(), when: when.into() }
}

#[test]
fn main_contributor_groups_case_insensitively_and_names_from_the_newest_commit() {
    let commits = [
        commit("a1", "  Alice  ", " ALICE@Example.com ", "2026-02-01T10:00:00Z"),
        commit("a2", "Alicia", "alice@example.com", "2026-02-03T10:00:00Z"),
        commit("b1", "Bob", "bob@example.com", "2026-02-04T10:00:00Z"),
        commit("d1", "  ", "", "2026-02-05T10:00:00Z"),
    ];
    assert_eq!(main_contributor(&commits), Some(("Alicia".into(), 2)));
    assert_eq!(main_contributor(&[]), None);
    assert_eq!(main_contributor(&[commit("x", " ", " ", "2026-02-01T10:00:00Z")]), None);
}

#[test]
fn main_contributor_falls_back_to_names_and_dedupes_non_empty_shas() {
    let deduped = [
        commit("s1", "Dana", "", "2026-02-01T10:00:00Z"),
        commit("s1", "Dana", "", "2026-02-02T10:00:00Z"),
        commit("", "Dana", "", "2026-02-03T10:00:00Z"),
    ];
    assert_eq!(main_contributor(&deduped), Some(("Dana".into(), 2)));

    let by_name = [
        commit("n1", "Dana", "   ", "2026-02-01T10:00:00Z"),
        commit("n2", "DANA", "", "2026-02-03T10:00:00Z"),
        commit("n3", "dana", "dana@example.com", "2026-02-02T10:00:00Z"),
    ];
    assert_eq!(main_contributor(&by_name), Some(("DANA".into(), 2)));
}

#[test]
fn main_contributor_breaks_ties_by_newest_commit_then_alphabetical_name() {
    let newer = [
        commit("a1", "Alice", "alice@example.com", "2026-02-05T10:00:00Z"),
        commit("a2", "Alice", "alice@example.com", "2026-02-01T10:00:00Z"),
        commit("b1", "Bob", "bob@example.com", "2026-02-06T10:00:00Z"),
        commit("b2", "Bob", "bob@example.com", "2026-02-02T10:00:00Z"),
    ];
    assert_eq!(main_contributor(&newer), Some(("Bob".into(), 2)));

    let alphabetical = [
        commit("x1", "Zed", "zed@example.com", "2026-02-06T10:00:00Z"),
        commit("x2", "Zed", "zed@example.com", "2026-02-01T10:00:00Z"),
        commit("y1", "alice", "alice@example.com", "2026-02-06T10:00:00Z"),
        commit("y2", "alice", "alice@example.com", "2026-02-02T10:00:00Z"),
    ];
    assert_eq!(main_contributor(&alphabetical), Some(("alice".into(), 2)));
}

fn overview_commits() -> Value {
    json!({"value": [
        {"commitId": "c1", "comment": "one", "author": {"name": "Alice", "email": "ALICE@Example.com", "date": "2026-02-01T10:00:00Z"}},
        {"commitId": "c2", "comment": "two", "author": {"name": "Alicia", "email": "alice@example.com", "date": "2026-02-03T10:00:00Z"}},
        {"commitId": "c3", "comment": "three", "author": {"name": "Bob", "email": "bob@example.com", "date": "2026-02-02T10:00:00Z"}}
    ]})
}

#[test]
fn overview_populates_main_contributor_from_commits() {
    let fake = overview_fake_with("succeeded", ok(overview_commits()));
    let overview = load_overview_with(&fake, overview_found(), &overview_key()).unwrap();
    assert_eq!(overview.notes, Vec::<String>::new());
    assert_eq!(overview.pr.main_contributor, "Alicia");
    assert_eq!(overview.pr.main_contributor_commits, 2);
    assert!(overview.pr.contributors_loaded);
    assert_eq!(overview.commits.len(), 3);
    assert_eq!(overview.commits.iter().map(|c| c.sha.as_str()).collect::<Vec<_>>(), ["c1", "c2", "c3"]);
}

#[test]
fn overview_commits_failure_leaves_contributors_unloaded_with_a_note() {
    let fake = overview_fake_with("succeeded", status(500));
    let overview = load_overview_with(&fake, overview_found(), &overview_key()).unwrap();
    assert!(overview.commits.is_empty());
    assert_eq!(overview.pr.main_contributor, "");
    assert_eq!(overview.pr.main_contributor_commits, 0);
    assert!(!overview.pr.contributors_loaded);
    assert!(overview.notes.iter().any(|note| note.contains("read pull request commits")), "{:?}", overview.notes);
}

#[test]
fn old_pull_requests_default_the_contributor_fields() {
    let mut value = serde_json::to_value(target("code@example.com")).unwrap();
    let fields = value.as_object_mut().unwrap();
    for field in ["main_contributor", "main_contributor_commits", "contributors_loaded"] {
        fields.remove(field);
    }
    let old: PullRequest = serde_json::from_value(value).unwrap();
    assert_eq!(old.main_contributor, "");
    assert_eq!(old.main_contributor_commits, 0);
    assert!(!old.contributors_loaded);
}

fn home_pr(id: u32, head: &str) -> Value {
    json!({
        "pullRequestId": id, "status": "active", "title": "Home PR", "description": "Why", "mergeStatus": "succeeded",
        "createdBy": {"id": "id-work", "displayName": "Work"},
        "repository": {"id": "repo-guid", "name": "Web App", "project": {"id": "proj-guid", "name": "Alpha"}},
        "lastMergeSourceCommit": {"commitId": head}, "reviewers": [],
        "creationDate": "2026-02-01T00:00:00Z"
    })
}

fn home_commits() -> Value {
    json!({"value": [
        {"commitId": "h1", "comment": "one", "author": {"name": "Alice", "email": "ALICE@example.com", "date": "2026-02-01T10:00:00Z"}},
        {"commitId": "h2", "comment": "two", "author": {"name": "Alicia", "email": "alice@example.com", "date": "2026-02-03T10:00:00Z"}},
        {"commitId": "h3", "comment": "three", "author": {"name": "Bob", "email": "bob@example.com", "date": "2026-02-02T10:00:00Z"}}
    ]})
}

fn home_fake() -> Fake {
    Fake::default()
        .on(Method::Get, "connectionData as tok-work", identity("id-work", "work@example.com", "Work"))
        .on(Method::Get, "status=active&searchCriteria.creatorId", ok(json!({"value": [home_pr(9, "head-9")]})))
        .on(Method::Get, "status=active&searchCriteria.reviewerId", ok(json!({"value": []})))
        .on(Method::Get, "/pullRequests/9/commits", ok(home_commits()))
        .on(Method::Get, "/threads?", ok(json!({"value": []})))
        .on(Method::Get, "policy/evaluations", ok(json!({"value": []})))
}

fn home_ask() -> HomeAsk {
    HomeAsk { emails: vec![("work@example.com".into(), "alice@example.com".into())], deep: true, prs_only: true, ..HomeAsk::default() }
}

#[test]
fn home_load_populates_main_contributor_from_the_commits_read_for_mine() {
    let fake = home_fake();
    let found = overview_found();
    let load = load_home_with(&fake, found.clone(), &home_ask());
    assert_eq!(load.data.problems, Vec::<String>::new());
    let watch = load.data.prs.iter().find(|w| w.pr.id == 9).unwrap();
    assert!(watch.mine);
    assert_eq!(watch.pr.main_contributor, "Alicia");
    assert_eq!(watch.pr.main_contributor_commits, 2);
    assert!(watch.pr.contributors_loaded);
    assert_eq!(fake.urls().iter().filter(|u| u.contains("/commits")).count(), 1);

    let before = fake.urls().len();
    let quick = HomeAsk { deep: false, before: Some(Box::new(load.data.clone())), ..home_ask() };
    let again = load_home_with(&fake, found, &quick).data;
    assert_eq!(again.problems, Vec::<String>::new());
    assert_eq!(again.prs, load.data.prs);
    assert_eq!(again.prs[0].pr.main_contributor, "Alicia");
    assert_eq!(again.prs[0].pr.main_contributor_commits, 2);
    assert!(again.prs[0].pr.contributors_loaded);
    assert!(again.prs[0].mine);
    let fresh = &fake.urls()[before..];
    assert!(!fresh.iter().any(|u| u.contains("/commits")), "{fresh:?}");
}

#[test]
fn home_load_backfills_an_old_cache_once_and_uses_the_fresh_mine() {
    let fake = home_fake();
    let found = overview_found();
    let data = load_home_with(&fake, found.clone(), &home_ask()).data;
    let mut stale = data.clone();
    let watch = &mut stale.prs[0];
    watch.pr.main_contributor.clear();
    watch.pr.main_contributor_commits = 0;
    watch.pr.contributors_loaded = false;
    watch.mine = false;

    let before = fake.urls().len();
    let ask = HomeAsk { deep: false, before: Some(Box::new(stale)), ..home_ask() };
    let again = load_home_with(&fake, found, &ask).data;
    assert_eq!(again.problems, Vec::<String>::new());
    let fresh = &fake.urls()[before..];
    assert_eq!(fresh.iter().filter(|u| u.contains("/commits")).count(), 1, "{fresh:?}");
    let watch = &again.prs[0];
    assert_eq!(watch.pr.main_contributor, "Alicia");
    assert_eq!(watch.pr.main_contributor_commits, 2);
    assert!(watch.pr.contributors_loaded);
    assert!(watch.mine);
}

#[test]
fn home_load_keeps_old_contributor_and_mine_when_commits_fail_then_retries() {
    let fake = Fake::default()
        .on(Method::Get, "connectionData as tok-work", identity("id-work", "work@example.com", "Work"))
        .on(Method::Get, "status=active&searchCriteria.creatorId", ok(json!({"value": [home_pr(9, "head-9")]})))
        .on(Method::Get, "status=active&searchCriteria.reviewerId", ok(json!({"value": []})))
        .on(Method::Get, "/pullRequests/9/commits", ok(home_commits()))
        .on(Method::Get, "/pullRequests/9/commits", status(500))
        .on(Method::Get, "/pullRequests/9/commits", ok(home_commits()))
        .on(Method::Get, "/threads?", ok(json!({"value": []})))
        .on(Method::Get, "policy/evaluations", ok(json!({"value": []})));
    let found = overview_found();
    let mut old = load_home_with(&fake, found.clone(), &home_ask()).data;
    old.prs[0].pr.main_contributor = "Old Name".into();
    old.prs[0].pr.main_contributor_commits = 1;
    old.prs[0].pr.contributors_loaded = false;
    old.prs[0].mine = true;

    let failed = load_home_with(&fake, found.clone(), &HomeAsk { deep: false, before: Some(Box::new(old)), ..home_ask() }).data;
    assert_eq!(failed.prs[0].pr.main_contributor, "Old Name");
    assert_eq!(failed.prs[0].pr.main_contributor_commits, 1);
    assert!(!failed.prs[0].pr.contributors_loaded);
    assert!(failed.prs[0].mine);
    assert!(failed.problems.iter().any(|note| note.contains("read pull request commits")), "{:?}", failed.problems);

    let retried = load_home_with(&fake, found, &HomeAsk { deep: false, before: Some(Box::new(failed)), ..home_ask() }).data;
    assert_eq!(retried.problems, Vec::<String>::new());
    assert_eq!(retried.prs[0].pr.main_contributor, "Alicia");
    assert_eq!(retried.prs[0].pr.main_contributor_commits, 2);
    assert!(retried.prs[0].pr.contributors_loaded);
    assert!(retried.prs[0].mine);
    assert_eq!(fake.urls().iter().filter(|u| u.contains("/commits")).count(), 3);
}

#[test]
fn contributor_batch_reads_each_pull_request_independently() {
    let commits = json!({"value": [
        {"commitId": "c1", "comment": "one", "author": {"name": "Alice", "email": "alice@example.com", "date": "2026-02-01T10:00:00Z"}},
        {"commitId": "c2", "comment": "two", "author": {"name": "Alice", "email": "alice@example.com", "date": "2026-02-02T10:00:00Z"}},
        {"commitId": "c3", "comment": "three", "author": {"name": "Bob", "email": "bob@example.com", "date": "2026-02-03T10:00:00Z"}}
    ]});
    let fake = Fake::default()
        .on(Method::Get, "connectionData as tok-work", identity("id-work", "work@example.com", "Work"))
        .on(Method::Get, "/repositories/Web%20App/pullRequests/7/commits", ok(commits.clone()))
        .on(Method::Get, "/repositories/Web%20App/pullRequests/8/commits", ok(commits));
    let mut second = overview_key();
    second.id = 8;
    let mut broken = overview_key();
    broken.id = 9;
    let results = load_contributors_with(&fake, overview_found(), &[overview_key(), second, broken]);
    assert_eq!(results.len(), 3);
    for (key, result) in &results {
        match key.id {
            7 | 8 => assert_eq!(result.as_ref().unwrap(), &Some(("Alice".into(), 2)), "{key:?}"),
            9 => assert!(result.is_err(), "a failed read must stay isolated to its pull request"),
            other => panic!("unexpected key {other}"),
        }
    }
}

fn home_pr_in(id: u32, state: &str, closed: Option<&str>) -> Value {
    let mut value = home_pr(id, &format!("head-{id}"));
    value["status"] = json!(state);
    if let Some(closed) = closed {
        value["closedDate"] = json!(closed);
    }
    value
}

fn home_commits_by(entries: &[(&str, &str, &str, &str)]) -> Value {
    json!({
        "value": entries
            .iter()
            .map(|(sha, name, email, when)| json!({
                "commitId": sha, "comment": "c", "author": {"name": name, "email": email, "date": when}
            }))
            .collect::<Vec<_>>()
    })
}

#[test]
fn home_include_closed_reads_all_statuses_with_main_contributors() {
    let fake = Fake::default()
        .on(Method::Get, "connectionData as tok-work", identity("id-work", "work@example.com", "Work"))
        .on(
            Method::Get,
            "status=all&searchCriteria.creatorId",
            ok(json!({"value": [
                home_pr_in(31, "active", None),
                home_pr_in(32, "completed", Some("2026-02-05T00:00:00Z"))
            ]})),
        )
        .on(
            Method::Get,
            "status=all&searchCriteria.reviewerId",
            ok(json!({"value": [home_pr_in(33, "abandoned", Some("2026-02-06T00:00:00Z"))]})),
        )
        .on(Method::Get, "/pullRequests/31/commits", ok(home_commits()))
        .on(
            Method::Get,
            "/pullRequests/32/commits",
            ok(home_commits_by(&[
                ("k1", "Cara", "cara@example.com", "2026-02-01T10:00:00Z"),
                ("k2", "Cara", "cara@example.com", "2026-02-02T10:00:00Z"),
                ("k3", "Alice", "alice@example.com", "2026-02-03T10:00:00Z"),
            ])),
        )
        .on(
            Method::Get,
            "/pullRequests/33/commits",
            ok(home_commits_by(&[
                ("a1", "Bob", "bob@example.com", "2026-02-01T10:00:00Z"),
                ("a2", "Bob", "bob@example.com", "2026-02-02T10:00:00Z"),
            ])),
        )
        .on(Method::Get, "/threads?", ok(json!({"value": []})))
        .on(Method::Get, "policy/evaluations", ok(json!({"value": []})));
    let ask = HomeAsk { since: "2026-02-01T00:00:00Z".into(), include_closed: true, ..home_ask() };
    let load = load_home_with(&fake, overview_found(), &ask);
    assert_eq!(load.data.problems, Vec::<String>::new());
    let find = |id: u32| load.data.prs.iter().find(|w| w.pr.id == id).unwrap_or_else(|| panic!("missing PR {id}"));
    let mut ids: Vec<u32> = load.data.prs.iter().map(|w| w.pr.id).collect();
    ids.sort_unstable();
    assert_eq!(ids, [31, 32, 33]);

    let active = find(31);
    assert_eq!((active.status, active.pr.status, active.closed.as_deref()), (PrStatus::Active, PrStatus::Active, None));
    assert_eq!(
        (active.pr.main_contributor.as_str(), active.pr.main_contributor_commits, active.pr.contributors_loaded, active.mine),
        ("Alicia", 2, true, true)
    );
    let completed = find(32);
    assert_eq!((completed.status, completed.pr.status), (PrStatus::Completed, PrStatus::Completed));
    assert_eq!(completed.closed.as_deref(), Some("2026-02-05T00:00:00Z"));
    assert_eq!(
        (completed.pr.main_contributor.as_str(), completed.pr.main_contributor_commits, completed.pr.contributors_loaded, completed.mine),
        ("Cara", 2, true, true)
    );
    let abandoned = find(33);
    assert_eq!((abandoned.status, abandoned.pr.status), (PrStatus::Abandoned, PrStatus::Abandoned));
    assert_eq!(abandoned.closed.as_deref(), Some("2026-02-06T00:00:00Z"));
    assert_eq!(
        (abandoned.pr.main_contributor.as_str(), abandoned.pr.main_contributor_commits, abandoned.pr.contributors_loaded, abandoned.mine),
        ("Bob", 2, true, false)
    );
    for watch in &load.data.prs {
        assert_eq!((watch.repo_id.as_str(), watch.project_id.as_str()), ("repo-guid", "proj-guid"));
        assert_eq!((watch.pr.repo.as_str(), watch.pr.project.as_str(), watch.pr.org.as_str()), ("Web App", "Alpha", "contoso"));
    }

    let urls = fake.urls();
    let all: Vec<&String> = urls.iter().filter(|url| url.contains("searchCriteria.status=all")).collect();
    assert_eq!(all.len(), 2, "{urls:?}");
    assert!(all.iter().any(|url| url.contains("searchCriteria.creatorId=id-work")), "{all:?}");
    assert!(all.iter().any(|url| url.contains("searchCriteria.reviewerId=id-work")), "{all:?}");
    assert!(urls.iter().all(|url| !url.contains("searchCriteria.status=completed")), "the separate completed query must not run: {urls:?}");
    assert!(urls.iter().all(|url| !url.contains("searchCriteria.status=active")), "{urls:?}");
    assert_eq!(urls.iter().filter(|url| url.contains("/commits")).count(), 3, "{urls:?}");
}

#[test]
fn home_default_ask_keeps_active_and_completed_queries_without_status_all() {
    let fake = Fake::default()
        .on(Method::Get, "connectionData as tok-work", identity("id-work", "work@example.com", "Work"))
        .on(Method::Get, "status=active&searchCriteria.creatorId", ok(json!({"value": [home_pr(9, "head-9")]})))
        .on(Method::Get, "status=active&searchCriteria.reviewerId", ok(json!({"value": []})))
        .on(Method::Get, "status=completed", ok(json!({"value": []})))
        .on(Method::Get, "/pullRequests/9/commits", ok(home_commits()))
        .on(Method::Get, "/threads?", ok(json!({"value": []})))
        .on(Method::Get, "policy/evaluations", ok(json!({"value": []})));
    let ask = HomeAsk { since: "2026-02-01T00:00:00Z".into(), ..home_ask() };
    let load = load_home_with(&fake, overview_found(), &ask);
    assert_eq!(load.data.problems, Vec::<String>::new());
    assert_eq!(load.data.prs.len(), 1);
    let urls = fake.urls();
    assert!(urls.iter().all(|url| !url.contains("status=all")), "{urls:?}");
    assert!(urls.iter().any(|url| url.contains("status=active&searchCriteria.creatorId")), "{urls:?}");
    assert!(urls.iter().any(|url| url.contains("status=active&searchCriteria.reviewerId")), "{urls:?}");
    assert!(urls.iter().any(|url| url.contains("status=completed")), "{urls:?}");
}
