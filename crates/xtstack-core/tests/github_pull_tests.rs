#[path = "support/github_web.rs"]
mod github_web;

use std::time::SystemTime;

use github_web::{CHECKS, NOW, ORG, TALK, Web, checks, found, key, merge, place, pull, raw, reply, repo, talk, with_pull};
use serde_json::{Value, json};
use xtstack_core::ado_http::client::Method;
use xtstack_core::ado_http::read_helpers::Limits;
use xtstack_core::connectors::connector::Connector;
use xtstack_core::connectors::github::GitHub;
use xtstack_core::data::read_dispatch::{Data, Read};
use xtstack_core::data::write_dispatch::{Receipt, Row, Write};
use xtstack_core::data::write_edits::{Finish, MergeOptions, NewPr, Note, NoteTarget, PrEdit, Review, Spot, Swap};
use xtstack_core::data::write_errors::{PlanError, WriteError};
use xtstack_core::model::{CheckState, MergeStrategy, Person, PrOverview, PrStatus, PullRequest, Side, ThreadStatus, Vote};

fn send(web: &Web, write: &Write) -> Result<Receipt, WriteError> {
    GitHub.write(web, &found(), write, SystemTime::now())
}

fn overview(web: &Web) -> PrOverview {
    let Data::Overview(all) = GitHub.read(web, found(), &Read::Overview(key(12))).unwrap() else { panic!() };
    *all
}

fn row(web: &Web) -> PullRequest {
    overview(web).pr
}

fn person(login: &str) -> Person {
    Person { id: login.into(), name: login.into(), unique: login.into() }
}

fn note(target: NoteTarget, text: &str) -> Note {
    Note { target, text: text.into() }
}

fn lines(side: Side, first: u32, last: u32) -> NoteTarget {
    NoteTarget::Lines { path: "src/a.rs".into(), side, first, last, last_width: 3 }
}

fn review(notes: Vec<Note>, vote: Option<Vote>) -> Review {
    Review { pr: key(12), seen: 2, compared_from: Some(0), notes, vote, before: None }
}

fn merge_with(strategy: MergeStrategy) -> MergeOptions {
    MergeOptions { strategy, delete_source: false, close_items: true, message: Some("Add wings\n\nAll of them".into()) }
}

#[test]
fn an_overview_has_the_whole_conversation() {
    let all = overview(&with_pull(Web::default(), json!({})));
    assert_eq!(
        (all.status, all.creator.unique.as_str(), all.head.as_str(), all.merge.as_str()),
        (PrStatus::Active, "bob", "sha2", "succeeded")
    );
    assert_eq!(all.url, "https://github.com/acme/rocket/pull/12");
    assert_eq!(all.description, "Why.\n\nCloses #7");
    assert_eq!(all.iterations.iter().map(|i| (i.id, i.commit.as_str())).collect::<Vec<_>>(), [(1, "sha1"), (2, "sha2")]);
    assert_eq!(all.strategies, [MergeStrategy::NoFastForward, MergeStrategy::Squash]);
    assert_eq!((all.items[0].id, all.items[0].org.as_str()), (7, ORG));
    let reviewers: Vec<_> = all.reviewers.iter().map(|r| (r.person.unique.as_str(), r.vote, r.required, r.me)).collect();
    assert_eq!(reviewers, [("ana", Vote::NoVote, true, true), ("cleo", Vote::Approved, false, false)]);
    let threads: Vec<_> = all.threads.iter().map(|t| (t.id, t.status, t.first, t.last, t.comments.len())).collect();
    assert_eq!(
        threads,
        [(1, ThreadStatus::Closed, None, None, 1), (1, ThreadStatus::Active, Some(4), Some(5), 2), (4, ThreadStatus::Fixed, None, None, 1)]
    );
    assert_eq!(all.pr.open_threads, 1);
    // A review without words is not a comment, but it says that you looked.
    assert_eq!((all.my_last.as_deref(), all.reviewed), (Some("2026-01-03T12:00:00Z"), Some(1)));
    let checks: Vec<_> = all.checks.iter().map(|c| (c.name.as_str(), c.state, c.blocking)).collect();
    assert_eq!(checks, [("CI / test", CheckState::Approved, true), ("lint", CheckState::Queued, false)]);
    assert!(all.notes.is_empty(), "{:?}", all.notes);
}

#[test]
fn a_force_push_is_a_new_push() {
    let all = overview(&with_pull(Web::default(), json!({"timelineItems": {"filteredCount": 2}})));
    assert_eq!(all.latest(), 2002);
}

#[test]
fn checks_that_the_token_may_not_read_are_told() {
    let hidden = json!({
        "data": repo(json!({"pullRequest": {"reviewDecision": "REVIEW_REQUIRED", "mergeStateStatus": "BLOCKED", "commits": {"nodes": [{"commit": {"statusCheckRollup": null}}]}}})),
        "errors": [{"type": "FORBIDDEN", "message": "Resource not accessible by personal access token"}]
    });
    let web = Web::default()
        .graph(NOW, repo(json!({"pullRequest": pull(12, json!({}))})))
        .graph(TALK, talk())
        .graph_reply(CHECKS, reply(200, hidden));
    let all = overview(&web);
    assert!(all.notes[0].contains("does not show all checks"), "{:?}", all.notes);
    assert_eq!(all.blockers().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Approving review"]);
}

fn with_files(web: Web) -> Web {
    let files = json!([
        {"filename": "src/a.rs", "status": "modified", "sha": "f1"},
        {"filename": "src/new.rs", "previous_filename": "src/old.rs", "status": "renamed", "sha": "f2"},
        {"filename": "logo.png", "status": "added", "sha": "f3"}
    ]);
    web.get("/compare/base0...sha2", json!({"merge_base_commit": {"sha": "mb"}, "files": []}))
        .get(
            "/compare/sha1...sha2",
            json!({"merge_base_commit": {"sha": "sha1"}, "files": [{"filename": "src/a.rs", "status": "modified"}]}),
        )
        .get("/pulls/12/files", files)
        .on(Method::Get, "/contents/src/a.rs?ref=mb", raw("old\n"))
        .on(Method::Get, "/contents/src/a.rs?ref=sha1", raw("middle\n"))
        .on(Method::Get, "/contents/src/a.rs?ref=sha2", raw("new\n"))
        .on(Method::Get, "/contents/src/old.rs?ref=mb", raw("same\n"))
        .on(Method::Get, "/contents/src/new.rs?ref=sha2", raw("same\n"))
        .on(Method::Get, "/contents/logo.png?ref=sha2", raw("\0PNG"))
}

#[test]
fn a_detail_compares_with_the_merge_base() {
    let web = with_files(with_pull(Web::default(), json!({})));
    let detail = GitHub.pr_detail(&web, found(), &row(&web), Limits::default()).unwrap();
    let files: Vec<_> = detail.files.iter().map(|f| (f.path.as_str(), f.old_text.as_str(), f.new_text.as_str())).collect();
    assert_eq!(files, [("src/a.rs", "old\n", "new\n"), ("src/new.rs", "same\n", "same\n"), ("logo.png", "", "")]);
    assert_eq!((detail.from, detail.seen, detail.threads.len()), (0, 2, 3));
    assert_eq!(detail.errors, ["logo.png: binary file, not shown"]);
}

#[test]
fn a_comparison_shows_what_came_after_a_push() {
    let web = with_files(with_pull(Web::default(), json!({})));
    let pr = Box::new(row(&web));
    let Data::Compare(detail) = GitHub.read(&web, found(), &Read::Compare { pr: pr.clone(), from: 1, to: 2 }).unwrap() else { panic!() };
    assert_eq!((detail.files[0].old_text.as_str(), detail.files[0].new_text.as_str()), ("middle\n", "new\n"));
    assert_eq!((detail.files.len(), detail.from, detail.seen), (1, 1, 2));
    assert!(GitHub.read(&web, found(), &Read::Compare { pr, from: 2, to: 2 }).is_err());
}

#[test]
fn contributors_take_one_request() {
    let web = Web::default().graph("p12:pullRequest", repo(json!({"p12": pull(12, json!({})), "p13": null})));
    let Data::Contributors(all) = GitHub.read(&web, found(), &Read::Contributors(vec![key(12), key(13)])).unwrap() else { panic!() };
    assert_eq!(all[0].1, Ok(Some(("bob".to_owned(), 2))));
    assert!(all[1].1.is_err());
    assert_eq!(web.count("/graphql"), 1);
}

#[test]
fn a_review_sends_each_comment_and_then_the_vote() {
    let web = with_pull(Web::default(), json!({}))
        .get("/pulls/12/files", json!([{"filename": "src/a.rs", "status": "modified"}]))
        .on(Method::Post, "/issues/12/comments", reply(201, json!({"id": 80})))
        .on(Method::Post, "/pulls/12/comments", reply(201, json!({"id": 4_294_967_381_u64})))
        .on(Method::Post, "/pulls/12/comments/4294967300/replies", reply(201, json!({"id": 82})))
        .on(Method::Post, "/pulls/12/reviews", reply(200, json!({"id": 83, "state": "APPROVED"})));
    let notes = vec![
        note(NoteTarget::Pr, "All, @<bob>"),
        note(lines(Side::New, 4, 5), "Two lines"),
        note(lines(Side::Old, 3, 3), "One line"),
        note(NoteTarget::File("src/a.rs".into()), "The file"),
        note(NoteTarget::Reply(4), "Yes"),
    ];
    let Receipt::Review(report) = send(&web, &Write::Review(review(notes, Some(Vote::Approved)))).unwrap() else { panic!() };
    assert!(report.complete(), "{report:?}");
    assert_eq!(report.notes.iter().map(|n| *n.done().unwrap()).collect::<Vec<_>>(), [1, 85, 85, 85, 4]);
    let bodies: Vec<Value> = web.changes().into_iter().map(|c| c.2).collect();
    assert_eq!(
        bodies,
        [
            json!({"body": "All, @bob"}),
            json!({"body": "Two lines", "commit_id": "sha2", "path": "src/a.rs", "line": 5, "side": "RIGHT", "start_line": 4, "start_side": "RIGHT"}),
            json!({"body": "One line", "commit_id": "sha2", "path": "src/a.rs", "line": 3, "side": "LEFT"}),
            json!({"body": "The file", "commit_id": "sha2", "path": "src/a.rs", "subject_type": "file"}),
            json!({"body": "Yes"}),
            json!({"commit_id": "sha2", "event": "APPROVE"}),
        ]
    );
}

#[test]
fn a_review_of_an_old_push_sends_nothing() {
    let web = with_pull(Web::default(), json!({}));
    let old = Review { seen: 1, ..review(vec![note(NoteTarget::Pr, "Late")], Some(Vote::Approved)) };
    let WriteError::NewPush(push) = send(&web, &Write::Review(old)).unwrap_err() else { panic!() };
    assert_eq!((push.seen, push.latest, push.pushed[0].commit.as_str()), (1, 2, "sha2"));
    assert!(matches!(send(&web, &Write::Vote { pr: key(12), seen: 1, vote: Vote::Approved }), Err(WriteError::NewPush(_))));
    assert!(web.changes().is_empty());
}

#[test]
fn a_review_that_cannot_work_is_refused_as_a_whole() {
    let web = with_pull(Web::default(), json!({})).get("/pulls/12/files", json!([{"filename": "src/a.rs"}]));
    let elsewhere = note(NoteTarget::File("src/b.rs".into()), "x");
    let error = send(&web, &Write::Review(review(vec![note(NoteTarget::Pr, "ok"), elsewhere], None))).unwrap_err();
    assert_eq!(error, PlanError::NoFile("src/b.rs".into()).into());
    let part = Review { compared_from: Some(1), ..review(vec![note(lines(Side::Old, 3, 3), "x")], None) };
    assert!(matches!(send(&web, &Write::Review(part)), Err(WriteError::Setup(_))));
    let own = with_pull(Web::default(), json!({"author": {"login": "ana"}}));
    let error = send(&own, &Write::Review(review(vec![note(NoteTarget::Pr, "ok")], Some(Vote::Approved)))).unwrap_err();
    assert!(error.to_string().contains("your own pull request"), "{error}");
    assert!(web.changes().is_empty() && own.changes().is_empty());
}

#[test]
fn a_lost_comment_is_looked_for_before_it_is_sent_again() {
    let lost = with_pull(Web::default(), json!({})).on(Method::Post, "/issues/12/comments", reply(0, Value::Null));
    let wanted = review(vec![note(NoteTarget::Reply(1), "Nice")], Some(Vote::Approved));
    let Receipt::Review(report) = send(&lost, &Write::Review(wanted.clone())).unwrap() else { panic!() };
    assert!(matches!((&report.notes[0], &report.vote), (Row::Unsure(_), Some(Row::NotSent))), "{report:?}");
    assert_eq!(lost.changes().len(), 1);

    let mut there = talk();
    merge(
        &mut there["repository"]["pullRequest"],
        json!({"comments": {"nodes": [
            {"fullDatabaseId": "72", "body": "Nice", "createdAt": "2026-01-05T00:00:00Z", "author": {"login": "ana"}}
        ]}}),
    );
    let web = Web::default().graph(NOW, repo(json!({"pullRequest": pull(12, json!({}))}))).graph(TALK, there).on(
        Method::Post,
        "/pulls/12/reviews",
        reply(200, json!({"state": "APPROVED"})),
    );
    let Receipt::Review(report) = send(&web, &Write::Review(Review { before: Some(report), ..wanted })).unwrap() else { panic!() };
    assert!(report.complete(), "{report:?}");
    assert_eq!(web.changes().len(), 1, "only the vote");
}

#[test]
fn votes_are_reviews() {
    let reviews = json!([
        {"id": 5, "state": "APPROVED", "user": {"login": "ana"}}, {"id": 6, "state": "APPROVED", "user": {"login": "cleo"}},
        {"id": 7, "state": "COMMENTED", "user": {"login": "ana"}}
    ]);
    let web = with_pull(Web::default(), json!({}))
        .get("/pulls/12/reviews", reviews)
        .on(Method::Post, "/pulls/12/reviews", reply(200, json!({"state": "CHANGES_REQUESTED"})))
        .on(Method::Put, "/pulls/12/reviews/5/dismissals", reply(200, json!({"state": "DISMISSED"})));
    let vote = |vote: Vote| send(&web, &Write::Vote { pr: key(12), seen: 2, vote }).unwrap();
    assert_eq!(vote(Vote::Rejected), Receipt::Vote(Vote::Waiting));
    assert_eq!(vote(Vote::NoVote), Receipt::Vote(Vote::NoVote));
    let changes = web.changes();
    assert_eq!((changes[0].2["event"].as_str(), changes[1].1.as_str()), (Some("REQUEST_CHANGES"), "/pulls/12/reviews/5/dismissals"));
}

#[test]
fn a_thread_is_resolved_by_its_own_name() {
    let web = with_pull(Web::default(), json!({})).graph("mutation", json!({"unresolveReviewThread": {"thread": {"isResolved": false}}}));
    let set = |thread: u32, status: ThreadStatus| send(&web, &Write::Thread { pr: key(12), thread, status });
    assert_eq!(set(4, ThreadStatus::Active).unwrap(), Receipt::Thread(ThreadStatus::Active));
    assert_eq!(set(4, ThreadStatus::Closed).unwrap(), Receipt::Thread(ThreadStatus::Fixed), "it is resolved already");
    assert!(set(1, ThreadStatus::Fixed).unwrap_err().to_string().contains("conversation"));
    assert!(set(99, ThreadStatus::Fixed).is_err());
    let changes = web.changes();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].2["variables"]["input"], json!({"threadId": "T_done"}));
    assert!(changes[0].2["query"].as_str().unwrap().contains("UnresolveReviewThreadInput!"));
}

#[test]
fn issues_are_linked_in_the_description() {
    let web = with_pull(Web::default(), json!({})).on(Method::Patch, "/pulls/12", reply(200, json!({"number": 12})));
    let other = Spot {
        place: xtstack_core::model::Project { org: "github:acme/plans".into(), project: "plans".into(), account: "ana".into() },
        id: 3,
    };
    let spot = |id: u32| Spot { place: place(), id };
    let write = Write::LinkItems { pr: key(12), add: vec![spot(7), spot(9), other], remove: vec![spot(7), spot(8)], before: Vec::new() };
    let Receipt::Links(rows) = send(&web, &write).unwrap() else { panic!() };
    assert!(matches!(rows[..], [Row::Done(7), Row::Done(9), Row::Done(3), Row::Done(7), Row::Failed(_)]), "{rows:?}");
    let bodies: Vec<Value> = web.changes().into_iter().map(|c| c.2["body"].clone()).collect();
    assert_eq!(bodies, ["Why.\n\nCloses #7\nCloses #9", "Why.\n\nCloses #7\nCloses acme/plans#3", "Why."]);
}

#[test]
fn a_new_pull_request_asks_for_reviews_and_says_when_that_failed() {
    let made = json!({"number": 13, "state": "open", "draft": true, "mergeable": null});
    let new = NewPr {
        place: place(),
        repo: "rocket".into(),
        source: "refs/heads/wings".into(),
        target: "main".into(),
        title: "Add wings".into(),
        description: "Why".into(),
        draft: true,
        reviewers: vec![(person("cleo"), true)],
        items: vec![7, 8],
    };
    let web = Web::default().on(Method::Post, "/pulls", reply(201, made.clone())).on(
        Method::Post,
        "/pulls/13/requested_reviewers",
        reply(201, json!({})),
    );
    let Receipt::Pr(state) = send(&web, &Write::CreatePr(new.clone())).unwrap() else { panic!() };
    assert_eq!((state.id, state.draft, state.url.as_str()), (13, true, "https://github.com/acme/rocket/pull/13"));
    let changes = web.changes();
    assert_eq!(
        changes[0].2,
        json!({"title": "Add wings", "head": "wings", "base": "main", "body": "Why\n\nCloses #7\nCloses #8", "draft": true})
    );
    assert_eq!(changes[1].2, json!({"reviewers": ["cleo"]}));

    let web = Web::default().on(Method::Post, "/pulls", reply(201, made)).on(Method::Post, "/requested_reviewers", reply(422, json!({})));
    let error = send(&web, &Write::CreatePr(new)).unwrap_err();
    assert!(error.unsure() && error.to_string().contains("Pull request 13 is made"), "{error}");
}

#[test]
fn an_edit_of_a_pull_request_checks_the_old_words() {
    let web = with_pull(Web::default(), json!({}))
        .on(Method::Patch, "/pulls/12", reply(200, json!({"number": 12, "state": "open"})))
        .graph("mutation", json!({"convertPullRequestToDraft": {"pullRequest": {"isDraft": true}}}));
    let swap = |old: &str, new: &str| Some(Swap { old: old.into(), new: new.into() });
    let edit = |edit: PrEdit| send(&web, &Write::EditPr { pr: key(12), edit });
    let good = PrEdit {
        title: swap("Add wings", "Wings"),
        description: swap("Why.\n\nCloses #7", "So"),
        target: swap("main", "dev"),
        draft: Some(true),
    };
    let Receipt::Pr(state) = edit(good).unwrap() else { panic!() };
    assert!(state.draft);
    let stale = edit(PrEdit { title: swap("Other", "Wings"), ..PrEdit::default() }).unwrap_err();
    assert_eq!(stale, PlanError::Changed("title").into());
    assert_eq!(edit(PrEdit { draft: Some(false), ..PrEdit::default() }).unwrap_err(), PlanError::NoChanges.into());
    let changes = web.changes();
    assert_eq!(changes.len(), 2);
    assert_eq!(changes[0].2, json!({"title": "Wings", "body": "So", "base": "dev"}));
    assert_eq!(changes[1].2["variables"]["input"]["pullRequestId"], "PR_node");
}

#[test]
fn reviewers_are_asked_and_taken_back() {
    let web = with_pull(Web::default(), json!({})).on(Method::Post, "/pulls/12/requested_reviewers", reply(201, json!({}))).on(
        Method::Delete,
        "/pulls/12/requested_reviewers",
        reply(200, json!({})),
    );
    let add = |login: &str| send(&web, &Write::AddReviewer { pr: key(12), person: person(login), required: true });
    let remove = |login: &str| send(&web, &Write::RemoveReviewer { pr: key(12), person: person(login) });
    add("dora").unwrap();
    remove("ana").unwrap();
    assert_eq!(add("ana").unwrap_err(), PlanError::NoChanges.into());
    assert!(add("bob").unwrap_err().to_string().contains("author"));
    assert!(remove("cleo").unwrap_err().to_string().contains("gave a review already"));
    let changes = web.changes();
    assert_eq!(changes.len(), 2);
    assert_eq!((changes[1].0, changes[1].2.clone()), (Method::Delete, json!({"reviewers": ["ana"]})));
}

#[test]
fn a_merge_names_the_commit_that_you_saw() {
    let merged = |web: Web| web.on(Method::Put, "/pulls/12/merge", reply(200, json!({"merged": true, "sha": "m"})));
    let web = merged(with_pull(Web::default(), json!({}))).on(Method::Delete, "/git/refs/heads/wings", reply(204, Value::Null));
    let options = MergeOptions { delete_source: true, ..merge_with(MergeStrategy::Squash) };
    let how = Finish::Complete { seen: 2, options };
    let Receipt::Pr(state) = send(&web, &Write::Finish { pr: key(12), how: how.clone() }).unwrap() else { panic!() };
    assert_eq!(state.status, PrStatus::Completed);
    let changes = web.changes();
    let body = json!({"sha": "sha2", "merge_method": "squash", "commit_title": "Add wings", "commit_message": "All of them"});
    assert_eq!((changes[0].2.clone(), changes[1].1.as_str()), (body, "/git/refs/heads/wings"));

    let web = merged(with_pull(Web::default(), json!({}))).on(Method::Delete, "/git/refs/heads/wings", reply(403, json!({})));
    let error = send(&web, &Write::Finish { pr: key(12), how }).unwrap_err();
    assert!(error.unsure() && error.to_string().contains("The pull request is merged"), "{error}");
}

#[test]
fn a_merge_that_is_not_ready_sends_nothing() {
    let complete = |web: &Web, options: MergeOptions, seen: u32| {
        send(web, &Write::Finish { pr: key(12), how: Finish::Complete { seen, options } }).unwrap_err()
    };
    let squash = || merge_with(MergeStrategy::Squash);
    let draft = with_pull(Web::default(), json!({"isDraft": true}));
    assert_eq!(complete(&draft, squash(), 2), PlanError::PrDraft.into());
    let conflict = with_pull(Web::default(), json!({"mergeable": "CONFLICTING"}));
    assert_eq!(complete(&conflict, squash(), 2), PlanError::PrConflict.into());
    let closed = with_pull(Web::default(), json!({"state": "MERGED"}));
    assert_eq!(complete(&closed, squash(), 2), PlanError::PrClosed.into());
    let web = with_pull(Web::default(), json!({"headRepository": {"nameWithOwner": "bob/rocket"}}));
    assert!(matches!(complete(&web, squash(), 1), WriteError::NewPush(_)));
    assert_eq!(complete(&web, merge_with(MergeStrategy::Rebase), 2), PlanError::Strategy(MergeStrategy::Rebase).into());
    assert!(matches!(complete(&web, MergeOptions { delete_source: true, ..squash() }, 2), WriteError::Setup(_)));
    assert!(matches!(complete(&web, MergeOptions { close_items: false, ..squash() }, 2), WriteError::Setup(_)));
    let red = Web::default().graph(NOW, repo(json!({"pullRequest": pull(12, json!({}))}))).graph(CHECKS, checks("FAILURE", json!({})));
    let WriteError::Policy(waiting) = complete(&red, squash(), 2) else { panic!() };
    assert_eq!(waiting[0].name, "CI / test");
    for web in [&draft, &conflict, &closed, &web, &red] {
        assert!(web.changes().is_empty());
    }
}

#[test]
fn auto_complete_close_and_reopen() {
    let finish = |web: &Web, how: Finish| send(web, &Write::Finish { pr: key(12), how });
    let web = with_pull(Web::default(), json!({})).graph("mutation", json!({})).on(
        Method::Patch,
        "/pulls/12",
        reply(200, json!({"number": 12, "state": "closed", "merged": false})),
    );
    let Receipt::Pr(state) = finish(&web, Finish::AutoComplete { seen: 2, options: merge_with(MergeStrategy::Squash) }).unwrap() else {
        panic!()
    };
    assert_eq!(state.auto_complete, Some(person("ana")));
    finish(&web, Finish::CancelAutoComplete).unwrap();
    let Receipt::Pr(state) = finish(&web, Finish::Abandon).unwrap() else { panic!() };
    assert_eq!(state.status, PrStatus::Abandoned);
    assert_eq!(finish(&web, Finish::Reactivate).unwrap_err(), PlanError::PrClosed.into());
    let changes = web.changes();
    assert_eq!(changes[0].2["variables"]["input"]["expectedHeadOid"], "sha2");
    assert_eq!(changes[2].2, json!({"state": "closed"}));

    let closed = with_pull(Web::default(), json!({"state": "CLOSED"})).on(
        Method::Patch,
        "/pulls/12",
        reply(200, json!({"number": 12, "state": "open"})),
    );
    finish(&closed, Finish::Reactivate).unwrap();
    assert_eq!(closed.changes()[0].2, json!({"state": "open"}));
}

#[test]
fn a_refused_mutation_says_that_nothing_was_written() {
    let refused = json!({"data": {"enablePullRequestAutoMerge": null}, "errors": [{"type": "UNPROCESSABLE", "message": "Auto merge is not allowed for this repository"}]});
    let web = with_pull(Web::default(), json!({})).graph_reply("mutation", reply(200, refused));
    let how = Finish::AutoComplete { seen: 2, options: merge_with(MergeStrategy::Squash) };
    let error = send(&web, &Write::Finish { pr: key(12), how }).unwrap_err();
    assert!(!error.unsure());
    assert!(error.to_string().contains("Auto merge is not allowed") && error.to_string().contains("Nothing was written"), "{error}");
}
