use gitlab_samples::*;
use serde_json::{Value, json};
use support::{Fake, bytes, json as reply, status};
use xtstack_core::ado_http::client::Method::{Get, Post, Put};
use xtstack_core::ado_http::read_helpers::Limits;
use xtstack_core::connectors::dispatch;
use xtstack_core::data::read_dispatch::{Data, Read};
use xtstack_core::data::write_dispatch::{Receipt, Row, Write};
use xtstack_core::data::write_edits::*;
use xtstack_core::data::write_errors::{PlanError, WriteError};
use xtstack_core::model::*;

#[path = "support/gitlab_samples.rs"]
mod gitlab_samples;
mod support;

const DIFF: &str = "@@ -1,3 +1,4 @@\n one\n-two\n+2\n+2b\n three\n";

fn diffs() -> Value {
    json!([
        {"old_path": "src/a b.rs", "new_path": "src/a b.rs", "new_file": false, "deleted_file": false, "renamed_file": false, "diff": DIFF},
        {"old_path": "logo.png", "new_path": "logo.png", "new_file": true, "deleted_file": false, "renamed_file": false, "diff": ""}
    ])
}

fn on_line(id: u64, line: u32) -> Value {
    let place = json!({
        "position_type": "text", "old_path": "src/a b.rs", "new_path": "src/a b.rs", "old_line": null, "new_line": line,
        "base_sha": "aaa0", "start_sha": "aaa1", "head_sha": "bbb2"
    });
    with(note(id, kim(), "Why?"), json!({"position": place}))
}

fn base() -> Fake {
    signed()
        .on(Get, "/merge_requests/11/versions/502", reply(json!({"state": "collected", "diffs": diffs()})))
        .on(Get, "/merge_requests/11/versions", reply(versions()))
        .on(Get, "/repository/compare?from=bbb1&to=bbb2&straight=true", reply(json!({"diffs": diffs()})))
        .on(
            Get,
            "/merge_requests/11/discussions",
            reply(json!([
                {"id": "aaaa1111", "notes": [on_line(4_294_967_300, 2), note(4_294_967_301, sam(), "Because")]},
                {"id": "cccc2222", "notes": [with(note(50, kim(), "added 1 commit"), json!({"system": true}))]}
            ])),
        )
}

fn whole() -> Fake {
    base()
        .on(Get, "/merge_requests/11/reviewers", reply(json!([{"user": sam(), "state": "approved"}])))
        .on(Get, "/merge_requests/11/approvals", reply(json!({
            "approvals_required": 2, "approvals_left": 1, "approved_by": [{"user": sam()}, {"user": {"id": 9, "username": "ola", "name": "Ola Berg"}}]
        })))
        .on(Get, "/merge_requests/11/closes_issues", reply(json!([issue(5)])))
        .on(Get, "/merge_requests/11/related_issues", reply(json!([issue(5), issue(6)])))
        .on(Get, "/merge_requests/11/commits", reply(json!([
            {"id": "c1", "author_name": "Kim Roe", "author_email": "kim@example.org", "message": "One", "authored_date": CHANGED}
        ])))
        .on(Get, "Fweb/merge_requests/11", reply(merge_request(11)))
        .on(Get, "team%2Fapps%2Fweb", reply(project(json!({}))))
}

#[test]
fn an_overview_has_votes_checks_pushes_and_issues() {
    let Ok(Data::Overview(view)) = dispatch::read(&whole(), found(), &Read::Overview(key(11))) else { panic!() };
    assert_eq!(view.notes, Vec::<String>::new());
    assert_eq!((view.pr.title.as_str(), view.head.as_str(), view.merge.as_str()), ("New login", "bbb2", "succeeded"));
    assert_eq!(view.url, "https://git.example.org/team/apps/web/-/merge_requests/11");
    let votes: Vec<(&str, Vote, bool)> = view.reviewers.iter().map(|r| (r.person.unique.as_str(), r.vote, r.me)).collect();
    assert_eq!(votes, [("sam", Vote::Approved, true), ("ola", Vote::Approved, false)]);
    let checks: Vec<(&str, CheckState, bool)> = view.checks.iter().map(|c| (c.name.as_str(), c.state, c.blocking)).collect();
    assert_eq!(checks, [("Pipeline", CheckState::Approved, true), ("Approvals: 1 of 2", CheckState::Queued, true)]);
    assert_eq!(view.iterations.iter().map(|i| (i.id, i.commit.as_str())).collect::<Vec<_>>(), [(1, "bbb1"), (2, "bbb2")]);
    assert_eq!(view.reviewed, Some(2));
    assert_eq!(view.items.iter().map(|i| i.id).collect::<Vec<_>>(), [5, 6]);
    assert_eq!(view.strategies, [MergeStrategy::NoFastForward, MergeStrategy::Squash]);
    assert_eq!(view.threads.len(), 1, "what GitLab notes itself is no thread");
    let thread = &view.threads[0];
    assert_eq!((thread.id, thread.first, thread.status), (4, Some(2), ThreadStatus::Active));
    assert_eq!(thread.comments.iter().map(|c| (c.id, c.parent, c.mine)).collect::<Vec<_>>(), [(4, 0, false), (5, 4, true)]);
}

fn listed(fake: &Fake) -> PullRequest {
    let Ok(Data::Overview(view)) = dispatch::read(fake, found(), &Read::Overview(key(11))) else { panic!() };
    view.pr.clone()
}

#[test]
fn a_diff_reads_both_sides_at_the_commits_of_the_version() {
    let fake = with_files();
    let pr = listed(&whole());
    let detail = dispatch::pr_detail(&fake, found(), &pr, Limits::default()).unwrap();
    assert_eq!((detail.from, detail.seen, detail.pr.open_threads), (0, 2, 1));
    assert_eq!((detail.files[0].path.as_str(), detail.files[0].old_text.as_str()), ("src/a b.rs", "one\ntwo\nthree\n"));
    assert_eq!(detail.files[0].new_text, "one\n2\n2b\nthree\n");
    assert_eq!(detail.errors, ["logo.png: binary file, not shown"]);
    let compare = |from, to| dispatch::read(&fake, found(), &Read::Compare { pr: Box::new(pr.clone()), from, to });
    let Ok(Data::Compare(two)) = compare(1, 2) else { panic!() };
    assert_eq!((two.files[0].old_text.as_str(), two.from, two.seen), ("one\n2\nthree\n", 1, 2));
    assert_eq!(compare(2, 2).err().as_deref(), Some("Choose an older iteration on the left."));
}

/// The route of the project in `whole` would also answer for the files, so it is not here.
fn with_files() -> Fake {
    base()
        .on(Get, "/repository/files/src%2Fa%20b.rs/raw?ref=aaa0", bytes(b"one\ntwo\nthree\n"))
        .on(Get, "/repository/files/src%2Fa%20b.rs/raw?ref=bbb1", bytes(b"one\n2\nthree\n"))
        .on(Get, "/repository/files/src%2Fa%20b.rs/raw?ref=bbb2", bytes(b"one\n2\n2b\nthree\n"))
        .on(Get, "/repository/files/logo.png/raw?ref=bbb2", bytes(b"\0\x01"))
}

#[test]
fn branches_pipelines_and_people_come_from_the_project() {
    let fake = signed()
        .on(Get, "/repository/branches?search=log", reply(json!([{"name": "login", "commit": {"id": "bbb2"}}])))
        .on(
            Get,
            "/merge_requests/11/pipelines",
            reply(json!([
                {"id": 5_000_000_001_u64, "iid": 88, "status": "failed", "updated_at": CHANGED, "web_url": "https://git.example.org/p/1"},
                {"id": 5_000_000_002_u64, "iid": 89, "status": "running", "web_url": "https://git.example.org/p/2"}
            ])),
        )
        .on(Get, "/merge_requests/12/commits", reply(json!([])));
    let Ok(Data::Branches(branches)) =
        dispatch::read(&fake, found(), &Read::Branches { place: place(), repo: "web".into(), wanted: "log".into() })
    else {
        panic!()
    };
    assert_eq!(branches[0].name, "login");
    let Ok(Data::Builds(builds)) = dispatch::read(&fake, found(), &Read::Builds(key(11))) else { panic!() };
    let rows: Vec<_> = builds.iter().map(|b| (b.number.as_str(), b.status.as_str(), b.result.as_str())).collect();
    assert_eq!(rows, [("88", "completed", "failed"), ("89", "inProgress", "")]);
    let Ok(Data::Contributors(all)) = dispatch::read(&fake, found(), &Read::Contributors(vec![key(12), key(13)])) else { panic!() };
    assert_eq!(all[0].1, Ok(None));
    assert!(all[1].1.is_err());
}

fn review(notes: Vec<Note>, vote: Option<Vote>, seen: u32) -> Review {
    Review { pr: key(11), seen, compared_from: None, notes, vote, before: None }
}

fn lines(side: Side, first: u32, last: u32) -> Note {
    Note { target: NoteTarget::Lines { path: "src/a b.rs".into(), side, first, last, last_width: 3 }, text: "Rename this".into() }
}

#[test]
fn a_review_puts_comments_on_lines_and_then_votes() {
    let fake = whole().on(Post, "/merge_requests/11/discussions/aaaa1111/notes", reply(note(60, sam(), "Yes"))).on(
        Post,
        "/merge_requests/11/discussions",
        reply(json!({"id": "dddd", "notes": [note(61, sam(), "x")]})),
    );
    let notes = vec![
        lines(Side::New, 2, 3),
        lines(Side::Old, 3, 3),
        Note { target: NoteTarget::File("logo.png".into()), text: "Smaller?".into() },
        Note { target: NoteTarget::Reply(4), text: "/merge".into() },
    ];
    let Ok(Receipt::Review(report)) = write(&fake, &Write::Review(review(notes, Some(Vote::Approved), 2))) else { panic!() };
    assert!(report.complete(), "{report:?}");
    let changes = sent(&fake);
    assert_eq!(changes.len(), 4, "the vote was there already: {changes:?}");
    let place = &changes[0].2["position"];
    assert_eq!((&place["base_sha"], &place["start_sha"], &place["head_sha"]), (&json!("aaa0"), &json!("aaa1"), &json!("bbb2")));
    assert_eq!((&place["new_line"], place.get("old_line")), (&json!(3), None));
    assert_eq!(place["line_range"]["start"], json!({"type": "new", "old_line": null, "new_line": 2}));
    let same = &changes[1].2["position"];
    assert_eq!((&same["old_line"], &same["new_line"]), (&json!(3), &json!(4)), "a line that did not change has two numbers");
    assert_eq!(changes[2].2["position"]["position_type"], "file");
    assert_eq!(changes[3], (Post, "/merge_requests/11/discussions/aaaa1111/notes".to_owned(), json!({"body": "\\/merge"})));
}

#[test]
fn a_review_of_an_old_push_is_not_sent() {
    let fake = whole();
    let error = write(&fake, &Write::Review(review(vec![lines(Side::New, 2, 2)], Some(Vote::Approved), 1))).unwrap_err();
    let WriteError::NewPush(push) = error else { panic!("{error:?}") };
    assert_eq!((push.seen, push.latest, push.pushed.len()), (1, 2, 1));
    let elsewhere = Note { target: NoteTarget::File("src/other.rs".into()), text: "x".into() };
    let error = write(&fake, &Write::Review(review(vec![lines(Side::New, 2, 2), elsewhere], None, 2))).unwrap_err();
    assert_eq!(error, PlanError::NoFile("src/other.rs".into()).into());
    assert!(sent(&fake).is_empty());
}

#[test]
fn a_comment_that_got_lost_is_looked_for_before_it_is_sent_again() {
    let fake = whole().on(Post, "/merge_requests/11/discussions", status(502));
    let asked = review(vec![lines(Side::New, 2, 2)], Some(Vote::NoVote), 2);
    let Ok(Receipt::Review(report)) = write(&fake, &Write::Review(asked.clone())) else { panic!() };
    assert!(matches!((&report.notes[0], &report.vote), (Row::Unsure(_), Some(Row::NotSent))));

    let there = with(on_line(70, 2), json!({"author": sam(), "body": "Rename this"}));
    let fake = signed()
        .on(Get, "/merge_requests/11/versions/502", reply(json!({"diffs": diffs()})))
        .on(Get, "/merge_requests/11/versions", reply(versions()))
        .on(Get, "/merge_requests/11/discussions", reply(json!([{"id": "eeee", "notes": [there]}])))
        .on(Get, "Fweb/merge_requests/11", reply(merge_request(11)));
    let again = Review { vote: None, before: Some(report), ..asked };
    let Ok(Receipt::Review(report)) = write(&fake, &Write::Review(again)) else { panic!() };
    assert_eq!(report.notes[0].done(), Some(&70));
    assert!(sent(&fake).is_empty());
}

fn voting(state: &str) -> Fake {
    let approved = if state == "approved" { json!([{"user": sam()}]) } else { json!([]) };
    base()
        .on(Get, "/merge_requests/11/reviewers", reply(json!([{"user": sam(), "state": state}])))
        .on(Get, "/merge_requests/11/approvals", reply(json!({ "approved_by": approved })))
        .on(Get, "Fweb/merge_requests/11", reply(merge_request(11)))
}

#[test]
fn votes_are_approvals_and_requests_for_changes() {
    let vote = |fake: &Fake, vote| write(fake, &Write::Vote { pr: key(11), seen: 2, vote });
    let fake = voting("unreviewed").on(Post, "/merge_requests/11/approve", reply(json!({})));
    assert_eq!(vote(&fake, Vote::Approved), Ok(Receipt::Vote(Vote::Approved)));
    assert_eq!(sent(&fake), [(Post, "/merge_requests/11/approve".to_owned(), json!({"sha": "bbb2"}))]);

    let fake = voting("approved").on(Post, "/merge_requests/11/unapprove", reply(json!({})));
    assert_eq!(vote(&fake, Vote::NoVote), Ok(Receipt::Vote(Vote::NoVote)));

    let answer = |errors: Value| reply(json!({"data": {"mergeRequestRequestChanges": {"errors": errors}}}));
    let fake = voting("unreviewed").on(Post, "https://git.example.org/api/graphql", answer(json!([])));
    assert_eq!(vote(&fake, Vote::Waiting), Ok(Receipt::Vote(Vote::Waiting)));
    assert_eq!(sent(&fake)[0].2["variables"], json!({"path": "team/apps/web", "iid": "11"}));
    let fake = voting("unreviewed").on(Post, "/api/graphql", answer(json!(["Reviewer not found"])));
    assert!(vote(&fake, Vote::Waiting).unwrap_err().to_string().contains("Reviewer not found"), "it answers 200 when it refuses");

    let fake = voting("unreviewed");
    for other in [Vote::Rejected, Vote::ApprovedWithSuggestions] {
        assert!(matches!(vote(&fake, other), Err(WriteError::Setup(_))));
    }
    assert!(sent(&fake).is_empty());
}

#[test]
fn a_thread_is_resolved_by_its_long_name() {
    let fake = whole().on(Put, "/merge_requests/11/discussions/aaaa1111", reply(json!({})));
    let set = |status| write(&fake, &Write::Thread { pr: key(11), thread: 4, status });
    assert_eq!(set(ThreadStatus::Fixed), Ok(Receipt::Thread(ThreadStatus::Fixed)));
    assert_eq!(set(ThreadStatus::Active), Ok(Receipt::Thread(ThreadStatus::Active)));
    assert!(matches!(set(ThreadStatus::WontFix), Err(WriteError::Setup(_))));
    assert_eq!(sent(&fake), [(Put, "/merge_requests/11/discussions/aaaa1111".to_owned(), json!({"resolved": true}))]);
}

fn state(receipt: Result<Receipt, WriteError>) -> xtstack_core::data::write_dispatch::PrState {
    match receipt {
        Ok(Receipt::Pr(state)) => state,
        other => panic!("{other:?}"),
    }
}

fn person(id: &str, name: &str) -> Person {
    Person { id: id.into(), name: name.into(), unique: name.to_lowercase() }
}

#[test]
fn a_merge_request_is_created_and_edited() {
    let fake = signed().on(Post, "Fweb/merge_requests", reply(with(merge_request(30), json!({"draft": true}))));
    let new = NewPr {
        place: place(),
        repo: "web".into(),
        source: "refs/heads/login".into(),
        target: "main".into(),
        title: "New login".into(),
        description: "Why\n/merge".into(),
        draft: true,
        reviewers: vec![(person("8", "Kim"), false)],
        items: vec![5],
    };
    let made = state(write(&fake, &Write::CreatePr(new.clone())));
    assert_eq!((made.id, made.draft), (30, true));
    let expected = json!({
        "source_branch": "login", "target_branch": "main", "title": "Draft: New login",
        "description": "Why\n\\/merge\n\nRelated to #5", "reviewer_ids": [8]
    });
    assert_eq!(sent(&fake), [(Post, "/merge_requests".to_owned(), expected)]);
    let required = NewPr { reviewers: vec![(person("8", "Kim"), true)], ..new };
    assert!(matches!(write(&fake, &Write::CreatePr(required)), Err(WriteError::Setup(_))));

    let swap = |old: &str, new: &str| Some(Swap { old: old.into(), new: new.into() });
    let fake = signed().on(Get, "Fweb/merge_requests/11", reply(with(merge_request(11), json!({"draft": true, "lock_version": 3})))).on(
        Put,
        "Fweb/merge_requests/11",
        reply(merge_request(11)),
    );
    let edit = PrEdit { title: swap("New login", "Better login"), draft: Some(false), ..PrEdit::default() };
    state(write(&fake, &Write::EditPr { pr: key(11), edit }));
    assert_eq!(sent(&fake)[0].2, json!({"title": "Better login", "lock_version": 3}));
    let edit = PrEdit { description: swap("Other", "New"), ..PrEdit::default() };
    assert_eq!(write(&fake, &Write::EditPr { pr: key(11), edit }), Err(PlanError::Changed("description").into()));
}

#[test]
fn a_reviewer_joins_the_others_or_the_answer_says_why_not() {
    let open = || signed().on(Get, "Fweb/merge_requests/11", reply(merge_request(11)));
    let add = Write::AddReviewer { pr: key(11), person: person("8", "Kim"), required: false };
    let fake = open().on(Put, "Fweb/merge_requests/11", reply(with(merge_request(11), json!({"reviewers": [sam(), kim()]}))));
    state(write(&fake, &add));
    assert_eq!(sent(&fake)[0].2, json!({"reviewer_ids": [7, 8]}));
    let fake = open().on(Put, "Fweb/merge_requests/11", reply(merge_request(11)));
    assert!(matches!(write(&fake, &add), Err(WriteError::Setup(_))), "the free edition keeps one reviewer");
    state(write(&fake, &Write::RemoveReviewer { pr: key(11), person: person("7", "Sam") }));
    assert_eq!(sent(&fake)[1].2, json!({"reviewer_ids": [0]}));
}

#[test]
fn an_issue_is_linked_in_the_description() {
    let spot = |id| Spot { place: place(), id };
    let words = json!({"description": "Text\n\nCloses #5"});
    let fake = signed()
        .on(Get, "/merge_requests/11/closes_issues", reply(json!([issue(5)])))
        .on(Get, "/merge_requests/11/related_issues", reply(json!([])))
        .on(Get, "Fweb/merge_requests/11", reply(with(merge_request(11), words)))
        .on(Put, "Fweb/merge_requests/11", reply(merge_request(11)));
    let change = Write::LinkItems { pr: key(11), add: vec![spot(5), spot(6)], remove: vec![spot(5)], before: Vec::new() };
    let Ok(Receipt::Links(rows)) = write(&fake, &change) else { panic!() };
    assert_eq!(rows, [Row::Done(5), Row::Done(6), Row::Done(5)]);
    let bodies: Vec<Value> = sent(&fake).into_iter().map(|s| s.2["description"].clone()).collect();
    assert_eq!(bodies, [json!("Text\n\nCloses #5\n\nRelated to #6"), json!("Text")]);
}

fn merging(change: Value, settings: Value) -> Fake {
    base()
        .on(Get, "/merge_requests/11/closes_issues", reply(json!([])))
        .on(Get, "/merge_requests/11/related_issues", reply(json!([])))
        .on(Get, "/merge_requests/11/approvals", reply(json!({"approved_by": []})))
        .on(Get, "Fweb/merge_requests/11", reply(with(merge_request(11), change)))
        .on(Get, "team%2Fapps%2Fweb", reply(project(settings)))
        .on(Put, "/merge_requests/11/merge", reply(with(merge_request(11), json!({"state": "merged"}))))
}

fn options(strategy: MergeStrategy) -> MergeOptions {
    MergeOptions { strategy, delete_source: true, close_items: false, message: Some("Login".into()) }
}

fn complete(fake: &Fake, options: MergeOptions) -> Result<Receipt, WriteError> {
    write(fake, &Write::Finish { pr: key(11), how: Finish::Complete { seen: 2, options } })
}

#[test]
fn a_merge_names_the_commit_that_was_read() {
    let fake = merging(json!({}), json!({}));
    assert_eq!(state(complete(&fake, options(MergeStrategy::Squash))).status, PrStatus::Completed);
    let body = json!({"sha": "bbb2", "squash": true, "should_remove_source_branch": true, "squash_commit_message": "Login"});
    assert_eq!(sent(&fake), [(Put, "/merge_requests/11/merge".to_owned(), body)]);

    let fake = merging(json!({}), json!({}));
    let how = Finish::AutoComplete { seen: 2, options: options(MergeStrategy::NoFastForward) };
    state(write(&fake, &Write::Finish { pr: key(11), how }));
    let body = &sent(&fake)[0].2;
    assert_eq!((&body["auto_merge"], &body["merge_when_pipeline_succeeds"]), (&json!(true), &json!(true)));
}

#[test]
fn a_merge_that_is_not_allowed_sends_nothing() {
    let failed = json!({"head_pipeline": {"id": 1, "status": "failed"}});
    let plain = || options(MergeStrategy::NoFastForward);
    for (change, settings, wanted) in [
        (json!({"draft": true}), json!({}), "draft"),
        (json!({"has_conflicts": true}), json!({}), "conflicts"),
        (json!({"state": "closed"}), json!({}), "right state"),
        (json!({}), json!({"merge_method": "ff"}), "merge type"),
        (failed, json!({}), "Pipeline"),
        (json!({"detailed_merge_status": "not_approved"}), json!({}), "Approvals"),
    ] {
        let fake = merging(change, settings);
        let error = complete(&fake, plain()).unwrap_err().to_string();
        assert!(error.contains(wanted), "{wanted}: {error}");
        assert!(sent(&fake).is_empty());
    }
}

#[test]
fn a_merge_that_closes_issues_must_be_chosen() {
    let fake = whole();
    let done = with(merge_request(11), json!({"state": "merged"}));
    let fake = fake.on(Put, "/merge_requests/11/merge", reply(done));
    let error = complete(&fake, options(MergeStrategy::NoFastForward)).unwrap_err().to_string();
    assert!(error.contains("the merge closes #5"), "{error}");
    let both = MergeOptions { close_items: true, ..options(MergeStrategy::NoFastForward) };
    let error = complete(&fake, both).unwrap_err().to_string();
    assert!(error.contains("does not close #6"), "{error}");
    assert!(sent(&fake).is_empty());
}

#[test]
fn auto_merge_is_cancelled_and_a_merge_request_is_closed_and_opened() {
    let auto = json!({"merge_when_pipeline_succeeds": true});
    let finish = |fake: &Fake, how| write(fake, &Write::Finish { pr: key(11), how });
    let cancel = "/merge_requests/11/cancel_merge_when_pipeline_succeeds";
    let fake = signed()
        .on(Get, "Fweb/merge_requests/11", reply(with(merge_request(11), auto.clone())))
        .on(Get, "Fweb/merge_requests/11", reply(merge_request(11)))
        .on(Post, cancel, reply(json!({"status": "success"})));
    assert_eq!(state(finish(&fake, Finish::CancelAutoComplete)).auto_complete, None);
    let fake = signed().on(Get, "Fweb/merge_requests/11", reply(with(merge_request(11), auto))).on(
        Post,
        cancel,
        reply(json!({"status": "error", "message": "Too late"})),
    );
    assert!(finish(&fake, Finish::CancelAutoComplete).unwrap_err().to_string().contains("Too late"));

    let closed = || reply(with(merge_request(11), json!({"state": "closed"})));
    let fake = signed().on(Get, "Fweb/merge_requests/11", reply(merge_request(11))).on(Put, "Fweb/merge_requests/11", closed());
    assert_eq!(state(finish(&fake, Finish::Abandon)).status, PrStatus::Abandoned);
    let fake = signed().on(Get, "Fweb/merge_requests/11", closed()).on(Put, "Fweb/merge_requests/11", reply(merge_request(11)));
    assert_eq!(state(finish(&fake, Finish::Reactivate)).status, PrStatus::Active);
    assert_eq!(sent(&fake)[0].2, json!({"state_event": "reopen"}));
}
