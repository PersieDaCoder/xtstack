#[path = "support/github_web.rs"]
mod github_web;

use github_web::{LISTS, ORG, TALK, Web, connection, found, issue, key, pull, reply, repo, route, talk, with_pull};
use serde_json::{Value, json};
use xtstack_core::ado_http::client::{HttpResponse, Method};
use xtstack_core::connectors::connector::Connector;
use xtstack_core::connectors::github::GitHub;
use xtstack_core::data::live_pulse::PulseAsk;
use xtstack_core::dates::{iso, now};
use xtstack_core::home::home_data::SourceState;
use xtstack_core::home::home_events::Marks;
use xtstack_core::home::read_home::HomeAsk;
use xtstack_core::model::{PrStatus, Vote};

const HOUR: i64 = 3_600_000;

fn lists(pulls: Value) -> Value {
    json!({"repository": {"databaseId": 55}, "s0": {"nodes": pulls}, "s1": {"nodes": []}, "s2": {"nodes": []}, "s3": {"nodes": []}})
}

fn ask() -> PulseAsk {
    PulseAsk { since: "2026-01-05T00:00:00.000Z".into(), prs: true, threads: vec![key(12)], ..PulseAsk::default() }
}

#[test]
fn a_pulse_tells_what_changed() {
    let other = |id: u32, more: Value| {
        let mut out = issue(id, "Other", json!({"assignees": [], "milestone": null, "updated_at": "2026-01-05T11:00:00Z"}));
        github_web::merge(&mut out, more);
        out
    };
    let rows = json!([
        other(12, json!({"pull_request": {}, "assignees": [{"login": "ana"}]})),
        other(8, json!({})),
        other(9, json!({"milestone": {"number": 3, "title": "v2"}})),
        other(10, json!({})),
        issue(7, "Fly", json!({}))
    ]);
    let web = Web::default().get("/issues", rows).graph(LISTS, lists(json!([pull(12, json!({}))]))).graph(TALK, talk());
    let ask = PulseAsk { items: vec![(ORG.into(), 8)], sprint: Some((ORG.into(), "v2".into())), ..ask() };
    let pulse = GitHub.pulse(&web, found(), &ask);
    assert_eq!(pulse.items.iter().map(|i| i.id).collect::<Vec<_>>(), [8, 9, 7]);
    let reader = format!("{ORG}/github:github.com/ana");
    assert_eq!(pulse.looked, [(reader, xtstack_core::dates::millis("2026-01-05T11:00:00Z"))]);
    assert_eq!(pulse.prs.as_ref().unwrap()[0].0.id, 12);
    assert_eq!(pulse.whole, [ORG]);
    assert_eq!((pulse.threads[0].open, pulse.threads[0].latest.as_str()), (1, "2026-01-04T00:00:00Z"));
    assert!(pulse.trouble.is_empty() && !pulse.failed);
    assert_eq!(web.count("since=2026-01-05T00:00:00Z"), 1);

    let again = GitHub.pulse(&web, found(), &ask);
    let mark = pulse.prs.unwrap()[0].1;
    assert_eq!(again.prs.unwrap()[0].1, mark, "the mark stays while nothing changes");
    let web = Web::default().graph(LISTS, lists(json!([pull(12, json!({"isDraft": true}))])));
    assert_ne!(GitHub.pulse(&web, found(), &ask).prs.unwrap()[0].1, mark, "a draft is another mark");
}

#[test]
fn a_pulse_that_comes_too_early_asks_nothing() {
    let web = Web::with_memo().get("/issues", json!([])).graph(LISTS, lists(json!([]))).graph(TALK, talk());
    let first = GitHub.pulse(&web, found(), &ask());
    assert!(first.prs.is_some() && first.looked.len() == 1);
    let sent = web.seen.lock().unwrap().len();
    let second = GitHub.pulse(&web, found(), &ask());
    assert_eq!(web.seen.lock().unwrap().len(), sent);
    assert!(second.prs.is_none() && second.looked.is_empty() && second.whole.is_empty() && !second.failed);
}

#[test]
fn a_limit_holds_every_repository_of_the_token() {
    let limited = HttpResponse { retry_after: Some(90), ..reply(403, json!({"message": "You have exceeded a secondary rate limit"})) };
    let web = Web::with_memo().on(Method::Get, "/issues", limited).graph(LISTS, lists(json!([])));
    let mut two = found();
    two.connections.push(connection("github:acme/plans", "t-ana", "ana"));
    let only_items = PulseAsk { prs: false, threads: Vec::new(), ..ask() };
    let pulse = GitHub.pulse(&web, two.clone(), &only_items);
    assert!(pulse.failed);
    assert!(pulse.trouble.iter().all(|t| !t.refused && t.retry_after.is_some_and(|wait| (85..=91).contains(&wait))), "{:?}", pulse.trouble);
    let sent = web.seen.lock().unwrap().len();
    let quiet = GitHub.pulse(&web, two, &ask());
    assert_eq!(web.seen.lock().unwrap().len(), sent, "nothing goes out while the token waits");
    assert!(!quiet.failed && quiet.trouble.is_empty());
}

#[test]
fn a_pulse_does_not_try_again_by_itself() {
    let web = Web::default().on(Method::Get, "/issues", reply(503, json!({})));
    let pulse = GitHub.pulse(&web, found(), &PulseAsk { prs: false, threads: Vec::new(), ..ask() });
    assert_eq!(web.count("/issues?"), 1);
    assert!(pulse.failed && !pulse.trouble[0].refused);
}

#[test]
fn a_repository_is_whole_only_when_each_account_answered() {
    let mut both = found();
    both.connections.push(connection(ORG, "t-old", "bob"));
    let web = Web::default().get("/issues", json!([])).graph(LISTS, lists(json!([])));
    let pulse = GitHub.pulse(&web, both.clone(), &ask());
    assert!(pulse.prs.is_some() && pulse.whole.is_empty());
    assert!(pulse.trouble.iter().any(|t| t.refused));
    both.routes = vec![route("ana", "ana")];
    assert_eq!(GitHub.pulse(&web, both, &ask()).whole, [ORG]);
    let skip = PulseAsk { skip: vec![format!("{ORG}/github:github.com/ana")], ..ask() };
    let before = web.seen.lock().unwrap().len();
    GitHub.pulse(&web, found(), &skip);
    assert_eq!(web.seen.lock().unwrap().len(), before);
}

fn home_web(comments: Value) -> Web {
    let at = |ago: i64| iso(now() - ago);
    let done = issue(9, "Done", json!({"state": "closed", "state_reason": "completed", "closed_at": at(HOUR)}));
    let dropped = issue(10, "Dropped", json!({"state": "closed", "state_reason": "not_planned", "closed_at": at(HOUR)}));
    let links = repo(json!({
        "i7": {"closedByPullRequestsReferences": {"nodes": [{"number": 12, "state": "MERGED", "closedAt": "2026-01-05T00:00:00Z", "repository": {"nameWithOwner": "acme/rocket"}}]}},
        "i9": {"closedByPullRequestsReferences": {"nodes": []}}
    }));
    with_pull(Web::default(), json!({}))
        .on(Method::Get, "/issues?state=open&assignee=ana", reply(200, json!([issue(7, "Fly", json!({"comments": 1}))])))
        .on(Method::Get, "/issues?state=closed&assignee=ana", reply(200, json!([done, dropped])))
        .on(Method::Get, "mentioned=ana", reply(200, json!([])))
        .on(
            Method::Get,
            "/issues?state=all&mentioned=ana",
            reply(200, json!([issue(20, "Theirs", json!({"assignees": [], "comments": 1}))])),
        )
        .get("/issues/7/comments", comments.clone())
        .get("/issues/20/comments", comments)
        .get(
            "/milestones",
            json!([
                {"number": 3, "title": "v2", "state": "open", "created_at": at(48 * HOUR), "due_on": at(-48 * HOUR)},
                {"number": 4, "title": "later", "state": "open", "created_at": at(48 * HOUR), "due_on": null}
            ]),
        )
        .graph(LISTS, lists(json!([pull(12, json!({}))])))
        .graph("closedByPullRequestsReferences", links)
        .graph("p12:pullRequest", repo(json!({"p12": pull(12, json!({}))})))
}

#[test]
fn home_has_your_work_and_the_mentions() {
    let web = home_web(json!([github_web::comment(1, "bob", "Hey @Ana, look")]));
    let ask = HomeAsk { since: iso(now() - 5 * HOUR), deep: true, ..HomeAsk::default() };
    let load = GitHub.home(&web, found(), &ask);
    let data = &load.data;
    assert!(data.problems.is_empty(), "{:?}", data.problems);
    assert_eq!((data.me[0].account.as_str(), data.me[0].id.as_str(), &data.sources[0].state), ("ana", "ana", &SourceState::Ok));
    let items: Vec<_> = data.items.iter().map(|w| (w.item.id, w.category.as_str(), w.done.is_some())).collect();
    assert_eq!(items, [(7, "InProgress", false), (9, "Completed", true)]);
    let linked = data.items[0].prs.as_ref().unwrap();
    assert_eq!((linked[0].org.as_str(), linked[0].id, linked[0].status), (ORG, 12, Some(PrStatus::Completed)));
    assert_eq!(data.sprints.iter().map(|s| s.sprint.name.as_str()).collect::<Vec<_>>(), ["v2"]);
    let watch = &data.prs[0];
    assert!(!watch.mine && watch.checks.is_some() && watch.threads.is_some());
    assert_eq!((watch.creator.as_str(), watch.pushed.as_deref()), ("bob", Some("2026-01-04T00:00:00Z")));
    assert_eq!(watch.reviewers[0].vote, Vote::NoVote);
    // The first look only counts the comments, so an old one is no news.
    assert_eq!((data.mentions[0].item.id, &data.mentions[0].others), (20, &None));

    let known = json!({"looked": 1, "orgs": [ORG], "items": {format!("{ORG}/7"): {"comments": 0}, format!("{ORG}/20"): {"comments": 0}}});
    let marks: Marks = serde_json::from_value(known).unwrap();
    let mut before = data.clone();
    before.items[0].comments = 0;
    before.mentions[0].comments = 0;
    let load = GitHub.home(&web, found(), &HomeAsk { deep: false, before: Some(Box::new(before)), marks, ..ask.clone() });
    let said = load.data.mentions[0].others.as_ref().unwrap();
    assert_eq!((said.len(), said[0].mentions_me, said[0].by.as_str()), (1, true, "bob"));
    assert!(load.data.items[0].others.is_some());
    assert_eq!(load.data.sprints, data.sprints);
    assert_eq!(web.count("/milestones"), 1, "the sprints are read only for a deep look");
}

#[test]
fn a_failure_of_the_code_is_told_and_the_items_stay() {
    let web = Web::default().get("/issues", json!([])).graph_reply(LISTS, reply(500, json!({})));
    let load = GitHub.home(&web, found(), &HomeAsk::default());
    assert!(matches!(load.data.sources[0].state, SourceState::Failed(_)));
    assert!(!load.data.problems.is_empty());
    let mut old = found();
    old.connections[0] = connection(ORG, "t-old", "ana");
    let load = GitHub.home(&Web::default(), old, &HomeAsk::default());
    assert!(matches!(&load.data.sources[0].state, SourceState::Failed(why) if why.contains("401")));
}

#[test]
fn mentions_name_your_login_only() {
    use xtstack_core::data::read_dispatch::{Data, Read};
    let when = iso(now() - HOUR);
    let said =
        |id: u64, by: &str, body: &str| json!({"id": id, "body": body, "user": {"login": by}, "created_at": when, "updated_at": when});
    let web = Web::default().get("/issues", json!([issue(20, "Theirs", json!({"comments": 4}))])).get(
        "/issues/20/comments",
        json!([said(1, "bob", "@ana see"), said(2, "bob", "@ana-lee see"), said(3, "ana", "@ana me"), said(4, "bob", "mail x@ana.test")]),
    );
    let Data::Mentions(all) = GitHub.read(&web, found(), &Read::Mentions { place: github_web::place(), days: 7 }).unwrap() else {
        panic!()
    };
    assert_eq!(all.iter().map(|(item, c)| (item.id, c.id)).collect::<Vec<_>>(), [(20, 1)]);
}
