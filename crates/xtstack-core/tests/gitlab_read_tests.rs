use std::sync::Mutex;

use gitlab_samples::*;
use serde_json::json;
use support::{Fake, bytes, json as reply, status};
use xtstack_core::accounts::account_book::{Place, Reach};
use xtstack_core::accounts::credentials::{Import, Secret};
use xtstack_core::ado_http::client::{HttpResponse, Method::Get};
use xtstack_core::connectors::connector::Asked;
use xtstack_core::connectors::dispatch;
use xtstack_core::data::live_pulse::PulseAsk;
use xtstack_core::data::read_dispatch::{Data, Read, Reply, Request};
use xtstack_core::home::read_home::HomeAsk;
use xtstack_core::model::*;
use xtstack_core::work_items::read_item_lists::TaskFilter;
use xtstack_core::work_items::search_items::Link;

#[path = "support/gitlab_samples.rs"]
mod gitlab_samples;
mod support;

fn wanted(id: u32) -> ItemRef {
    ItemRef {
        org: ORG.into(),
        project: "web".into(),
        account: "sam".into(),
        id,
        kind: String::new(),
        title: String::new(),
        state: String::new(),
        assigned_to: String::new(),
        remaining: None,
    }
}

fn read(fake: &Fake, what: Read) -> Result<Data, String> {
    dispatch::read(fake, found(), &what)
}

/// Every request goes to the host of the connection, with the token in its header and never in the address.
fn check_requests(fake: &Fake) {
    for request in fake.seen.lock().unwrap().iter() {
        assert!(request.url.starts_with("https://git.example.org/"), "{}", request.url);
        assert!(!request.url.contains("glpat"), "{}", request.url);
        assert!(request.headers.contains(&("Authorization".into(), "Bearer glpat-sam".into())));
    }
}

#[test]
fn verify_reads_the_account_and_says_when_the_token_cannot_write() {
    let fake = signed()
        .on(Get, "/personal_access_tokens/self", reply(json!({"scopes": ["read_api"]})))
        .on(Get, "Fweb/pipelines", status(403))
        .on(Get, "Fweb/issues", reply(json!([])))
        .on(Get, "Fweb/merge_requests", reply(json!([])))
        .on(Get, "team%2Fapps%2Fweb", reply(project(json!({}))));
    let token = Secret::new("glpat-sam".into());
    let asked = Asked { org: ORG, token: &token, account: None, projects: &["web".to_owned()] };
    let verdict = dispatch::verify(&fake, &asked).unwrap();
    assert_eq!((verdict.account.as_str(), verdict.display_name.as_str()), ("sam", "Sam Lee"));
    assert_eq!(verdict.projects, ["web"]);
    let access = &verdict.access[0];
    assert_eq!((access.work.reach, access.code.reach, access.build.reach), (Reach::Reads, Reach::Reads, Reach::NoAccess));
    assert!(access.work.note.contains("cannot change") || access.work.note.contains("not change"), "{}", access.work.note);
    assert!(fake.urls().iter().any(|u| u.starts_with(API)), "the whole path of the subgroup is encoded: {:?}", fake.urls());
    check_requests(&fake);

    let refused = Fake::default().on(Get, "/api/v4/user", status(401));
    let trouble = dispatch::verify(&refused, &asked).err().unwrap();
    assert!(trouble.cause.contains("refused the token"), "{}", trouble.cause);
}

fn lists() -> Fake {
    let mine = with(merge_request(12), json!({"title": "Tidy up", "author": sam(), "reviewers": []}));
    let other = with(merge_request(13), json!({"reviewers": []}));
    signed()
        .on(Get, "/issues?scope=all&state=opened&assignee_id=7", reply(json!([issue(5)])))
        .on(Get, "state=merged", reply(json!([])))
        .on(Get, "/merge_requests?scope=all", reply(json!([merge_request(11), mine, other])))
        .on(Get, "/merge_requests/11/reviewers", reply(json!([{"user": sam(), "state": "requested_changes"}])))
        .on(Get, "/merge_requests/11/discussions", reply(json!([{"id": "abc1", "notes": [note(4_294_967_300, kim(), "Why?")]}])))
        .on(Get, "/merge_requests/12/discussions", reply(json!([])))
}

#[test]
fn a_snapshot_holds_your_issues_and_your_merge_requests_by_their_short_numbers() {
    let fake = lists();
    let early = Mutex::new(Vec::new());
    let out = dispatch::snapshot(&fake, found(), Some(&|first: Snapshot| early.lock().unwrap().push(first)));
    assert_eq!(out.errors, Vec::<String>::new());
    let item = &out.work_items[0];
    assert_eq!((item.org.as_str(), item.project.as_str(), item.id, item.rev), (ORG, "web", 5, REV));
    assert_eq!((item.kind.as_str(), item.state.as_str(), item.assigned_to.as_str()), ("Issue", "Open", "Sam Lee"));
    assert_eq!((item.iteration.as_str(), item.tags.as_str()), ("Sprint 4", "bug; team::web"));
    assert_eq!(item.description_html, "<p>Steps <strong>here</strong></p>");
    assert_eq!(item.finish_date.as_deref(), Some("2026-05-20T00:00:00Z"));
    assert_eq!(item.remaining_work.map(|h| h.get()), Some(1.5));

    let ids: Vec<u32> = out.pull_requests.iter().map(|p| p.id).collect();
    assert_eq!(ids, [11, 12], "one that does not concern you stays out");
    let pr = &out.pull_requests[0];
    assert_eq!((pr.title.as_str(), pr.my_vote, pr.open_threads, pr.threads_loaded), ("New login", Some(Vote::Waiting), 1, true));
    assert_eq!(out.pull_requests[1].my_vote, None);
    let early = early.into_inner().unwrap();
    assert_eq!(early.len(), 1);
    assert!(!early[0].pull_requests[0].threads_loaded);
    check_requests(&fake);
}

#[test]
fn an_account_that_is_not_chosen_fails_in_silence() {
    let refused = |routes: Vec<Place>| {
        let fake = signed().on(Get, "/issues", status(403)).on(Get, "/merge_requests", status(403));
        dispatch::snapshot(&fake, Import { routes, ..found() }, None).faults.len()
    };
    let other = Place { org: ORG.into(), project: "web".into(), work: Some("kim".into()), code: Some("kim".into()), confirmed: true };
    assert_eq!(refused(vec![other]), 0);
    assert_eq!(refused(Vec::new()), 2);
}

#[test]
fn a_part_of_the_lists_that_fails_is_named() {
    let fake = signed().on(Get, "/issues", status(500));
    let lists = dispatch::items(&fake, &found(), &[]);
    assert_eq!(lists.missing, [(ORG.to_owned(), "web".to_owned())]);
    assert!(lists.again);
}

#[test]
fn an_issue_comes_with_comments_history_and_links() {
    let system = with(note(3, kim(), "assigned to @sam"), json!({"system": true}));
    let blocks = with(issue(6), json!({"link_type": "blocks", "issue_link_id": 77}));
    let fake = signed()
        .on(Get, "/issues/5/notes", reply(json!([note(2, sam(), "Look at `main`"), system])))
        .on(
            Get,
            "/issues/5/resource_label_events",
            reply(json!([
                {"user": kim(), "created_at": "2026-05-03T10:00:00.000Z", "action": "remove", "label": {"name": "old"}}
            ])),
        )
        .on(
            Get,
            "/issues/5/resource_state_events",
            reply(json!([
                {"user": kim(), "created_at": "2026-05-03T11:00:00.000Z", "state": "closed"}
            ])),
        )
        .on(Get, "/issues/5/resource_milestone_events", reply(json!([])))
        .on(Get, "/issues/5/links", reply(json!([blocks])))
        .on(Get, "/issues/5/related_merge_requests", reply(json!([merge_request(11)])))
        .on(Get, "Fweb/issues/5", reply(issue(5)));
    let detail = dispatch::item_detail(&fake, found(), &wanted(5)).unwrap();
    assert_eq!(detail.errors, Vec::<String>::new());
    assert_eq!(detail.comments.len(), 1);
    assert_eq!(detail.comments[0].body, "<p>Look at <code>main</code></p>");
    let fields: Vec<&str> = detail.history.iter().map(|h| h.changes[0].field.as_str()).collect();
    assert_eq!(fields, ["State", "Tags", "Activity"]);
    assert!(matches!(&detail.links[0], ItemLink { relation, target: LinkTarget::Item(item) } if relation == "Blocks" && item.id == 6));
    assert!(matches!(&detail.links[1].target, LinkTarget::PullRequest { id: 11, .. }));
}

#[test]
fn a_form_gives_text_as_html_and_marks_your_comments() {
    let text = "See ![shot](/uploads/abc123/shot.png)";
    let fake = signed()
        .on(Get, "/issues/5/notes", reply(json!([note(9, sam(), "Mine"), note(8, kim(), "Theirs")])))
        .on(Get, "/issues/5/links", reply(json!([])))
        .on(Get, "Fweb/issues/5", reply(with(issue(5), json!({"description": text}))));
    let Data::Form(form) = read(&fake, Read::Form(wanted(5))).unwrap() else { panic!() };
    let page = "https://git.example.org/team/apps/web/uploads/abc123/shot.png";
    assert!(form.item.description_html.contains(page), "{}", form.item.description_html);
    assert_eq!(form.files.iter().map(|f| (f.url.as_str(), f.name.as_str())).collect::<Vec<_>>(), [(page, "shot.png")]);
    assert_eq!(form.comments.iter().map(|c| c.mine).collect::<Vec<_>>(), [true, false]);
    assert_eq!(form.assignee.as_ref().map(|p| p.unique.as_str()), Some("sam"));
    assert!(form.markdown.is_empty());
    assert!(form.notes[0].contains("1 more assignees"), "{:?}", form.notes);
}

#[test]
fn a_file_is_read_only_from_this_project_and_a_picture_only_from_this_host() {
    let file = |url: &str| Read::File { place: place(), url: url.into(), max_bytes: 100 };
    let fake = signed()
        .on(Get, "Fweb/uploads/abc123/shot.png", bytes(b"png"))
        .on(Get, "/members/all", reply(json!([sam(), kim()])))
        .on(Get, "/uploads/-/user/7.png", bytes(b"face"))
        .on(Get, "team%2Fapps%2Fweb", reply(project(json!({}))));
    for url in ["/uploads/abc123/shot.png", "https://git.example.org/team/apps/web/uploads/abc123/shot.png"] {
        assert_eq!(read(&fake, file(url)), Ok(Data::File(b"png".to_vec())));
    }
    assert_eq!(read(&fake, file("https://git.example.org/-/project/31/uploads/abc123/shot.png")), Ok(Data::File(b"png".to_vec())));
    for url in [
        "https://evil.example.net/uploads/abc123/shot.png",
        "https://git.example.org/-/project/32/uploads/abc123/shot.png",
        "https://git.example.org/team/apps/web/uploads/../secret",
        "https://git.example.org/team/apps/web/-/raw/main/a.txt",
    ] {
        assert!(read(&fake, file(url)).is_err(), "{url}");
    }
    let face = |wanted: &str| read(&fake, Read::Avatar { org: ORG.into(), wanted: wanted.into() });
    assert_eq!(face("sam"), Ok(Data::File(b"face".to_vec())));
    assert_eq!(face("kim"), Ok(Data::File(Vec::new())));
    check_requests(&fake);
}

#[test]
fn a_sprint_is_a_milestone() {
    let fake = signed()
        .on(
            Get,
            "/milestones",
            reply(json!([
                {"id": 62, "title": "Sprint 5", "state": "active", "start_date": "2026-05-15", "due_date": "2026-05-29"},
                {"id": 61, "title": "Sprint 4", "state": "active", "start_date": "2026-05-01", "due_date": "2026-05-14"}
            ])),
        )
        .on(Get, "/issues?scope=all&state=all&order_by=updated_at&milestone=Sprint%204", reply(json!([issue(5), issue(6)])));
    let Reply::Sprints(plan) = dispatch::answer(&fake, found(), &Request::Sprints { place: place(), team: None }).unwrap() else {
        panic!()
    };
    assert_eq!(plan.sprints.iter().map(|s| s.path.as_str()).collect::<Vec<_>>(), ["Sprint 4", "Sprint 5"]);
    let ask = Request::SprintItems { place: place(), team: None, sprint: plan.sprints[0].clone() };
    let Reply::Items(items) = dispatch::answer(&fake, found(), &ask).unwrap() else { panic!() };
    assert_eq!(items.rows, [(5, None), (6, None)]);
    let Data::Tree(tree) = read(&fake, Read::Iterations(place())).unwrap() else { panic!() };
    assert_eq!(tree.children.len(), 2);
}

#[test]
fn issues_are_found_by_number_word_and_filter() {
    let other = with(issue(6), json!({"labels": [], "title": "Logout"}));
    let fake = signed()
        .on(Get, "&search=5", reply(json!([])))
        .on(Get, "/issues?scope=all&state=closed", reply(json!([])))
        .on(Get, "/issues?scope=all&state=all", reply(json!([issue(5), other])))
        .on(Get, "Fweb/issues/5", reply(issue(5)))
        .on(Get, "Fweb/merge_requests/5", status(404));
    let Data::Items(items) = read(&fake, Read::Search { place: place(), words: "5".into() }).unwrap() else { panic!() };
    assert_eq!(items.items[0].id, 5);
    let filter = TaskFilter { tags: vec!["bug".into()], ..TaskFilter::default() };
    let Reply::Items(items) = dispatch::answer(&fake, found(), &Request::FilterTasks { places: vec![place()], filter }).unwrap() else {
        panic!()
    };
    assert_eq!(items.items.iter().map(|i| i.id).collect::<Vec<_>>(), [5]);
    let Data::Any(any) = read(&fake, Read::Any(Link::Item { org: ORG.into(), id: 5 })).unwrap() else { panic!() };
    assert_eq!((any.items.len(), any.prs.len()), (1, 0));
    let Data::Any(none) = read(&fake, Read::Any(Link::Pr { org: ORG.into(), id: 5 })).unwrap() else { panic!() };
    assert!(none.notes[0].contains("has no 5"), "{:?}", none.notes);
}

#[test]
fn what_gitlab_does_not_have_gets_a_reason() {
    let fake = signed();
    for what in [Read::Areas(place()), Read::Boards { place: place(), team: None }] {
        assert!(read(&fake, what).unwrap_err().starts_with("GitLab has no "));
    }
    let run = Request::Run { place: place(), team: None, text: "SELECT".into() };
    assert_eq!(dispatch::answer(&fake, found(), &run).err().as_deref(), Some("GitLab has no queries in XTStack."));
    assert_eq!(fake.urls(), Vec::<String>::new());
}

#[test]
fn home_knows_mentions_sprints_threads_and_what_was_closed_today() {
    let closed = with(issue(9), json!({"state": "closed", "closed_at": "2026-05-04T09:00:00.000Z"}));
    let before = with(issue(10), json!({"state": "closed", "closed_at": "2026-04-01T09:00:00.000Z"}));
    let when = xtstack_core::dates::iso(xtstack_core::dates::now() - 60_000);
    let todo = json!({
        "action_name": "mentioned", "author": kim(), "body": "@sam please look", "created_at": when, "target": issue(20),
        "project": {"path_with_namespace": "team/apps/web"},
        "target_url": "https://git.example.org/team/apps/web/-/issues/20#note_33"
    });
    let elsewhere = with(todo.clone(), json!({"project": {"path_with_namespace": "team/other"}}));
    let fake = signed()
        .on(Get, "/todos?type=Issue&action=mentioned&state=pending", reply(json!([todo, elsewhere])))
        .on(Get, "/todos", reply(json!([])))
        .on(
            Get,
            "/milestones",
            reply(json!([{"id": 61, "title": "Always", "state": "active", "start_date": "2020-01-01", "due_date": "2099-01-01"}])),
        )
        .on(Get, "/issues?scope=all&state=closed", reply(json!([closed, before])))
        .on(Get, "/issues?scope=all&state=opened", reply(json!([issue(5)])))
        .on(Get, "state=merged", reply(json!([])))
        .on(Get, "/merge_requests?scope=all", reply(json!([merge_request(11)])))
        .on(Get, "/merge_requests/11/reviewers", reply(json!([{"user": sam(), "state": "unreviewed"}])))
        .on(Get, "/merge_requests/11/approvals", reply(json!({"approved_by": []})))
        .on(Get, "/merge_requests/11/discussions", reply(json!([{"id": "abc1", "notes": [note(41, sam(), "Why?")]}])))
        .on(Get, "/merge_requests/11/versions", reply(versions()))
        .on(
            Get,
            "/merge_requests/11/commits",
            reply(json!([
                {"id": "c1", "author_name": "Kim Roe", "author_email": "kim@example.org", "message": "One", "authored_date": CHANGED}
            ])),
        )
        .on(Get, "Fweb/merge_requests/11", reply(merge_request(11)))
        .on(Get, "team%2Fapps%2Fweb", reply(project(json!({}))));
    let ask = HomeAsk { since: "2026-05-04T00:00:00.000Z".into(), deep: true, ..HomeAsk::default() };
    let load = dispatch::home(&fake, found(), &ask);
    let data = load.data;
    assert_eq!(data.problems, Vec::<String>::new());
    assert_eq!(data.sprints.iter().map(|s| s.sprint.name.as_str()).collect::<Vec<_>>(), ["Always"]);
    assert_eq!(data.items.iter().map(|w| (w.item.id, w.done.is_some())).collect::<Vec<_>>(), [(5, false), (9, true)]);
    assert_eq!(data.mentions.iter().map(|w| w.item.id).collect::<Vec<_>>(), [20]);
    let watch = &data.prs[0];
    assert!(!watch.mine);
    assert_eq!(watch.reviewers[0].vote, Vote::NoVote);
    assert_eq!(watch.checks.as_ref().map(|c| c[0].name.as_str()), Some("Pipeline"));
    assert_eq!(watch.pr.main_contributor, "Kim Roe");
    assert_eq!(watch.pushed.as_deref(), Some("2026-05-03T08:00:00.000Z"));
    check_requests(&fake);

    let count = fake.urls().len();
    let again = HomeAsk { deep: false, before: Some(Box::new(data)), ..ask };
    let data = dispatch::home(&fake, found(), &again).data;
    let new = fake.urls().split_off(count);
    assert!(!new.iter().any(|u| u.contains("discussions") || u.contains("commits") || u.contains("milestones")), "{new:?}");
    assert_eq!((data.sprints.len(), data.prs[0].threads.as_ref().map(Vec::len)), (1, Some(1)));
}

fn pulse_ask() -> PulseAsk {
    PulseAsk { since: "2026-05-04T09:00:00.000Z".into(), prs: true, items: vec![(ORG.into(), 6)], ..PulseAsk::default() }
}

#[test]
fn the_pulse_keeps_its_own_pace() {
    let stranger = json!({"assignees": [kim()]});
    let changed = json!([issue(5), with(issue(6), stranger.clone()), with(issue(7), stranger)]);
    let web = Keeping::new(lists().on(Get, "/issues?scope=all&state=all", reply(changed)));
    let first = dispatch::pulse(&web, found(), &pulse_ask());
    assert_eq!(first.items.iter().map(|i| i.id).collect::<Vec<_>>(), [5, 6], "yours, and the one on the screen");
    assert_eq!(first.prs.as_ref().map(Vec::len), Some(2));
    assert_eq!(first.prs.as_ref().unwrap()[0].0.my_vote, Some(Vote::Waiting));
    assert_eq!(first.whole, [ORG]);
    assert_eq!((first.looked.len(), first.failed), (1, false));

    let count = web.fake.urls().len();
    for _ in 0..5 {
        let next = dispatch::pulse(&web, found(), &pulse_ask());
        assert!(next.prs.is_none() && next.looked.is_empty() && !next.failed && next.trouble.is_empty());
    }
    assert_eq!(web.fake.urls().len(), count, "a look two seconds later asks nothing");
}

#[test]
fn the_pulse_waits_as_long_as_gitlab_asks_and_never_blocks() {
    let slow = HttpResponse { retry_after: Some(90), ..status(429) };
    let web = Keeping::new(signed().on(Get, "/issues", slow));
    let pulse = dispatch::pulse(&web, found(), &pulse_ask());
    assert!(pulse.failed);
    assert_eq!((pulse.trouble[0].retry_after, pulse.trouble[0].refused), (Some(90), false));
    assert!(web.fake.pauses.lock().unwrap().is_empty());
    let count = web.fake.urls().len();
    dispatch::pulse(&web, found(), &PulseAsk { prs: false, ..pulse_ask() });
    assert_eq!(web.fake.urls().len(), count);
}

#[test]
fn merge_requests_that_are_off_do_not_stop_the_issues() {
    let web = Keeping::new(signed().on(Get, "/issues", reply(json!([issue(5)]))).on(Get, "/merge_requests", status(403)));
    let pulse = dispatch::pulse(&web, found(), &pulse_ask());
    assert_eq!((pulse.items.len(), pulse.prs.is_none(), pulse.trouble.len(), pulse.failed), (1, true, 0, false));
}
