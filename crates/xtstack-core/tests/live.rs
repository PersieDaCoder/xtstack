mod support;

use xtstack_core::client::{ErrorKind, HttpResponse, Method};
use xtstack_core::credentials::parse;
use xtstack_core::live::{Limits, load_pr_detail_with, load_snapshot_with};
use xtstack_core::model::{Area, Hours, PullRequest, Side, ThreadStatus, Vote};
use serde_json::{Value, json};
use support::{Fake, bytes, identity, json as ok, status};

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
    let wiql = fake.seen.lock().unwrap().iter().find(|r| r.url.contains("wiql")).and_then(|r| r.body.clone()).map(|b| String::from_utf8(b).unwrap()).unwrap();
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
        .on(Method::Get, "/iterations/2/changes", ok(json!({"changeEntries": [
            change("edit", "/src/a.ts", Some(A), Some(B)),
            change("add", "/src/new.ts", None, Some(B)),
            change("delete", "/src/old.ts", Some(A), None),
            change("edit", "/img/logo.png", Some(A), Some(C)),
            change("add", "/big.txt", None, Some(D)),
            {"changeType": "add", "item": {"path": "/dir", "isFolder": true}}
        ]})))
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

    let files: Vec<(&str, &str, &str)> =
        detail.files.iter().map(|f| (f.path.as_str(), f.old_text.as_str(), f.new_text.as_str())).collect();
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
    let threads: Vec<Row> =
        detail.threads.iter().map(|t| (t.id, t.path.as_deref(), t.side, t.line, t.status)).collect();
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
    let fake = Fake::default()
        .on(Method::Get, "connectionData as tok-code", identity("id-code", "code@example.com", "Code"))
        .on(Method::Get, "connectionData", status(401));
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
