#[path = "support/github_web.rs"]
mod github_web;

use github_web::{CHECKS, LISTS, ORG, REV, Web, comment, connection, found, issue, place, pull, reply, repo, route};
use serde_json::json;
use xtstack_core::accounts::account_book::Reach;
use xtstack_core::accounts::credentials::Secret;
use xtstack_core::ado_http::client::Method;
use xtstack_core::connectors::connector::{Asked, Connector};
use xtstack_core::connectors::github::GitHub;
use xtstack_core::data::read_dispatch::{Data, Read, Reply, Request};
use xtstack_core::data::write_edits::field;
use xtstack_core::model::{Area, ItemRef, ItemSet, LinkTarget, PrStatus, Sprint};
use xtstack_core::work_items::read_item_lists::TaskFilter;
use xtstack_core::work_items::search_items::Link;

fn wanted(id: u32) -> ItemRef {
    ItemRef {
        org: ORG.into(),
        project: "rocket".into(),
        account: "ana".into(),
        id,
        kind: String::new(),
        title: String::new(),
        state: String::new(),
        assigned_to: String::new(),
        remaining: None,
    }
}

fn items(answer: Data) -> ItemSet {
    let Data::Items(set) = answer else { panic!("{answer:?}") };
    set
}

#[test]
fn verify_says_who_it_is_and_what_the_token_reads() {
    let web = Web::default()
        .get("/repos/acme/rocket", json!({"id": 55, "name": "rocket", "has_issues": true}))
        .get("/issues", json!([]))
        .on(Method::Get, "/pulls", reply(403, json!({"message": "Resource not accessible by personal access token"})));
    let token = Secret::new("t-ana".into());
    let verdict = GitHub.verify(&web, &Asked { org: ORG, token: &token, account: None, projects: &[] }).unwrap();
    assert_eq!((verdict.org.as_str(), verdict.account.as_str(), verdict.display_name.as_str()), (ORG, "ana", "ana of Acme"));
    assert_eq!(verdict.projects, ["rocket"]);
    assert_eq!(verdict.access[0].work.reach, Reach::Reads);
    assert_eq!(verdict.access[0].code.reach, Reach::NoAccess);
    assert!(verdict.access[0].code.note.contains("Pull requests: read"));
    assert!(web.changes().is_empty());
}

#[test]
fn verify_refuses_a_wrong_token() {
    let token = Secret::new("t-wrong".into());
    let trouble = GitHub.verify(&Web::default(), &Asked { org: ORG, token: &token, account: None, projects: &[] }).unwrap_err();
    assert!(trouble.cause.contains("401"), "{trouble:?}");
    assert!(!trouble.cause.contains("t-wrong"));
    assert!(trouble.cause.starts_with("acme/rocket: sign in failed"), "{trouble:?}");
}

#[test]
fn a_snapshot_has_your_issues_and_pull_requests() {
    let hidden = issue(12, "Add wings", json!({"pull_request": {"url": "x"}}));
    let web = Web::default().get("/issues", json!([issue(7, "Fly", json!({})), hidden])).graph(
        LISTS,
        json!({"repository": {"databaseId": 55}, "s0": {"nodes": [pull(12, json!({}))]}, "s1": {"nodes": []}, "s2": {"nodes": [pull(12, json!({}))]}}),
    );
    let snapshot = GitHub.snapshot(&web, found(), None);
    assert!(snapshot.errors.is_empty(), "{:?}", snapshot.errors);
    assert_eq!(snapshot.accounts[0].sign_in_name, "ana");
    assert_eq!(snapshot.projects, [place()]);
    let [item] = &snapshot.work_items[..] else { panic!("the pull request must not be an item") };
    assert_eq!((item.id, item.rev, item.kind.as_str(), item.state.as_str()), (7, REV, "Issue", "Open"));
    assert_eq!((item.assigned_to.as_str(), item.iteration.as_str(), item.tags.as_str()), ("ana", "v2", "bug; urgent"));
    assert_eq!(item.description_html, "<p>Old <strong>words</strong></p>");
    let [pr] = &snapshot.pull_requests[..] else { panic!("one pull request, once") };
    assert_eq!((pr.id, pr.author.as_str(), pr.required, pr.open_threads), (12, "bob", true, 1));
    assert_eq!((pr.main_contributor.as_str(), pr.main_contributor_commits), ("bob", 2));
    assert_eq!(web.count("assignee=ana"), 1);
}

#[test]
fn a_snapshot_has_your_merged_pull_requests_too() {
    let list = |pulls: serde_json::Value| json!({"repository": {"databaseId": 55}, "s0": {"nodes": pulls}});
    let web = Web::default()
        .get("/issues", json!([]))
        .graph("is:merged", list(json!([pull(9, json!({"state": "MERGED"}))])))
        .graph(LISTS, list(json!([pull(12, json!({}))])));
    let snapshot = GitHub.snapshot(&web, found(), None);
    assert!(snapshot.errors.is_empty(), "{:?}", snapshot.errors);
    let mut rows: Vec<_> = snapshot.pull_requests.iter().map(|p| (p.id, p.status)).collect();
    rows.sort_by_key(|r| r.0);
    assert_eq!(rows, [(9, PrStatus::Completed), (12, PrStatus::Active)]);
}

#[test]
fn a_refused_token_is_a_fault_of_the_connection() {
    let mut found = found();
    found.connections[0] = connection(ORG, "t-old", "ana");
    let snapshot = GitHub.snapshot(&Web::default(), found, None);
    assert_eq!(snapshot.faults.len(), 1);
    assert_eq!((snapshot.faults[0].org.as_str(), snapshot.faults[0].area, snapshot.faults[0].refused), (ORG, Area::SignIn, true));
}

#[test]
fn a_missing_list_of_items_is_told() {
    let web = Web::default().on(Method::Get, "/issues", reply(500, json!({})));
    let lists = GitHub.items(&web, &found(), &[]);
    assert_eq!(lists.missing, [(ORG.to_owned(), "rocket".to_owned())]);
    assert!(lists.again);
    let off = Web::default().on(Method::Get, "/issues", reply(410, json!({"message": "Issues are disabled for this repo"})));
    let lists = GitHub.items(&off, &found(), &[]);
    assert!(lists.missing.is_empty() && lists.items.is_empty());
}

#[test]
fn an_item_shows_comments_history_and_links() {
    let pr = json!({"number": 12, "pull_request": {}, "repository": {"name": "rocket"}, "repository_url": "https://api.github.com/repos/acme/rocket"});
    let web = Web::default()
        .get("/issues/7", issue(7, "Fly", json!({"comments": 2, "sub_issues_summary": {"total": 1}})))
        .get("/issues/7/comments", json!([comment(1, "bob", "First"), comment(2, "ana", "Second")]))
        .get("/issues/7/parent", issue(2, "Space", json!({"repository_url": "https://api.github.com/repos/acme/plans"})))
        .get("/issues/7/sub_issues", json!([issue(8, "Wing", json!({}))]))
        .get(
            "/issues/7/timeline",
            json!([
                {"event": "labeled", "actor": {"login": "bob"}, "created_at": "2026-01-02T00:00:00Z", "label": {"name": "bug"}},
                {"event": "assigned", "actor": {"login": "bob"}, "created_at": "2026-01-02T00:00:00Z", "assignee": {"login": "ana"}},
                {"event": "cross-referenced", "actor": {"login": "bob"}, "created_at": "2026-01-03T00:00:00Z", "source": {"issue": pr}},
                {"event": "closed", "actor": null, "created_at": "2026-01-04T00:00:00Z", "state_reason": "not_planned"}
            ]),
        );
    let detail = GitHub.item_detail(&web, found(), &wanted(7)).unwrap();
    assert!(detail.errors.is_empty(), "{:?}", detail.errors);
    let said: Vec<&str> = detail.comments.iter().map(|c| c.body.as_str()).collect();
    assert_eq!(said, ["<p>Second</p>", "<p>First</p>"]);
    let parent = detail.parent.unwrap();
    assert_eq!((parent.org.as_str(), parent.project.as_str(), parent.id), ("github:acme/plans", "plans", 2));
    assert_eq!(detail.children[0].id, 8);
    assert_eq!(detail.links[0].target, LinkTarget::PullRequest { project: "rocket".into(), repo: "rocket".into(), id: 12 });
    assert_eq!(detail.history.len(), 2);
    assert_eq!((detail.history[0].author.as_str(), detail.history[0].changes[0].new.as_str()), ("ghost", "Closed as not planned"));
    assert_eq!(detail.history[1].changes.len(), 2);
}

#[test]
fn a_form_says_what_the_editor_cannot_keep() {
    let table = json!({"body": "|a|b|\n|---|---|\n|1|2|", "body_html": "<table><tr><td>1</td></tr></table>", "assignees": [{"login": "bob"}, {"login": "ana"}]});
    let web = Web::default()
        .get("/issues/7", issue(7, "Fly", table))
        .get("/issues/7/comments", json!([comment((1 << 40) + 9, "ana", "Mine"), comment(10, "bob", "<b>x</b>")]));
    let Data::Form(form) = GitHub.read(&web, found(), &Read::Form(wanted(7))).unwrap() else { panic!() };
    assert_eq!(form.markdown, [field::DESCRIPTION]);
    assert_eq!(form.value(field::ITERATION), "v2");
    assert_eq!(form.assignee.unwrap().unique, "ana");
    assert!(form.notes.iter().any(|n| n.contains("Also assigned to bob")), "{:?}", form.notes);
    assert_eq!((form.comments[1].id, form.comments[1].mine, form.comments[1].source.as_deref()), (9, true, Some("<p>Mine</p>")));
    assert_eq!(form.comments[0].source, None);
}

#[test]
fn kinds_come_from_the_organization_and_every_name_has_an_answer() {
    let web =
        Web::default().get("/orgs/acme/issue-types", json!([{"name": "Bug", "is_enabled": true}, {"name": "Old", "is_enabled": false}]));
    let Data::Kinds(kinds) = GitHub.read(&web, found(), &Read::Kinds(place())).unwrap() else { panic!() };
    assert_eq!(kinds.iter().map(|k| k.name.as_str()).collect::<Vec<_>>(), ["Issue", "Bug"]);
    assert_eq!(kinds[0].next_states("Open"), ["Closed", "Closed as not planned"]);
    let read = Read::Kind { place: place(), kind: "User Story".into() };
    let Data::Kind(kind) = GitHub.read(&Web::default(), found(), &read).unwrap() else { panic!() };
    assert_eq!((kind.name.as_str(), kind.first_states()), ("User Story", &["Open".to_owned()][..]));
}

#[test]
fn milestones_are_sprints() {
    let web = Web::default()
        .get(
            "/milestones",
            json!([
                {"number": 3, "title": "v2", "state": "open", "created_at": "2026-01-01T00:00:00Z", "due_on": "2026-02-01T00:00:00Z", "closed_at": null},
                {"number": 2, "title": "v1", "state": "closed", "created_at": "2025-01-01T00:00:00Z", "due_on": "2025-03-01T00:00:00Z", "closed_at": "2025-02-01T00:00:00Z"}
            ]),
        )
        .get("/issues", json!([issue(7, "Fly", json!({"parent_issue_url": "https://api.github.com/repos/acme/rocket/issues/2"}))]));
    let Reply::Sprints(plan) = GitHub.answer(&web, found(), &Request::Sprints { place: place(), team: None }).unwrap() else { panic!() };
    assert_eq!((plan.sprints[0].id.as_str(), plan.sprints[0].path.as_str()), ("3", "v2"));
    assert_eq!(plan.sprints[1].finish.as_deref(), Some("2025-02-01T00:00:00Z"));
    let request = Request::SprintItems { place: place(), team: None, sprint: plan.sprints[0].clone() };
    let Reply::Items(set) = GitHub.answer(&web, found(), &request).unwrap() else { panic!() };
    assert_eq!(set.rows, [(7, Some(2))]);
    assert_eq!(web.count("milestone=3"), 1);
    let Data::Tree(tree) = GitHub.read(&web, found(), &Read::Iterations(place())).unwrap() else { panic!() };
    assert_eq!(tree.paths().len(), 2, "the repository and the open milestone");
    let odd = Request::SprintItems { place: place(), team: None, sprint: Sprint { id: "x".into(), ..plan.sprints[0].clone() } };
    assert!(GitHub.answer(&web, found(), &odd).is_err());
}

#[test]
fn a_filter_reads_only_the_states_that_it_needs() {
    let web = Web::default().get("/issues", json!([issue(7, "Fly", json!({})), issue(8, "Dig", json!({"labels": []}))]));
    let filter = TaskFilter { states: vec!["open".into()], tags: vec!["bug".into()], ..TaskFilter::default() };
    let Reply::Items(set) = GitHub.answer(&web, found(), &Request::FilterTasks { places: vec![place()], filter }).unwrap() else {
        panic!()
    };
    assert_eq!(set.items.iter().map(|i| i.id).collect::<Vec<_>>(), [7]);
    assert_eq!((set.rows.len(), web.count("state=open")), (1, 1));
    let empty = Request::FilterTasks { places: vec![place()], filter: TaskFilter::default() };
    assert!(GitHub.answer(&web, found(), &empty).is_err());
}

#[test]
fn a_search_stays_in_the_repository() {
    let web = Web::default()
        .get("/search/issues", json!({"total_count": 1, "items": [issue(9, "Hit", json!({}))]}))
        .get("/issues/7", issue(7, "Fly", json!({})));
    let read = Read::Search { place: place(), words: "7".into() };
    assert_eq!(items(GitHub.read(&web, found(), &read).unwrap()).items.iter().map(|i| i.id).collect::<Vec<_>>(), [7, 9]);
    let read = Read::Search { place: place(), words: "wing repo:evil/other".into() };
    GitHub.read(&web, found(), &read).unwrap();
    assert_eq!(web.count("repo%3Aacme%2Frocket"), 2);
    assert_eq!(web.count("repo%3Aevil"), 0);
}

#[test]
fn a_number_finds_an_issue_or_a_pull_request() {
    let web = Web::default()
        .get("/issues/7", issue(7, "Fly", json!({})))
        .get("/issues/12", issue(12, "Add wings", json!({"pull_request": {}})))
        .graph("p12:pullRequest", repo(json!({"p12": pull(12, json!({}))})));
    let look = |link: Link| {
        let Data::Any(found) = GitHub.read(&web, found(), &Read::Any(link)).unwrap() else { panic!() };
        found
    };
    assert_eq!(look(Link::Bare(7)).items[0].id, 7);
    assert_eq!(look(Link::Pr { org: ORG.into(), id: 12 }).prs[0].title, "Add wings");
    let none = look(Link::Bare(99));
    assert!(none.items.is_empty() && none.notes[0].contains("acme/rocket has no 99"), "{:?}", none.notes);
    assert!(!none.notes[0].contains("github:"));
}

#[test]
fn changed_issues_are_yours_or_known() {
    let other = |id: u32, when: &str| issue(id, "Other", json!({"assignees": [], "updated_at": when}));
    let web = Web::default().get(
        "/issues",
        json!([
            issue(7, "Fly", json!({})),
            other(8, "2026-01-05T10:00:00Z"),
            other(9, "2026-01-05T10:00:00Z"),
            other(10, "2026-01-01T00:00:00Z")
        ]),
    );
    let read = Read::Changed { place: place(), since: "2026-01-01T00:00:00.000Z".into(), known: vec![8, 10] };
    let set = items(GitHub.read(&web, found(), &read).unwrap());
    assert_eq!(set.items.iter().map(|i| i.id).collect::<Vec<_>>(), [7, 8]);
    assert_eq!(web.count("since=2026-01-01T00:00:00Z"), 1);
}

#[test]
fn the_pickers_read_labels_people_branches_and_runs() {
    let web = Web::default()
        .get("/labels", json!([{"name": "bug"}]))
        .get("/assignees", json!([{"login": "ana"}, {"login": "bob"}]))
        .get("/branches", json!([{"name": "main", "commit": {"sha": "a"}}]))
        .get("/git/matching-refs/heads/feat/x", json!([{"ref": "refs/heads/feat/x1", "object": {"sha": "b"}}]))
        .get("/repos/acme/rocket", json!({"id": 55, "name": "Rocket", "default_branch": "main"}))
        .get("/pulls/12", json!({"head": {"sha": "sha2"}}))
        .get("/actions/runs", json!({"workflow_runs": [{"id": 88, "name": "CI", "run_number": 4, "status": "completed", "conclusion": "failure", "updated_at": "2026-01-05T00:00:00Z", "html_url": "https://github.com/acme/rocket/actions/runs/88"}]}));
    let read = |read: Read| GitHub.read(&web, found(), &read).unwrap();
    assert_eq!(read(Read::Tags(place())), Data::Tags(vec!["bug".into()]));
    let Data::People(people) = read(Read::People { place: place(), wanted: "@BO".into() }) else { panic!() };
    assert_eq!(people.iter().map(|p| p.unique.as_str()).collect::<Vec<_>>(), ["bob"]);
    let Data::Branches(branches) = read(Read::Branches { place: place(), repo: "rocket".into(), wanted: "feat/x".into() }) else {
        panic!()
    };
    assert_eq!((branches[0].name.as_str(), branches[0].commit.as_str()), ("feat/x1", "b"));
    let Data::Repos(repos) = read(Read::Repos(place())) else { panic!() };
    assert_eq!((repos[0].name.as_str(), repos[0].default_branch.as_str()), ("rocket", "main"));
    let Data::Builds(runs) = read(Read::Builds(github_web::key(12))) else { panic!() };
    assert_eq!((runs[0].id, runs[0].number.as_str(), runs[0].result.as_str()), (88, "4", "failed"));
}

#[test]
fn what_github_lacks_has_a_plain_reason() {
    let web = Web::default();
    for read in [
        Read::Areas(place()),
        Read::Boards { place: place(), team: None },
        Read::File { place: place(), url: "https://user-images.githubusercontent.com/1.png".into(), max_bytes: 9 },
    ] {
        let error = GitHub.read(&web, found(), &read).unwrap_err();
        assert!(error.starts_with("GitHub has no "), "{error}");
    }
    assert!(GitHub.answer(&web, found(), &Request::Queries { place: place() }).unwrap_err().starts_with("GitHub has no "));
    assert_eq!(GitHub.read(&web, found(), &Read::Avatar { org: ORG.into(), wanted: "bob".into() }).unwrap(), Data::File(Vec::new()));
    assert!(web.seen.lock().unwrap().is_empty(), "no request goes out for these");
}

#[test]
fn another_account_reads_when_yours_may_not() {
    let mut found = found();
    found.connections.push(connection(ORG, "t-bob", "bob"));
    found.routes = vec![route("ana", "ana")];
    let web = Web::default()
        .on(Method::Get, "/issues/7", reply(404, json!({})))
        .get("/issues/7", issue(7, "Fly", json!({})))
        .get("/issues/7/comments", json!([]));
    let Data::Form(form) = GitHub.read(&web, found, &Read::Form(wanted(7))).unwrap() else { panic!() };
    assert_eq!(form.item.account, "bob");
    assert!(form.notes.iter().any(|n| n == "read with bob; ana could not read it"), "{:?}", form.notes);
}

#[test]
fn a_refusal_of_graphql_is_an_error() {
    let refused = json!({"data": null, "errors": [{"type": "RATE_LIMITED", "message": "API rate limit exceeded"}]});
    let web = Web::default().get("/issues", json!([])).graph_reply(LISTS, reply(200, refused));
    let snapshot = GitHub.snapshot(&web, found(), None);
    assert_eq!(snapshot.faults[0].area, Area::Code);
    assert!(snapshot.faults[0].text.contains("rate limit"), "{}", snapshot.faults[0].text);
    assert_eq!(web.count(CHECKS), 0);
}
