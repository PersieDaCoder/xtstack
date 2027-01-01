use serde_json::{Value, json};
use support::{Fake, identity, json as reply, status};
use xtstack_core::accounts::credentials::{Connection, Import, Secret};
use xtstack_core::ado_http::client::Method;
use xtstack_core::dates::{Day, iso, millis};
use xtstack_core::home::home_data::*;
use xtstack_core::home::home_events::*;
use xtstack_core::home::home_schedule::*;
use xtstack_core::home::home_view_model::*;
use xtstack_core::home::read_home::{HomeAsk, load_home_with};
use xtstack_core::model::*;

mod support;

const START: &str = "2026-03-10T08:00:00Z";
const MIN: i64 = 60_000;

fn t(minutes: i64) -> String {
    iso(millis(START).unwrap() + minutes * MIN)
}

fn lens(minutes: i64) -> Lens {
    Lens {
        now: millis(START).unwrap() + minutes * MIN,
        day_start: millis("2026-03-10").unwrap(),
        today: Day::new(2026, 3, 10).unwrap(),
        project: None,
        focus: None,
        switches: Switches::default(),
    }
}

fn person(id: &str) -> Person {
    Person { id: id.into(), name: id.into(), unique: format!("{id}@x.com") }
}

fn pr(id: u32, mine: bool) -> PrWatch {
    PrWatch {
        pr: PullRequest {
            org: "contoso".into(),
            project: "Alpha".into(),
            repo: "web".into(),
            account: "a@x.com".into(),
            id,
            title: format!("Title {id}"),
            author: "Cara".into(),
            source_branch: "f".into(),
            target_branch: "develop".into(),
            created: t(-6000),
            updated: t(-3600),
            status: PrStatus::Active,
            draft: false,
            auto_complete: false,
            my_vote: None,
            required: false,
            conflicts: false,
            open_threads: 0,
            threads_loaded: true,
            main_contributor: String::new(),
            main_contributor_commits: 0,
            contributors_loaded: true,
        },
        status: PrStatus::Active,
        creator: "cara".into(),
        repo_id: "repo-1".into(),
        project_id: "proj-1".into(),
        head: "abc".into(),
        mine,
        auto_complete: true,
        reviewers: Vec::new(),
        checks: Some(Vec::new()),
        threads: Some(Vec::new()),
        my_last: None,
        pushed: None,
        closed: None,
    }
}

fn reviewer(required: bool, vote: Vote) -> Reviewer {
    Reviewer { person: person("me"), vote, required, declined: false, me: true }
}

fn said(author: &str, minutes: i64) -> PrComment {
    PrComment { id: 1, parent: 0, author: person(author), body: "words".into(), when: t(minutes), mine: author == "me" }
}

fn thread(id: u32, status: ThreadStatus, comments: Vec<PrComment>) -> PrThread {
    let updated = comments.last().unwrap().when.clone();
    PrThread { id, path: None, side: Side::New, first: None, last: None, status, updated, comments }
}

fn check(state: CheckState, blocking: bool) -> Check {
    Check { id: "e1".into(), name: "Build".into(), state, blocking, build: None, url: None }
}

fn item(id: u32) -> ItemWatch {
    ItemWatch {
        item: WorkItem {
            org: "contoso".into(),
            project: "Alpha".into(),
            account: "a@x.com".into(),
            id,
            rev: 1,
            kind: "Task".into(),
            title: format!("Item {id}"),
            state: "Active".into(),
            assigned_to: "Ann".into(),
            iteration: "Alpha\\S1".into(),
            area: "Alpha".into(),
            tags: String::new(),
            priority: None,
            created: t(-9000),
            changed: t(-9000),
            description_html: String::new(),
            acceptance_html: String::new(),
            remaining_work: Hours::parse("2"),
            original_estimate: Hours::parse("4"),
            start_date: Some("2026-03-09".into()),
            finish_date: Some("2026-03-12".into()),
        },
        category: "InProgress".into(),
        comments: 0,
        others: None,
        prs: Some(Vec::new()),
        screenshot: None,
        done: None,
        changed_by: None,
    }
}

fn linked(id: u32, status: Option<PrStatus>) -> LinkedPr {
    LinkedPr { org: "contoso".into(), id, status, closed: None }
}

fn data(prs: Vec<PrWatch>, items: Vec<ItemWatch>) -> HomeData {
    HomeData {
        prs,
        items,
        sources: vec![Source { org: "contoso".into(), accounts: vec!["a@x.com".into()], state: SourceState::Ok }],
        ..HomeData::default()
    }
}

fn first(data: &HomeData) -> Marks {
    let look = look(data, &Marks::default(), &lens(0));
    assert_eq!(look.events, []);
    assert_eq!(look.view.fresh, 0);
    look.marks
}

fn texts(look: &Look) -> Vec<(EventKind, &str)> {
    look.events.iter().map(|e| (e.kind, e.text.as_str())).collect()
}

fn rows(view: &HomeView, kind: GroupKind) -> Vec<(String, String)> {
    view.groups.iter().filter(|g| g.kind == kind).flat_map(|g| &g.rows).map(|r| (r.name.clone(), r.reason.text())).collect()
}

fn row(name: &str, reason: &str) -> (String, String) {
    (name.into(), reason.into())
}

#[test]
fn the_first_run_only_saves_marks() {
    let mut mine = pr(1, true);
    mine.threads = Some(vec![thread(1, ThreadStatus::Active, vec![said("bob", -10)])]);
    mine.checks = Some(vec![check(CheckState::Rejected, true)]);
    mine.pr.conflicts = true;
    let mut asked = pr(2, false);
    asked.reviewers = vec![reviewer(true, Vote::NoVote)];
    let mut answered = pr(3, false);
    (answered.my_last, answered.pushed) = (Some(t(-100)), Some(t(-50)));
    let mut merged = pr(4, true);
    (merged.status, merged.closed) = (PrStatus::Completed, Some(t(-5)));
    let all = data(vec![mine, asked, answered, merged], vec![item(9)]);
    let marks = first(&all);
    assert_eq!(look(&all, &marks, &lens(2)).events, []);
    let text = serde_json::to_string(&marks).unwrap();
    assert!(!text.contains("words") && !text.contains("Title") && !text.contains("Item 9"), "{text}");
    assert_eq!(serde_json::from_str::<Marks>(&text).unwrap(), marks);
}

#[test]
fn an_organization_that_comes_back_sends_no_flood() {
    let mut empty = data(Vec::new(), Vec::new());
    empty.sources[0].state = SourceState::Failed("down".into());
    let marks = look(&empty, &Marks::default(), &lens(0)).marks;
    let mut asked = pr(2, false);
    asked.reviewers = vec![reviewer(true, Vote::NoVote)];
    let back = look(&data(vec![asked], vec![item(9)]), &marks, &lens(5));
    assert_eq!(back.events, []);
    assert_eq!(rows(&back.view, GroupKind::News), []);
}

#[test]
fn n1_counts_new_comments_of_other_people_and_reopened_threads() {
    let mut mine = pr(1, true);
    mine.threads =
        Some(vec![thread(1, ThreadStatus::Active, vec![said("bob", -10)]), thread(2, ThreadStatus::Fixed, vec![said("bob", -9)])]);
    let marks = first(&data(vec![mine.clone()], Vec::new()));
    let mut own = mine.clone();
    own.threads.as_mut().unwrap()[0].comments.push(said("me", 1));
    assert_eq!(look(&data(vec![own], Vec::new()), &marks, &lens(2)).events, []);

    let threads = mine.threads.as_mut().unwrap();
    threads[0].comments.extend([said("bob", 1), said("cara", 2)]);
    threads[1].status = ThreadStatus::Active;
    let now = data(vec![mine], Vec::new());
    let next = look(&now, &marks, &lens(3));
    assert_eq!(texts(&next), [(EventKind::Comments, "3 new comments on web 1")]);
    assert_eq!(next.events[0].thread, Some(1));
    assert_eq!(rows(&next.view, GroupKind::MyPrs), [row("web 1", "3 new comments")]);
    assert_eq!((next.view.need_you, next.view.fresh), (1, 1));
    let again = look(&now, &next.marks, &lens(30));
    assert_eq!(again.events, []);
    assert_eq!(again.view.need_you, 1);
    let mut marks = again.marks;
    marks.opened_pr(&now, &now.prs[0].pr.key());
    assert_eq!(rows(&view(&now, &marks, &lens(31)), GroupKind::MyPrs), []);
}

#[test]
fn n2_tells_a_failed_blocking_check_and_a_conflict_once() {
    let mut mine = pr(1, true);
    mine.checks = Some(vec![check(CheckState::Running, true)]);
    let marks = first(&data(vec![mine.clone()], Vec::new()));
    let mut optional = mine.clone();
    optional.checks = Some(vec![check(CheckState::Rejected, false)]);
    assert_eq!(look(&data(vec![optional], Vec::new()), &marks, &lens(2)).events, []);
    for state in [CheckState::Rejected, CheckState::Broken] {
        let mut bad = mine.clone();
        bad.checks = Some(vec![check(state, true)]);
        let next = look(&data(vec![bad.clone()], Vec::new()), &marks, &lens(2));
        assert_eq!(texts(&next), [(EventKind::CheckFailed, "Check failed: Build")]);
        assert_eq!(next.events[0].detail, "web 1");
        assert_eq!(rows(&next.view, GroupKind::MyPrs), [row("web 1", "Build failed")]);
        assert_eq!(look(&data(vec![bad], Vec::new()), &next.marks, &lens(20)).events, []);
    }
    mine.pr.conflicts = true;
    let next = look(&data(vec![mine], Vec::new()), &marks, &lens(2));
    assert_eq!(texts(&next), [(EventKind::CheckFailed, "Merge conflict")]);
}

#[test]
fn a_pull_request_names_its_check_state() {
    let build = |state, blocking| Check { build: Some(4), ..check(state, blocking) };
    let state = |checks: Option<Vec<Check>>| PrWatch { checks, ..pr(1, false) }.check_state();
    assert_eq!(state(None), None);
    assert_eq!(state(Some(vec![build(CheckState::Approved, true), build(CheckState::Rejected, false)])), None);
    assert_eq!(state(Some(vec![check(CheckState::Running, true)])), None);
    assert_eq!(state(Some(vec![build(CheckState::Running, true)])), Some("Checks running"));
    assert_eq!(state(Some(vec![build(CheckState::Queued, true)])), Some("Checks queued"));
    assert_eq!(state(Some(vec![build(CheckState::Running, true), build(CheckState::Broken, true)])), Some("Checks failed"));
}

#[test]
fn n3_waits_for_the_last_pull_request_of_an_item() {
    let done = |id: u32| PrWatch { status: PrStatus::Completed, closed: Some(t(1)), ..pr(id, true) };
    let links = |a: PrStatus, b: PrStatus| ItemWatch { prs: Some(vec![linked(1, Some(a)), linked(2, Some(b))]), ..item(45) };
    let marks = first(&data(vec![pr(1, true), pr(2, true), pr(3, true)], vec![links(PrStatus::Active, PrStatus::Active)]));
    let half = look(&data(vec![done(1), pr(2, true), done(3)], vec![links(PrStatus::Completed, PrStatus::Active)]), &marks, &lens(2));
    assert_eq!(texts(&half), [(EventKind::Merged, "Merged: web 3")]);
    let all = data(vec![done(1), done(2), done(3)], vec![links(PrStatus::Completed, PrStatus::Completed)]);
    let last = look(&all, &half.marks, &lens(4));
    assert_eq!(texts(&last), [(EventKind::Merged, "Merged: 2 of 2 PRs of 45")]);
    assert_eq!(look(&all, &last.marks, &lens(40)).events, []);
    let both = look(&all, &marks, &lens(4));
    assert_eq!(texts(&both), [(EventKind::Merged, "Merged: 2 of 2 PRs of 45"), (EventKind::Merged, "Merged: web 3")]);
    assert_eq!(rows(&both.view, GroupKind::DoneToday).len(), 3);
}

#[test]
fn n4_asks_only_for_a_required_review_that_is_new() {
    let marks = first(&data(Vec::new(), Vec::new()));
    let with = |required: bool, vote: Vote, draft: bool, mine: bool| {
        let mut watch = pr(5, mine);
        watch.reviewers = vec![reviewer(required, vote)];
        watch.pr.draft = draft;
        look(&data(vec![watch], Vec::new()), &marks, &lens(2))
    };
    let next = with(true, Vote::NoVote, false, false);
    assert_eq!(texts(&next), [(EventKind::ReviewNeeded, "Review needed: web 5")]);
    assert_eq!(rows(&next.view, GroupKind::ToReview), [row("web 5", "Required")]);
    let optional = with(false, Vote::NoVote, false, false);
    assert_eq!((optional.events.len(), rows(&optional.view, GroupKind::ToReview)), (0, vec![row("web 5", "Optional")]));
    assert_eq!(optional.view.need_you, 0);
    for quiet in [with(true, Vote::Approved, false, false), with(true, Vote::NoVote, true, false), with(true, Vote::NoVote, false, true)] {
        assert_eq!(quiet.events, []);
        assert_eq!(rows(&quiet.view, GroupKind::ToReview), []);
    }
}

#[test]
fn n5_follows_the_author_after_my_vote_or_comment() {
    let mut voted = pr(6, false);
    voted.reviewers = vec![reviewer(true, Vote::Waiting)];
    voted.my_last = Some(t(-60));
    voted.threads = Some(vec![thread(1, ThreadStatus::Active, vec![said("me", -60)])]);
    let marks = first(&data(vec![voted.clone()], Vec::new()));
    let mut pushed = voted.clone();
    pushed.pushed = Some(t(1));
    let mut replied = voted.clone();
    replied.threads.as_mut().unwrap()[0].comments.push(said("cara", 1));
    let mut resolved = voted.clone();
    let moved = &mut resolved.threads.as_mut().unwrap()[0];
    (moved.status, moved.updated) = (ThreadStatus::Fixed, t(1));
    for watch in [pushed.clone(), replied, resolved] {
        let next = look(&data(vec![watch.clone()], Vec::new()), &marks, &lens(2));
        assert_eq!(texts(&next), [(EventKind::AuthorAnswered, "Author answered: web 6")]);
        assert_eq!(rows(&next.view, GroupKind::ToReview), [row("web 6", "Author answered")]);
        assert_eq!(look(&data(vec![watch], Vec::new()), &next.marks, &lens(20)).events, []);
    }
    let mut other = voted.clone();
    other.threads.as_mut().unwrap()[0].comments.push(said("bob", 1));
    assert_eq!(look(&data(vec![other], Vec::new()), &marks, &lens(2)).events, []);
    let mut acted = marks.clone();
    acted.acted_on_pr(&pushed.pr.key(), lens(2).now);
    assert_eq!(rows(&look(&data(vec![pushed], Vec::new()), &acted, &lens(3)).view, GroupKind::ToReview), []);
}

#[test]
fn one_message_per_pull_request_in_ten_minutes_with_the_whole_count() {
    let mut mine = pr(1, true);
    let marks = first(&data(vec![mine.clone()], Vec::new()));
    mine.threads = Some(vec![thread(1, ThreadStatus::Active, vec![said("bob", 1)])]);
    let one = look(&data(vec![mine.clone()], Vec::new()), &marks, &lens(2));
    assert_eq!(texts(&one), [(EventKind::Comments, "1 new comment on web 1")]);
    mine.threads.as_mut().unwrap()[0].comments.extend([said("bob", 3), said("bob", 5)]);
    let two = look(&data(vec![mine.clone()], Vec::new()), &one.marks, &lens(6));
    assert_eq!(two.events, []);
    let three = look(&data(vec![mine.clone()], Vec::new()), &two.marks, &lens(13));
    assert_eq!(texts(&three), [(EventKind::Comments, "2 new comments on web 1")]);
    let focused = Lens { focus: Some(mine.pr.key()), ..lens(2) };
    let quiet = look(&data(vec![mine.clone()], Vec::new()), &marks, &focused);
    assert_eq!((quiet.events.len(), quiet.view.need_you), (0, 0));
    let off = Lens { switches: Switches { comments: false, ..Switches::default() }, ..lens(2) };
    let off = look(&data(vec![mine], Vec::new()), &marks, &off);
    assert_eq!((off.events.len(), off.view.need_you), (0, 1));
}

#[test]
fn h1_shows_ready_without_auto_complete_and_counts_the_idle() {
    let mut ready = pr(1, true);
    (ready.auto_complete, ready.checks) = (false, Some(vec![check(CheckState::Approved, true), check(CheckState::Rejected, false)]));
    let mut waiting = pr(2, true);
    (waiting.auto_complete, waiting.checks) = (false, Some(vec![check(CheckState::Queued, true)]));
    let mut unread = pr(3, true);
    (unread.auto_complete, unread.checks) = (false, None);
    let view = look(&data(vec![ready, waiting, unread, pr(4, true)], Vec::new()), &Marks::default(), &lens(0)).view;
    assert_eq!(rows(&view, GroupKind::MyPrs), [row("web 1", "Ready, no auto")]);
    assert_eq!((view.groups[0].idle, view.need_you), (3, 0));
}

#[test]
fn h3_needs_every_link_read_and_merged() {
    let with = |state: &str, category: &str, prs: Option<Vec<LinkedPr>>| {
        let mut watch = item(45);
        (watch.item.state, watch.category, watch.prs, watch.screenshot) = (state.into(), category.into(), prs, Some(false));
        rows(&look(&data(Vec::new(), vec![watch]), &Marks::default(), &lens(0)).view, GroupKind::StillOpen)
    };
    let done = || linked(1, Some(PrStatus::Completed));
    assert_eq!(with("Active", "InProgress", Some(vec![done(), done()])), [row("45", "2 PRs merged")]);
    for (state, category, prs) in [
        ("Active", "InProgress", None),
        ("Active", "InProgress", Some(vec![])),
        ("Active", "InProgress", Some(vec![done(), linked(2, None)])),
        ("Active", "InProgress", Some(vec![done(), linked(2, Some(PrStatus::Active))])),
        ("Closed", "Completed", Some(vec![done()])),
        ("Resolved", "Resolved", Some(vec![done()])),
        ("Ready For Testing", "InProgress", Some(vec![done()])),
        ("Deploy", "InProgress", Some(vec![done()])),
    ] {
        assert_eq!(with(state, category, prs), [], "{state}");
    }
}

#[test]
fn h4_lists_gaps_of_the_current_sprint_or_of_work_in_progress() {
    let mut gap = item(1);
    (gap.item.remaining_work, gap.item.finish_date) = (None, None);
    let mut later = gap.clone();
    (later.item.id, later.item.iteration) = (2, "Alpha\\S2".into());
    let mut new = gap.clone();
    (new.item.id, new.category) = (3, "Proposed".into());
    let mut all = data(Vec::new(), vec![new, later, gap, item(4)]);
    let shown = |all: &HomeData| rows(&view(all, &Marks::default(), &lens(0)), GroupKind::PlanGaps);
    assert_eq!(shown(&all), [row("2", "Hours, dates"), row("1", "Hours, dates")]);
    let place = Project { org: "contoso".into(), project: "Alpha".into(), account: String::new() };
    let sprint =
        Sprint { id: "s".into(), name: "S1".into(), path: "Alpha\\S1".into(), start: None, finish: Some("2026-03-13T00:00:00Z".into()) };
    all.sprints = vec![CurrentSprint { place, sprint }];
    assert_eq!(shown(&all), [row("1", "Hours, dates"), row("3", "Hours, dates")]);
    let note = &view(&all, &Marks::default(), &lens(0)).sprints[0];
    assert_eq!((note.work_days_left, note.remaining), (4, 2.0));
}

#[test]
fn h5_and_h6_show_comments_reopened_and_new_items() {
    let mut testing = item(1);
    testing.item.state = "Testing".into();
    let marks = first(&data(Vec::new(), vec![testing.clone(), item(2)]));
    testing.item.state = "Active".into();
    let mut talked = item(2);
    (talked.comments, talked.others) = (1, Some(vec![Said { when: t(1), mentions_me: false, by: "Bob".into() }]));
    let mut now = data(Vec::new(), vec![testing, talked, item(3)]);
    let next = look(&now, &marks, &lens(2));
    assert_eq!(texts(&next), [(EventKind::ItemComments, "1 new comment on 2")]);
    let mut news = rows(&next.view, GroupKind::News);
    news.sort();
    assert_eq!(news, [row("1", "Reopened"), row("2", "1 comment"), row("3", "New to you")]);
    assert_eq!(next.view.need_you, 0);
    now.items[1].others = Some(vec![Said { when: t(1), mentions_me: true, by: "Bob".into() }]);
    assert!(rows(&view(&now, &next.marks, &lens(3)), GroupKind::News).contains(&row("2", "Mentions you")));
    let mut seen = next.marks;
    for id in 1..=3 {
        seen.opened_item(&now, "contoso", id);
    }
    assert_eq!(rows(&look(&now, &seen, &lens(5)).view, GroupKind::News), []);
}

#[test]
fn h7_warns_before_a_pat_ends() {
    use xtstack_core::accounts::account_book::{Book, Holder};
    let holder = |account: &str, expires: Option<&str>| Holder {
        org: "contoso".into(),
        account: account.into(),
        expires: expires.map(str::to_string),
        enabled: true,
        ..Holder::default()
    };
    let book =
        Book { holders: vec![holder("a", Some("2026-03-24")), holder("b", Some("2026-03-25")), holder("c", None)], ..Book::default() };
    assert_eq!(expiring(&book, lens(0).today), [("contoso".into(), "a".into(), 14)]);
}

#[test]
fn a_row_shows_once_hides_until_it_changes_and_follows_the_project() {
    let mut mine = pr(1, true);
    (mine.pr.conflicts, mine.checks) = (true, Some(vec![check(CheckState::Rejected, true)]));
    let mut all = data(vec![mine], Vec::new());
    let marks = first(&all);
    let shown = view(&all, &marks, &lens(1));
    let only = &shown.groups[0].rows[0];
    assert_eq!((shown.groups[0].rows.len(), only.reason.text().as_str(), only.more), (1, "Build failed", 1));
    assert_eq!(only.url, "https://dev.azure.com/contoso/Alpha/_git/web/pullrequest/1");
    let mut hidden = marks.clone();
    hidden.hide(only);
    assert_eq!(rows(&view(&all, &hidden, &lens(1)), GroupKind::MyPrs), []);
    all.prs[0].pr.conflicts = false;
    assert_eq!(rows(&view(&all, &hidden, &lens(1)), GroupKind::MyPrs).len(), 1);
    let away = Lens { project: Some(("contoso".into(), "Beta".into())), ..lens(1) };
    let away = view(&all, &marks, &away);
    assert_eq!((away.groups.len(), away.elsewhere), (0, 1));
}

#[test]
fn the_refresh_follows_two_and_five_minutes_and_retry_after() {
    let mut pace = Pace::default();
    assert_eq!(pace.due(0), Some(Due::Deep));
    pace.done(Due::Deep, 0, None);
    assert_eq!((pace.due(MIN), pace.due(2 * MIN), pace.next()), (None, Some(Due::Lists), 2 * MIN));
    pace.done(Due::Lists, 2 * MIN, None);
    assert_eq!((pace.due(3 * MIN), pace.due(5 * MIN)), (None, Some(Due::Deep)));
    pace.done(Due::Lists, 4 * MIN, Some(600));
    assert_eq!((pace.due(13 * MIN), pace.due(14 * MIN)), (None, Some(Due::Deep)));
}

fn server_pr(id: u32, status: &str, creator: &str, reviewers: Value) -> Value {
    json!({
        "pullRequestId": id, "status": status, "title": "T", "isDraft": false, "mergeStatus": "succeeded", "creationDate": t(-500), "closedDate": t(-5),
        "createdBy": {"id": creator, "displayName": creator}, "reviewers": reviewers, "lastMergeSourceCommit": {"commitId": format!("sha{id}")},
        "sourceRefName": "refs/heads/f", "targetRefName": "refs/heads/develop",
        "repository": {"id": "repo-1", "name": "web", "project": {"id": "proj-1", "name": "Alpha"}}
    })
}

#[test]
fn the_loader_reads_home_with_get_and_queries_only() {
    let me = json!([{"id": "id-a", "vote": -5, "isRequired": true}]);
    let commits = |email: &str| reply(json!({"value": [{"commitId": "c", "author": {"email": email}}]}));
    let threads = json!({"value": [
        {"id": 1, "status": "active", "publishedDate": t(-60), "comments": [{"id": 1, "commentType": "system", "author": {"id": "id-a"}}],
         "properties": {"CodeReviewThreadType": {"$value": "VoteUpdate"}, "CodeReviewVotedByIdentity": {"$value": "1"}}, "identities": {"1": {"id": "id-a"}}},
        {"id": 2, "status": "active", "lastUpdatedDate": t(-20), "comments": [{"id": 1, "content": "hi", "commentType": "text", "publishedDate": t(-20), "author": {"id": "cara"}}]}
    ]});
    let relations = json!({"value": [{"id": 45, "relations": [
        {"rel": "ArtifactLink", "url": "vstfs:///Git/PullRequestId/proj-1%2Frepo-1%2F12", "attributes": {"name": "Pull Request"}},
        {"rel": "Hyperlink", "url": "https://dev.azure.com/contoso/Alpha/_git/web/pullrequest/11"}
    ]}]});
    let fields = json!({"value": [{"id": 45, "rev": 1, "fields": {
        "System.WorkItemType": "Task", "System.State": "Active", "System.TeamProject": "Alpha", "System.CommentCount": 1, "System.IterationPath": "Alpha\\S1"
    }}]});
    let fake = Fake::default()
        .on(Method::Get, "connectionData", identity("id-a", "a@x.com", "Ann"))
        .on(Method::Get, "status=completed", reply(json!({"value": [server_pr(11, "completed", "id-a", json!([]))]})))
        .on(Method::Get, "status=active&searchCriteria.creatorId", reply(json!({"value": [server_pr(9, "active", "id-a", json!([]))]})))
        .on(Method::Get, "status=active&searchCriteria.reviewerId", reply(json!({"value": [server_pr(10, "active", "cara", me)]})))
        .on(Method::Get, "pullrequests/12?", reply(server_pr(12, "completed", "id-a", json!([]))))
        .on(Method::Get, "/pullRequests/9/commits", commits("Dev@Mail.com"))
        .on(Method::Get, "/pullRequests/11/commits", commits("dev@mail.com"))
        .on(Method::Get, "/pullRequests/10/commits", commits("cara@x.com"))
        .on(Method::Get, "/threads?", reply(threads))
        .on(Method::Get, "/iterations?api", reply(json!({"value": [{"id": 1, "createdDate": t(-500)}, {"id": 2, "createdDate": t(-30)}]})))
        .on(Method::Get, "policy/evaluations", reply(json!({"value": [
            {"evaluationId": "m", "status": "rejected", "configuration": {"isBlocking": true, "type": {"id": "fa4e907d-c16b-4a4c-9dfa-4916e5d171ab", "displayName": "Require a merge strategy"}}},
            {"evaluationId": "e", "status": "rejected", "configuration": {"isBlocking": true, "type": {"displayName": "Build"}}}
        ]})))
        .on(Method::Get, "timeframe=current", reply(json!({"value": [{"id": "s", "name": "S1", "path": "Alpha\\S1", "attributes": {"finishDate": "2026-03-13T00:00:00Z"}}]})))
        .on(Method::Get, "workitemtypes", reply(json!({"value": [{"name": "Task", "states": [{"name": "Active", "category": "InProgress"}]}]})))
        .on(Method::Post, "/wiql", reply(json!({"workItems": [{"id": 45}]})))
        .on(Method::Post, "workitemsbatch", reply(fields))
        .on(Method::Post, "workitemsbatch", reply(relations))
        .on(Method::Get, "/comments?", reply(json!({"comments": [{"id": 1, "text": "<img src='x'>", "createdDate": t(-3), "createdBy": {"id": "cara"}}]})));
    let found = Import {
        connections: vec![Connection {
            key: "k".into(),
            org: "contoso".into(),
            project: "Alpha".into(),
            token: Secret::new("tok".into()),
            account: Some("a@x.com".into()),
        }],
        ..Import::default()
    };
    let ask = HomeAsk {
        emails: vec![("a@x.com".into(), "dev@mail.com".into())],
        since: "2026-03-10T00:00:00Z".into(),
        deep: true,
        ..HomeAsk::default()
    };
    let load = load_home_with(&fake, found.clone(), &ask);
    let data = load.data;
    assert_eq!(data.problems, Vec::<String>::new());
    let find = |id: u32| data.prs.iter().find(|p| p.pr.id == id).unwrap();
    assert!(find(9).mine && find(11).mine && !find(10).mine);
    assert_eq!(
        (find(9).checks.as_ref().unwrap().len(), find(10).my_last.clone(), find(10).pushed.clone()),
        (1, Some(t(-60)), Some(t(-30)))
    );
    assert_eq!(find(10).check_state(), Some("Checks failed"));
    let item = &data.items[0];
    let prs: Vec<_> = item.prs.as_ref().unwrap().iter().map(|p| (p.id, p.status)).collect();
    assert_eq!(prs, [(12, Some(PrStatus::Completed)), (11, Some(PrStatus::Completed))]);
    assert_eq!((item.screenshot, item.category.as_str(), data.sprints.len()), (Some(true), "InProgress", 1));
    let shown = look(&data, &Marks::default(), &lens(0));
    assert_eq!(rows(&shown.view, GroupKind::MyPrs), [row("web 9", "Build failed")]);
    assert_eq!(rows(&shown.view, GroupKind::ToReview), [row("web 10", "Author answered")]);
    assert_eq!(rows(&shown.view, GroupKind::StillOpen), [row("45", "2 PRs merged")]);
    assert_eq!(rows(&shown.view, GroupKind::DoneToday), [row("web 11", "Merged")]);

    let before = fake.urls().len();
    let mut shown_before = data.clone();
    let mut foreign = data.sprints[0].clone();
    foreign.place.org = "github:acme/rocket".into();
    shown_before.sprints.push(foreign);
    let quick = HomeAsk { deep: false, marks: shown.marks, before: Some(Box::new(shown_before)), ..ask };
    let again = load_home_with(&fake, found, &quick).data;
    assert_eq!((&again.prs, &again.sprints), (&data.prs, &data.sprints), "GitHub gives its own sprints");
    let urls = fake.urls().split_off(before);
    assert!(
        !urls.iter().any(|u| u.contains("/threads") || u.contains("/commits") || u.contains("policy") || u.contains("timeframe")),
        "{urls:?}"
    );
    let seen = fake.seen.lock().unwrap();
    assert!(seen.iter().all(|r| r.method == Method::Get || r.url.contains("/wiql") || r.url.contains("workitemsbatch")));
}

#[test]
fn the_cached_home_holds_no_comment_text() {
    let folder = support::Folder::new();
    let shelf = xtstack_core::storage::store::Shelf::new(&folder.0);
    let mut mine = pr(1, true);
    mine.threads = Some(vec![thread(1, ThreadStatus::Active, vec![said("bob", 1)])]);
    shelf.save_home(&data(vec![mine, pr(2, false)], vec![item(3)]), "2026-03-10").unwrap();
    assert!(!folder.text().contains("words"));
    let kept = shelf.home().unwrap().unwrap().data;
    assert_eq!((kept.prs.len(), kept.items.len(), kept.prs[0].threads.as_ref().unwrap()[0].comments.len()), (2, 1, 1));
    shelf.forget("contoso", "a@x.com").unwrap();
    assert!(shelf.home().unwrap().unwrap().data.prs.is_empty());
}

#[test]
fn no_code_access_is_a_known_limit() {
    let fake = Fake::default()
        .on(Method::Get, "connectionData", identity("id-a", "a@x.com", "Ann"))
        .on(Method::Get, "pullrequests", status(401))
        .on(Method::Post, "/wiql", reply(json!({})));
    let found = Import {
        connections: vec![Connection {
            key: "k".into(),
            org: "contoso".into(),
            project: "Alpha".into(),
            token: Secret::new("tok".into()),
            account: None,
        }],
        ..Import::default()
    };
    let data = load_home_with(&fake, found, &HomeAsk { since: "2026-03-10T00:00:00Z".into(), ..HomeAsk::default() }).data;
    assert_eq!(data.sources[0].state, SourceState::NoCode);
    assert_eq!(data.problems, Vec::<String>::new());
}

fn by(mut watch: ItemWatch, who: &str, minutes: i64) -> ItemWatch {
    (watch.changed_by, watch.item.changed) = (Some(who.into()), t(minutes));
    watch
}

fn spoke(mut watch: ItemWatch, minutes: i64, mentions_me: bool) -> ItemWatch {
    watch.others.get_or_insert_default().push(Said { when: t(minutes), mentions_me, by: "Bob".into() });
    watch.comments += 1;
    watch
}

#[test]
fn n6_tells_a_mention_and_an_assignment_in_one_event() {
    let marks = first(&data(Vec::new(), vec![item(1)]));
    let now = data(Vec::new(), vec![item(1), by(spoke(item(2), 1, true), "Bob", 1)]);
    let next = look(&now, &marks, &lens(2));
    assert_eq!(texts(&next), [(EventKind::Mentioned, "Bob mentioned you in 2")]);
    let event = &next.events[0];
    assert_eq!((event.detail.as_str(), event.title.as_str()), ("Bob assigned 2 to you", "Item 2"));
    assert!(event.target.is_same(&Target::Item(now.items[1].item.reference())));
    assert_eq!(look(&now, &next.marks, &lens(3)).events, [], "once");
    let more = data(Vec::new(), vec![item(1), by(spoke(now.items[1].clone(), 4, true), "Bob", 4)]);
    assert_eq!(look(&more, &next.marks, &lens(5)).events.len(), 1, "a second mention does not wait ten minutes");
}

#[test]
fn n7_tells_only_what_other_people_do() {
    let marks = first(&data(Vec::new(), vec![item(1)]));
    let moved = |who: Option<&str>| {
        let mut watch = item(1);
        watch.item.state = "Testing".into();
        (watch.changed_by, watch.item.changed) = (who.map(str::to_string), t(1));
        look(&data(Vec::new(), vec![watch]), &marks, &lens(2))
    };
    assert_eq!(texts(&moved(Some("Bob"))), [(EventKind::ItemMoved, "Bob moved 1 to Testing")]);
    assert_eq!(moved(None).events, []);
    let mut own = item(3);
    own.item.changed = t(1);
    assert_eq!(look(&data(Vec::new(), vec![item(1), own]), &marks, &lens(2)).events, [], "an item that I made for myself");
}

#[test]
fn n8_tells_when_an_item_comes_back_but_not_after_a_failed_read() {
    let marks = first(&data(Vec::new(), vec![by(item(1), "Bob", -100)]));
    let gone = look(&data(Vec::new(), Vec::new()), &marks, &lens(5)).marks;
    let same = look(&data(Vec::new(), vec![by(item(1), "Bob", -100)]), &gone, &lens(10));
    assert_eq!(same.events, [], "nobody changed it, so the read had failed");
    let back = look(&data(Vec::new(), vec![by(item(1), "Bob", 9)]), &gone, &lens(10));
    assert_eq!(texts(&back), [(EventKind::Assigned, "Bob assigned 1 to you")]);
}

#[test]
fn n9_tells_a_mention_on_an_item_of_somebody_else() {
    let other = |watch: ItemWatch| HomeData { mentions: vec![watch], ..data(Vec::new(), Vec::new()) };
    let old = other(spoke(item(7), -30, true));
    let marks = first(&old);
    assert_eq!(look(&old, &marks, &lens(1)).events, []);
    let new = other(by(spoke(spoke(old.mentions[0].clone(), 1, false), 2, true), "Bob", 2));
    let next = look(&new, &marks, &lens(3));
    assert_eq!(texts(&next), [(EventKind::Mentioned, "Bob mentioned you in 7")], "the plain comment is not for me");
    assert!(next.view.groups.is_empty(), "it is not my work");
    let mine = look(&data(Vec::new(), vec![by(item(7), "Bob", 4)]), &next.marks, &lens(5));
    assert_eq!(texts(&mine), [(EventKind::Assigned, "Bob assigned 7 to you")]);
}

#[test]
fn n10_tells_a_vote_on_my_pull_request_once() {
    let voted = |vote: Vote| {
        let mut mine = pr(1, true);
        mine.reviewers = vec![Reviewer { person: person("dan"), vote, required: true, declined: false, me: false }];
        data(vec![mine], Vec::new())
    };
    let marks = first(&voted(Vote::NoVote));
    let next = look(&voted(Vote::Approved), &marks, &lens(2));
    assert_eq!(texts(&next), [(EventKind::Voted, "dan approved web 1")]);
    assert_eq!(look(&voted(Vote::Approved), &next.marks, &lens(20)).events, []);
    let off = Lens { switches: Switches { votes: false, ..Switches::default() }, ..lens(2) };
    assert_eq!(look(&voted(Vote::Rejected), &marks, &off).events, []);
}

#[test]
fn marks_from_an_older_version_load_and_stay_silent() {
    let all = data(vec![pr(1, true)], vec![spoke(item(2), -30, true)]);
    let mut old = serde_json::to_value(first(&all)).unwrap();
    for name in ["prs", "items"] {
        for mark in old[name].as_object_mut().unwrap().values_mut() {
            for gone in ["told_at", "away"] {
                mark.as_object_mut().unwrap().remove(gone);
            }
            for facts in ["seen", "told"] {
                mark.get_mut(facts).and_then(Value::as_object_mut).map(|f| f.remove("votes"));
            }
        }
    }
    let old: Marks = serde_json::from_value(old).unwrap();
    assert_eq!(look(&all, &old, &lens(2)).events, []);
}
