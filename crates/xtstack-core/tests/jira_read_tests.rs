#[path = "support/jira_site.rs"]
mod jira;
mod support;

use jira::{EMAIL, ME, ORG, ROOT, doc, found, issue, issues, person, place, queries, reference, said, site, status as state};
use serde_json::json;
use support::{Fake, bytes, json as ok, status};
use xtstack_core::accounts::account_book::Reach;
use xtstack_core::accounts::credentials::Secret;
use xtstack_core::ado_http::client::Method;
use xtstack_core::connectors::connector::{Asked, Connector};
use xtstack_core::connectors::jira::Jira;
use xtstack_core::data::read_dispatch::{Data, Read, Reply, Request};
use xtstack_core::data::write_edits::field;
use xtstack_core::model::{Hours, LinkTarget, Sprint};
use xtstack_core::work_items::read_item_lists::TaskFilter;
use xtstack_core::work_items::search_items::Link;

fn read(web: &Fake, wanted: &Read) -> Data {
    Jira.read(web, found(), wanted).unwrap()
}

fn verify(web: &Fake, account: Option<&str>) -> Result<xtstack_core::accounts::check_access::Verdict, String> {
    let token = Secret::new("secret".into());
    Jira.verify(web, &Asked { org: ORG, token: &token, account, projects: &[] }).map_err(|t| format!("{} {}", t.cause, t.fix))
}

#[test]
fn verify_names_the_account_and_says_what_it_can_read() {
    let web = site(Fake::default()).on(Method::Get, "/rest/api/3/project/KEY", ok(json!({"id": "1", "key": "KEY"})));
    let verdict = verify(&web, Some(EMAIL)).unwrap();
    assert_eq!((verdict.id.as_str(), verdict.account.as_str(), verdict.display_name.as_str()), (ME, EMAIL, "Ann"));
    assert_eq!((verdict.access[0].work.reach, verdict.access[0].code.reach), (Reach::Reads, Reach::Untested));
    let seen = web.seen.lock().unwrap();
    assert!(seen.iter().all(|r| r.url.starts_with(&format!("{ROOT}/")) && r.headers.contains(&("Authorization".into(), jira::signed()))));
}

#[test]
fn verify_explains_a_missing_email_a_bad_token_and_a_hidden_project() {
    assert!(verify(&Fake::default(), None).unwrap_err().contains("email"));
    let web = Fake::default().on(Method::Get, "/myself", status(401));
    assert!(verify(&web, Some(EMAIL)).unwrap_err().contains("API token"));
    let hidden = site(Fake::default());
    assert_eq!(verify(&hidden, Some(EMAIL)).unwrap().access[0].work.reach, Reach::NotFound);
}

#[test]
fn a_snapshot_lists_the_open_issues_of_the_user() {
    let web = site(Fake::default().on(Method::Post, "/search/jql", issues(json!([issue(12, json!({}))]))));
    let out = Jira.snapshot(&web, found(), None);
    assert_eq!(out.errors, Vec::<String>::new());
    assert_eq!((out.accounts.len(), &out.projects[0]), (1, &place()));
    let item = &out.work_items[0];
    assert_eq!((item.id, item.org.as_str(), item.project.as_str(), item.account.as_str()), (12, ORG, "KEY", EMAIL));
    assert_eq!((item.kind.as_str(), item.state.as_str(), item.rev), ("Story", "In Progress", jira::REV));
    assert_eq!((item.iteration.as_str(), item.area.as_str(), item.priority), ("Sprint 5", "Shop", Some(2)));
    assert_eq!((item.remaining_work, item.original_estimate), (Hours::new(1.5), Hours::new(8.0)));
    assert_eq!(item.description_html, "<p>Old text</p>");
    assert!(queries(&web)[0].contains("assignee = currentUser() AND statusCategory != Done"));
}

#[test]
fn a_long_list_is_read_page_by_page() {
    let page = |id: u32, next: Option<&str>| ok(json!({"issues": [issue(id, json!({}))], "nextPageToken": next, "isLast": next.is_none()}));
    let web = Fake::default().on(Method::Post, "/search/jql", page(1, Some("t2"))).on(Method::Post, "/search/jql", page(2, None));
    let web = site(web);
    assert_eq!(Jira.snapshot(&web, found(), None).work_items.len(), 2);
    let seen = web.seen.lock().unwrap();
    let last = seen.iter().rfind(|r| r.url.ends_with("/search/jql")).unwrap();
    assert_eq!(jira::body(last)["nextPageToken"], "t2");
}

#[test]
fn a_refused_list_is_missing_and_not_empty() {
    let web = site(Fake::default().on(Method::Post, "/search/jql", status(403)));
    let lists = Jira.items(&web, &found(), &[]);
    assert_eq!((lists.missing, lists.again), (vec![(ORG.to_owned(), "KEY".to_owned())], false));
    let web = site(Fake::default().on(Method::Post, "/search/jql", status(500)));
    assert!(Jira.items(&web, &found(), &[]).again);
    assert_eq!(Jira.snapshot(&web, found(), None).faults.len(), 1);
}

fn full() -> Fake {
    let all = issue(
        12,
        json!({
            "parent": {"key": "KEY-3", "fields": {"summary": "Shop", "status": state("To Do"), "issuetype": {"name": "Epic"}}},
            "issuelinks": [
                {"id": "900", "type": {"id": "1", "name": "Blocks", "inward": "is blocked by", "outward": "blocks"},
                 "inwardIssue": {"key": "KEY-4", "fields": {"summary": "First", "status": state("Done"), "issuetype": {"name": "Bug"}}}},
                {"id": "901", "type": {"id": "2", "name": "Relates", "inward": "relates to", "outward": "relates to"},
                 "outwardIssue": {"key": "OPS-8", "fields": {"summary": "Far", "status": state("To Do"), "issuetype": {"name": "Task"}}}},
            ],
            "attachment": [{"id": "55", "filename": "log.txt", "size": 9}],
            "customfield_10030": {"id": "1", "value": "Blue"},
        }),
    );
    let comments = json!({"total": 2, "comments": [
        {"id": "8", "author": person("712020:bob", "Bob"), "body": said("Why?"), "created": "2026-01-05T10:00:00.000+0000", "updated": "2026-01-05T10:00:00.000+0000"},
        {"id": "7", "author": person(ME, "Ann"), "body": said("Done"), "created": "2026-01-04T10:00:00.000+0000", "updated": "2026-01-04T10:00:00.000+0000"},
    ]});
    let history = json!({"total": 2, "values": [
        {"created": "2026-01-02T10:00:00.000+0000", "author": person(ME, "Ann"), "items": [{"field": "Rank", "fromString": "", "toString": "x"}]},
        {"created": "2026-01-03T10:00:00.000+0000", "author": person("712020:bob", "Bob"), "items": [
            {"field": "status", "from": "1", "fromString": "To Do", "to": "2", "toString": "In Progress"},
            {"field": "timeestimate", "from": "7200", "fromString": "7200", "to": "5400", "toString": "5400"},
        ]},
    ]});
    site(
        Fake::default()
            .on(Method::Get, "/issue/KEY-12?", ok(all))
            .on(Method::Get, "/comment?", ok(comments))
            .on(Method::Get, "/changelog?", ok(history))
            .on(Method::Get, "/remotelink", ok(json!([{"id": 77, "object": {"url": "https://example.com/spec", "title": "Spec"}}])))
            .on(Method::Post, "/search/jql", issues(json!([issue(20, json!({"summary": "Part"}))]))),
    )
}

#[test]
fn the_detail_has_comments_history_and_links() {
    let detail = Jira.item_detail(&full(), found(), &reference(12)).unwrap();
    assert_eq!(detail.errors, Vec::<String>::new());
    assert_eq!((detail.parent.unwrap().id, detail.children[0].id), (3, 20));
    assert_eq!(detail.comments.iter().map(|c| c.author.as_str()).collect::<Vec<_>>(), ["Bob", "Ann"]);
    assert_eq!(detail.history.len(), 1, "a change that the app does not show leaves no empty entry");
    let changes: Vec<_> = detail.history[0].changes.iter().map(|c| (c.field.as_str(), c.old.as_str(), c.new.as_str())).collect();
    assert_eq!(changes, [("State", "To Do", "In Progress"), ("Remaining", "2", "1.5")]);
    let links: Vec<_> = detail.links.iter().map(|l| l.relation.as_str()).collect();
    assert_eq!(links, ["Is blocked by", "Relates to", "Spec"]);
    assert!(matches!(&detail.links[1].target, LinkTarget::Item(i) if i.org == "jira:example.atlassian.net/OPS" && i.id == 8));
}

#[test]
fn a_part_of_the_detail_that_fails_leaves_a_line() {
    let web = site(Fake::default().on(Method::Get, "/issue/KEY-12?", ok(issue(12, json!({})))).on(Method::Get, "/changelog?", status(403)));
    let detail = Jira.item_detail(&web, found(), &reference(12)).unwrap();
    assert_eq!((detail.item.id, detail.errors.len()), (12, 1));
}

#[test]
fn the_form_has_the_fields_files_and_own_comments() {
    let Data::Form(form) = read(&full(), &Read::Form(reference(12))) else { panic!() };
    assert_eq!(form.assignee.as_ref().unwrap().id, ME);
    assert_eq!(form.fields[field::TAGS], "web; pay");
    assert_eq!(form.fields["customfield_10030"], "Blue");
    assert_eq!(form.comments.iter().map(|c| c.mine).collect::<Vec<_>>(), [false, true]);
    let relations: Vec<_> = form.relations.iter().map(|r| (r.rel.as_str(), r.item)).collect();
    assert_eq!(
        relations,
        [
            ("System.LinkTypes.Hierarchy-Reverse", Some(3)),
            ("System.LinkTypes.Hierarchy-Forward", Some(20)),
            ("System.LinkTypes.Dependency-Reverse", Some(4)),
            ("System.LinkTypes.Related", None),
            ("Hyperlink", None),
        ]
    );
    assert_eq!((form.files[0].name.as_str(), form.files[0].size), ("log.txt", 9));

    let url = form.files[0].url.clone();
    let web = site(Fake::default().on(Method::Get, "/attachment/content/55?redirect=false", bytes(b"hi")));
    assert_eq!(read(&web, &Read::File { place: place(), url, max_bytes: 100 }), Data::File(b"hi".to_vec()));
    let strange = Read::File { place: place(), url: "https://evil.example/rest/api/3/attachment/content/55".into(), max_bytes: 100 };
    assert!(Jira.read(&web, found(), &strange).is_err());
    assert!(web.urls().iter().all(|u| u.starts_with(ROOT)));
}

#[test]
fn the_pickers_offer_what_the_project_has() {
    let meta = json!({"total": 4, "fields": [
        {"fieldId": "summary", "name": "Summary", "required": true, "hasDefaultValue": false},
        {"fieldId": "priority", "name": "Priority", "required": false, "defaultValue": {"id": "p3"}, "allowedValues": [{"id": "p1"}, {"id": "p2"}, {"id": "p3"}]},
        {"fieldId": "customfield_10030", "name": "Team", "required": true, "hasDefaultValue": false, "allowedValues": [{"id": "1", "value": "Blue"}, {"id": "2", "value": "Red"}]},
        {"fieldId": "issuetype", "name": "Issue Type", "required": true},
    ]});
    let web = site(
        Fake::default()
            .on(Method::Get, "/createmeta/KEY/issuetypes/11", ok(meta))
            .on(Method::Get, "/project/KEY/components", ok(json!([{"id": "70", "name": "Shop"}])))
            .on(
                Method::Get,
                "/user/assignable/search",
                ok(json!([person(ME, "Ann"), {"accountId": "x", "displayName": "Bot", "accountType": "app"}])),
            )
            .on(Method::Get, "/rest/api/3/label", ok(json!({"values": ["pay", "web"], "isLast": true})))
            .on(Method::Get, "/board?projectKeyOrId=KEY", boards())
            .on(Method::Get, "/board/1/sprint", ok(json!({"values": [{"id": 5, "name": "Sprint 5", "state": "active"}], "isLast": true}))),
    );
    let Data::Kind(kind) = read(&web, &Read::Kind { place: place(), kind: "bug".into() }) else { panic!() };
    assert_eq!(kind.moves["To Do"], ["In Progress", "Done"]);
    assert_eq!(kind.moves[""], ["To Do"]);
    let rules: Vec<_> = kind.fields.iter().map(|f| (f.field.as_str(), f.required, f.allowed.len())).collect();
    assert_eq!(rules, [(field::TITLE, true, 0), (field::PRIORITY, false, 3), ("customfield_10030", true, 2)]);
    assert_eq!(kind.fields[1].default.as_deref(), Some("3"));

    let Data::Tree(areas) = read(&web, &Read::Areas(place())) else { panic!() };
    assert_eq!((areas.name.as_str(), areas.children[0].path.as_str()), ("KEY", "Shop"));
    let Data::Tree(sprints) = read(&web, &Read::Iterations(place())) else { panic!() };
    assert_eq!(sprints.children[0].path, "Sprint 5");
    let Data::People(people) = read(&web, &Read::People { place: place(), wanted: "an".into() }) else { panic!() };
    assert_eq!(people.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), [ME], "an app gets no issues");
    assert_eq!(read(&web, &Read::Tags(place())), Data::Tags(vec!["pay".into(), "web".into()]));
}

fn boards() -> xtstack_core::ado_http::client::HttpResponse {
    ok(json!({"isLast": true, "values": [{"id": 2, "name": "Flow", "type": "kanban"}, {"id": 1, "name": "Team A", "type": "scrum"}]}))
}

#[test]
fn a_board_is_a_team_and_a_kanban_board_is_not_asked_for_sprints() {
    let web = site(
        Fake::default()
            .on(Method::Get, "/board?projectKeyOrId=KEY", boards())
            .on(
                Method::Get,
                "/board/1/sprint?state=closed",
                ok(json!({"values": [{"id": 4, "name": "Sprint 4", "state": "closed"}], "isLast": true})),
            )
            .on(
                Method::Get,
                "/board/1/sprint?state=active",
                ok(json!({"values": [{"id": 5, "name": "Sprint 5", "state": "active"}], "isLast": true})),
            )
            .on(
                Method::Post,
                "/search/jql",
                issues(json!([
                    issue(12, json!({})),
                    issue(13, json!({"customfield_10020": [{"id": 6, "name": "Sprint 6", "state": "active"}]})),
                ])),
            ),
    );
    let Ok(Reply::Sprints(plan)) = Jira.answer(&web, found(), &Request::Sprints { place: place(), team: None }) else { panic!() };
    assert_eq!((plan.team.as_deref(), plan.teams.len()), (Some("Team A"), 2));
    assert_eq!(plan.sprints.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Sprint 4", "Sprint 5"]);
    assert!(!web.urls().iter().any(|u| u.contains("/board/2/sprint")));

    let sprint = plan.sprints[1].clone();
    let Ok(Reply::Items(set)) = Jira.answer(&web, found(), &Request::SprintItems { place: place(), team: None, sprint }) else { panic!() };
    assert_eq!((set.items.len(), set.rows.len(), set.notes.len()), (1, 1, 1));
    assert!(queries(&web).last().unwrap().contains("sprint = 5"));

    let strange = Sprint { id: "5 OR 1=1".into(), ..plan.sprints[1].clone() };
    assert!(Jira.answer(&web, found(), &Request::SprintItems { place: place(), team: None, sprint: strange }).is_err());
}

#[test]
fn words_of_the_user_cannot_change_the_query() {
    let web = site(Fake::default());
    read(&web, &Read::Search { place: place(), words: "pay\" OR project = OPS --".into() });
    let query = queries(&web).pop().unwrap();
    assert_eq!(query.matches('"').count() % 2, 0, "{query}");
    let said = query.split("text ~ ").nth(1).unwrap().split(" ORDER").next().unwrap();
    assert!(said.starts_with('"') && said.ends_with('"') && !said[1..said.len() - 1].contains('"'), "{query}");
}

#[test]
fn a_key_finds_the_issue_also_when_the_search_does_not() {
    let web = site(Fake::default().on(Method::Get, "/issue/KEY-12?", ok(issue(12, json!({})))));
    let Data::Items(set) = read(&web, &Read::Search { place: place(), words: "key-12".into() }) else { panic!() };
    assert_eq!(set.items[0].id, 12);
    let Data::Any(all) = read(&web, &Read::Any(Link::Bare(12))) else { panic!() };
    assert_eq!(all.items.len(), 1);
    let Data::Any(none) = read(&web, &Read::Any(Link::Bare(99))) else { panic!() };
    assert_eq!((none.items.len(), none.notes.len()), (0, 1));
}

#[test]
fn a_filter_only_uses_names_that_the_project_has() {
    let web = site(Fake::default().on(Method::Post, "/search/jql", issues(json!([issue(12, json!({}))]))));
    let ask = |states: &str| Request::FilterTasks {
        places: vec![place()],
        filter: TaskFilter { states: vec![states.into()], assignees: vec![EMAIL.into()], ..TaskFilter::default() },
    };
    let Ok(Reply::Items(set)) = Jira.answer(&web, found(), &ask("progress")) else { panic!() };
    assert_eq!(set.items.len(), 1);
    let query = queries(&web).pop().unwrap();
    assert!(query.contains("status in (\"In Progress\")") && query.contains(&format!("assignee in (\"{ME}\")")), "{query}");
    let Ok(Reply::Items(none)) = Jira.answer(&web, found(), &ask("Blocked")) else { panic!() };
    assert_eq!((none.items.len(), queries(&web).len()), (0, 1), "no query, because nothing can match");
}

#[test]
fn mentions_are_checked_in_the_text() {
    let mention = |id: &str| doc(json!([{"type": "paragraph", "content": [{"type": "mention", "attrs": {"id": id, "text": "@x"}}]}]));
    let one = |id: &str, to: &str| json!({"id": id, "author": person("712020:bob", "Bob"), "body": mention(to), "created": "2026-01-05T10:00:00.000+0000", "updated": "2026-01-05T10:00:00.000+0000"});
    let web = site(Fake::default().on(Method::Post, "/search/jql", issues(json!([issue(12, json!({}))]))).on(
        Method::Get,
        "/comment?",
        ok(json!({"total": 2, "comments": [one("8", ME), one("7", "712020:eve")]})),
    ));
    let Data::Mentions(all) = read(&web, &Read::Mentions { place: place(), days: 7 }) else { panic!() };
    assert_eq!(all.iter().map(|m| (m.0.id, m.1.id)).collect::<Vec<_>>(), [(12, 8)]);
}

#[test]
fn jira_says_that_it_has_no_code() {
    let web = Fake::default();
    let error = Jira.read(&web, found(), &Read::Repos(place())).unwrap_err();
    assert!(error.contains("Jira"), "{error}");
    assert!(Jira.answer(&web, found(), &Request::Queries { place: place() }).is_err());
    assert!(web.urls().is_empty());
}
