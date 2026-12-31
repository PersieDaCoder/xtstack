use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use serde_json::{Value, json};
use support::{Fake, FakeVault, Folder, basic, identity, json as reply, status};
use xtstack_core::accounts::account_book::{Book, Holder, Place, save_book};
use xtstack_core::accounts::account_desk::Desk;
use xtstack_core::accounts::credentials::{Connection, Import, Secret};
use xtstack_core::ado_http::client::{Client, ErrorKind, HttpRequest, HttpResponse, Method, Payload, Transport};
use xtstack_core::data::write_dispatch::*;
use xtstack_core::data::write_edits::*;
use xtstack_core::data::write_errors::*;
use xtstack_core::model::*;

mod support;

const REPO: &str = "/contoso/_apis/git/repositories/repo-1/pullRequests/7";

fn connection(org: &str, project: &str, token: &str, account: &str) -> Connection {
    Connection {
        key: org.into(),
        org: org.into(),
        project: project.into(),
        token: Secret::new(token.into()),
        account: Some(account.into()),
    }
}

fn found() -> Import {
    Import {
        connections: vec![
            connection("contoso", "Alpha", "tok-a", "a@x.com"),
            connection("contoso", "Alpha", "tok-b", "b@x.com"),
            connection("fabrikam", "Beta", "tok-c", "a@x.com"),
        ],
        problems: Vec::new(),
        routes: vec![Place {
            org: "contoso".into(),
            project: "Alpha".into(),
            work: Some("a@x.com".into()),
            code: Some("b@x.com".into()),
            confirmed: true,
        }],
    }
}

fn signed() -> Fake {
    Fake::default()
        .on(Method::Get, "connectionData as tok-a", identity("id-a", "a@x.com", "Ann"))
        .on(Method::Get, "connectionData as tok-b", identity("id-b", "b@x.com", "Bob"))
        .on(Method::Get, "connectionData as tok-c", identity("id-c", "a@x.com", "Ann"))
}

fn place(account: &str) -> Project {
    Project { org: "contoso".into(), project: "Alpha".into(), account: account.into() }
}

fn spot() -> Spot {
    Spot { place: place("a@x.com"), id: 5 }
}

fn pr() -> PrKey {
    PrKey { place: place("b@x.com"), repo: "web".into(), id: 7 }
}

fn server_item(rev: u32, fields: Value) -> Value {
    let mut all = json!({"System.TeamProject": "Alpha", "System.WorkItemType": "Task", "System.Title": "Old", "System.State": "Active"});
    all.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    json!({"id": 5, "rev": rev, "fields": all})
}

fn patch(edits: Vec<FieldEdit>) -> ItemPatch {
    ItemPatch { place: place("a@x.com"), id: 5, rev: 3, edits, links: Vec::new() }
}

fn go(transport: &dyn Transport, write: &Write) -> Result<Receipt, WriteError> {
    write_with(transport, &found(), write, SystemTime::now())
}

fn sent(fake: &Fake) -> Vec<(Method, String, Value, String)> {
    let seen = fake.seen.lock().unwrap();
    let is_write = |r: &&HttpRequest| r.method != Method::Get && !r.url.contains("/wiql") && !r.url.contains("workitemsbatch");
    let header = |r: &HttpRequest, name: &str| r.headers.iter().find(|h| h.0 == name).map(|h| h.1.clone()).unwrap_or_default();
    seen.iter()
        .filter(is_write)
        .map(|r| {
            let who = ["tok-a", "tok-b", "tok-c"].into_iter().find(|t| basic(t) == header(r, "Authorization")).unwrap();
            let body = r.body.as_ref().and_then(|b| serde_json::from_slice(b).ok()).unwrap_or(Value::Null);
            let url = r.url.strip_prefix("https://dev.azure.com").unwrap().to_string();
            (r.method, url, body, who.to_string())
        })
        .collect()
}

fn one(fake: &Fake) -> (Method, String, Value, String) {
    let mut all = sent(fake);
    assert_eq!(all.len(), 1, "{all:?}");
    all.remove(0)
}

struct Cut<'a> {
    inner: &'a Fake,
    method: Method,
    needle: &'static str,
    left: Mutex<usize>,
}

impl Transport for Cut<'_> {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, String> {
        let answer = self.inner.send(request);
        let mut left = self.left.lock().unwrap();
        if request.method == self.method && request.url.contains(self.needle) && *left > 0 {
            *left -= 1;
            return Err("connection reset".into());
        }
        answer
    }

    fn pause(&self, duration: Duration) {
        self.inner.pause(duration);
    }
}

#[test]
fn a_write_is_sent_once_and_says_when_it_is_not_sure() {
    let token = Secret::new("tok-a".into());
    let url = "https://dev.azure.com/contoso/Alpha/_apis/wit/workItems/5/comments?api-version=7.1-preview.4";
    for (code, unsure) in [(503, true), (500, true), (429, false), (403, false)] {
        let fake = Fake::default().on(Method::Post, "comments", HttpResponse { retry_after: Some(9), ..status(code) });
        let error = Client::new(&fake, &token, "contoso", "a@x.com")
            .write(Method::Post, url, Payload::Json(json!({})), "add comment", "Work Items")
            .unwrap_err();
        assert_eq!((fake.urls().len(), error.unsure, error.status), (1, unsure, Some(code)));
        assert!(fake.pauses.lock().unwrap().is_empty());
        if code == 429 {
            assert_eq!(error.retry_after, Some(9));
        }
    }
    let fake = Fake::default().on(Method::Post, "comments", reply(json!({})));
    let cut = Cut { inner: &fake, method: Method::Post, needle: "comments", left: Mutex::new(9) };
    let error = Client::new(&cut, &token, "contoso", "a@x.com")
        .write(Method::Post, url, Payload::Json(json!({})), "add comment", "Work Items")
        .unwrap_err();
    assert_eq!((fake.urls().len(), error.unsure, error.kind), (1, true, ErrorKind::Network));
}

#[test]
fn only_listed_routes_can_be_written() {
    let token = Secret::new("tok-a".into());
    let fake = Fake::default();
    let client = Client::new(&fake, &token, "contoso", "a@x.com");
    let base = "https://dev.azure.com/contoso";
    for (method, url) in [
        (Method::Delete, format!("{base}/Alpha/_apis/wit/workitems/5?destroy=true&api-version=7.1")),
        (Method::Delete, format!("{base}/Alpha/_apis/wit/recyclebin/5?api-version=7.1")),
        (Method::Patch, format!("{base}/Alpha/_apis/wit/workitems/5?bypassRules=true&api-version=7.1")),
        (Method::Delete, format!("{base}/_apis/projects/Alpha?api-version=7.1")),
        (Method::Delete, format!("{base}/_apis/git/repositories/web?api-version=7.1")),
        (Method::Post, format!("{base}/_apis/git/repositories/web/pushes?api-version=7.1")),
        (Method::Put, format!("{base}/Alpha/_apis/wit/workitems/5?api-version=7.1")),
        (Method::Patch, "https://dev.azure.com/other/Alpha/_apis/wit/workitems/5".to_string()),
        (Method::Patch, "https://example.com/contoso/Alpha/_apis/wit/workitems/5".to_string()),
        (Method::Patch, "http://dev.azure.com/contoso/Alpha/_apis/wit/workitems/5".to_string()),
    ] {
        let error = client.write(method, &url, Payload::Nothing, "test", "none").unwrap_err();
        assert_eq!(error.kind, ErrorKind::Blocked, "{url}");
    }
    assert!(fake.urls().is_empty());
}

#[test]
fn a_redirect_or_a_page_means_not_signed_in_and_refusals_are_clear() {
    let write = Write::Comment { spot: spot(), html: "<p>hi</p>".into() };
    let page = HttpResponse { content_type: "text/html; charset=utf-8".into(), body: b"<html>".to_vec(), ..status(200) };
    for answer in [status(302), page, status(203)] {
        let WriteError::Ado(error) = go(&signed().on(Method::Post, "comments", answer), &write).unwrap_err() else { panic!() };
        assert_eq!((error.kind, error.unsure), (ErrorKind::NotSignedIn, false));
    }
    for (code, kind) in [
        (401, ErrorKind::Unauthorized),
        (403, ErrorKind::Forbidden),
        (404, ErrorKind::NotFound),
        (409, ErrorKind::Conflict),
        (412, ErrorKind::Conflict),
        (400, ErrorKind::Rejected),
    ] {
        let answer = HttpResponse { status: code, ..reply(json!({"message": "TF1: reason tok-a"})) };
        let WriteError::Ado(error) = go(&signed().on(Method::Post, "comments", answer), &write).unwrap_err() else { panic!() };
        assert_eq!(error.kind, kind);
        let text = error.to_string();
        assert!(text.contains("a@x.com") && text.contains("Nothing was written") && !text.contains("tok-a"), "{text}");
    }
    let answer = HttpResponse { status: 400, ..reply(json!({"message": "TF401320: Rule Error for field Reason."})) };
    let error = go(&signed().on(Method::Post, "comments", answer), &write).unwrap_err();
    assert!(error.to_string().contains("TF401320"), "{error}");
}

#[test]
fn the_write_account_comes_from_the_project_and_is_never_swapped() {
    let found = found();
    assert_eq!(found.writer("contoso", "alpha", false).unwrap().account, "a@x.com");
    assert_eq!(found.writer("contoso", "Alpha", true).unwrap().account, "b@x.com");
    assert!(found.writer("fabrikam", "Beta", false).is_none());

    let fake = signed();
    let wrong = Write::Comment { spot: Spot { place: place("b@x.com"), id: 5 }, html: "<p>x</p>".into() };
    let error = go(&fake, &wrong).unwrap_err();
    assert_eq!(error, WriteError::Plan(PlanError::WrongAccount { project: "Alpha".into(), account: "a@x.com".into() }));
    assert!(fake.urls().is_empty());

    let fake = signed().on(Method::Post, "comments as tok-a", status(403)).on(Method::Post, "comments as tok-b", reply(json!({"id": 1})));
    let write = Write::Comment { spot: spot(), html: "<p>x</p>".into() };
    assert_eq!(write.writing_as(), "Writing as a@x.com to contoso");
    assert!(matches!(go(&fake, &write), Err(WriteError::Ado(e)) if e.kind == ErrorKind::Forbidden));
    assert_eq!(one(&fake).3, "tok-a");

    let fake = Fake::default().on(Method::Get, "connectionData", identity("id-z", "z@x.com", "Zed"));
    let error = go(&fake, &write).unwrap_err();
    assert!(matches!(&error, WriteError::Ado(e) if e.kind == ErrorKind::NoAccount), "{error}");
    assert!(sent(&fake).is_empty());
}

#[test]
fn an_old_review_writes_nothing() {
    let fake = signed();
    let write = Write::Update(patch(vec![FieldEdit::text(field::TITLE, "New")]));
    let old = SystemTime::now() - Duration::from_secs(16 * 60);
    assert_eq!(write_with(&fake, &found(), &write, old).unwrap_err(), WriteError::Expired);
    assert!(fake.urls().is_empty());
}

#[test]
fn an_update_tests_the_revision_and_sends_only_the_edits() {
    let old = server_item(3, json!({"System.Tags": "one", "Microsoft.VSTS.Scheduling.StartDate": "2026-01-01T00:00:00Z"}));
    let person = Person { id: "p".into(), name: "Cara".into(), unique: "c@x.com".into() };
    let new = server_item(
        4,
        json!({
            "System.Title": "New", "System.Tags": "one; two", "Microsoft.VSTS.Scheduling.RemainingWork": 1.5,
            "System.AssignedTo": {"displayName": "Cara", "uniqueName": "c@x.com"}, "Microsoft.VSTS.Scheduling.FinishDate": "2026-01-09T00:00:00Z",
            "Microsoft.VSTS.Common.Priority": 1
        }),
    );
    let fake = signed().on(Method::Get, "/wit/workitems/5?", reply(old)).on(Method::Patch, "/wit/workitems/5?", reply(new));
    let edits = vec![
        FieldEdit::text(field::TITLE, "New"),
        FieldEdit::assignee(Some(person)),
        FieldEdit::hours(field::REMAINING, Hours::parse("1,5")),
        FieldEdit::day(field::FINISH, xtstack_core::dates::Day::new(2026, 1, 9)),
        FieldEdit::day(field::START, None),
        FieldEdit::day("Custom.Never", None),
        FieldEdit::tags(&["one".into(), "two".into()]),
        FieldEdit::new(field::PRIORITY, Some(FieldValue::Number(2.0))),
    ];
    let Receipt::Item { item, notes } = go(&fake, &Write::Update(patch(edits))).unwrap() else { panic!() };
    assert_eq!((item.rev, item.title.as_str()), (4, "New"));
    assert_eq!(notes, ["Azure DevOps saved another value for Microsoft.VSTS.Common.Priority: 1"]);
    let (method, url, body, who) = one(&fake);
    assert_eq!((method, url.as_str(), who.as_str()), (Method::Patch, "/contoso/Alpha/_apis/wit/workitems/5?api-version=7.1", "tok-a"));
    assert_eq!(
        body,
        json!([
            {"op": "test", "path": "/rev", "value": 3},
            {"op": "add", "path": "/fields/System.Title", "value": "New"},
            {"op": "add", "path": "/fields/System.AssignedTo", "value": "c@x.com"},
            {"op": "add", "path": "/fields/Microsoft.VSTS.Scheduling.RemainingWork", "value": 1.5},
            {"op": "add", "path": "/fields/Microsoft.VSTS.Scheduling.FinishDate", "value": "2026-01-09T00:00:00Z"},
            {"op": "remove", "path": "/fields/Microsoft.VSTS.Scheduling.StartDate"},
            {"op": "replace", "path": "/fields/System.Tags", "value": "one; two"},
            {"op": "add", "path": "/fields/Microsoft.VSTS.Common.Priority", "value": 2}
        ])
    );
    let seen = fake.seen.lock().unwrap();
    let write = seen.iter().find(|r| r.method == Method::Patch).unwrap();
    assert!(write.headers.contains(&("Content-Type".into(), "application/json-patch+json".into())));
}

#[test]
fn a_stale_update_writes_nothing_and_shows_the_server_values() {
    let now = server_item(4, json!({"System.Title": "Theirs", "System.State": "Closed", "System.ChangedBy": {"displayName": "Cara"}}));
    let fake = signed().on(Method::Get, "/revisions/3?", reply(server_item(3, json!({})))).on(
        Method::Get,
        "/wit/workitems/5?",
        reply(now.clone()),
    );
    let write = Write::Update(patch(vec![FieldEdit::text(field::TITLE, "Mine")]));
    let WriteError::Stale(stale) = go(&fake, &write).unwrap_err() else { panic!() };
    assert_eq!((stale.server.rev, stale.by.name.as_str()), (4, "Cara"));
    let change = |field: &str, before: &str, now: &str, mine: Option<&str>| ServerChange {
        field: field.into(),
        before: Some(before.into()),
        now: now.into(),
        mine: mine.map(str::to_string),
    };
    assert_eq!(stale.changes, [change("System.State", "Active", "Closed", None), change("System.Title", "Old", "Theirs", Some("Mine"))]);
    assert!(sent(&fake).is_empty());

    for code in [400, 409, 412] {
        let fake = signed()
            .on(Method::Get, "/revisions/3?", reply(server_item(3, json!({}))))
            .on(Method::Get, "/wit/workitems/5?", reply(server_item(3, json!({}))))
            .on(Method::Get, "/wit/workitems/5?", reply(now.clone()))
            .on(Method::Patch, "/wit/workitems/5?", status(code));
        assert!(matches!(go(&fake, &write), Err(WriteError::Stale(_))), "{code}");
        assert_eq!(sent(&fake).len(), 1);
    }
}

#[test]
fn text_that_would_lose_content_is_refused_by_the_server_copy() {
    let table = "<table><tr><td>x</td></tr></table>";
    let old = server_item(
        3,
        json!({"System.Description": format!("<p>a</p>{table}"), "Custom.Notes": "<b>x</b>", "Microsoft.VSTS.TCM.ReproSteps": "# x"}),
    );
    let mut old = old;
    old["multilineFieldsFormat"] =
        json!({"System.Description": "html", "Custom.Notes": "html", "Microsoft.VSTS.TCM.ReproSteps": "markdown"});
    let run = |edit: FieldEdit| {
        let fake =
            signed().on(Method::Get, "/wit/workitems/5?", reply(old.clone())).on(Method::Patch, "/wit/workitems/5?", reply(old.clone()));
        let result = go(&fake, &Write::Update(patch(vec![edit])));
        (result, sent(&fake).len())
    };
    assert_eq!(
        run(FieldEdit::html(field::DESCRIPTION, "<p>b</p>")),
        (Err(WriteError::Plan(PlanError::Lossy(field::DESCRIPTION.into()))), 0)
    );
    assert_eq!(run(FieldEdit::text("Custom.Notes", "b")), (Err(WriteError::Plan(PlanError::Lossy("Custom.Notes".into()))), 0));
    assert_eq!(run(FieldEdit::html(field::REPRO, "<p>b</p>")), (Err(WriteError::Plan(PlanError::Markdown(field::REPRO.into()))), 0));
    let (result, count) = run(FieldEdit::html(field::DESCRIPTION, &format!("<p>new</p>{table}")));
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(count, 1);
}

#[test]
fn links_change_by_index_from_the_end_and_a_parent_is_replaced() {
    let mut old = server_item(3, json!({}));
    let item = |id: u32| format!("https://dev.azure.com/contoso/guid/_apis/wit/workItems/{id}");
    old["relations"] = json!([
        {"rel": "System.LinkTypes.Hierarchy-Reverse", "url": item(1)},
        {"rel": "Hyperlink", "url": "https://example.com/a"},
        {"rel": "System.LinkTypes.Related", "url": item(9)}
    ]);
    let fake = signed().on(Method::Get, "/wit/workitems/5?", reply(old.clone())).on(
        Method::Patch,
        "/wit/workitems/5?",
        reply(server_item(4, json!({}))),
    );
    let edit = patch(Vec::new())
        .link(LinkEdit::Parent(Some(2)))
        .link(LinkEdit::Remove { rel: "Hyperlink".into(), url: "https://example.com/a".into() })
        .link(LinkEdit::Item { rel: ItemRel::Related, id: 9 })
        .link(LinkEdit::Web { url: "https://example.com/b".into(), comment: "design".into() });
    go(&fake, &Write::Update(edit)).unwrap();
    assert_eq!(
        one(&fake).2,
        json!([
            {"op": "test", "path": "/rev", "value": 3},
            {"op": "remove", "path": "/relations/1"},
            {"op": "remove", "path": "/relations/0"},
            {"op": "add", "path": "/relations/-", "value": {"rel": "System.LinkTypes.Hierarchy-Reverse", "url": "https://dev.azure.com/contoso/_apis/wit/workItems/2"}},
            {"op": "add", "path": "/relations/-", "value": {"rel": "Hyperlink", "url": "https://example.com/b", "attributes": {"comment": "design"}}}
        ])
    );
    let bad = patch(Vec::new()).link(LinkEdit::Web { url: "javascript:alert(1)".into(), comment: String::new() });
    assert!(matches!(go(&fake, &Write::Update(bad)), Err(WriteError::Plan(PlanError::BadLink(_)))));
}

fn task(title: &str) -> NewItem {
    NewItem {
        kind: "Task".into(),
        title: title.into(),
        description: "<p>why</p>".into(),
        edits: vec![
            FieldEdit::text(field::AREA, "Alpha\\Web"),
            FieldEdit::text(field::ITERATION, "Alpha\\S1"),
            FieldEdit::tags(&["ui".into()]),
        ],
        parent: Some(40),
        links: Vec::new(),
    }
}

fn made(id: u32, title: &str) -> HttpResponse {
    reply(json!({"id": id, "rev": 1, "fields": {"System.TeamProject": "Alpha", "System.Title": title}}))
}

#[test]
fn create_sends_type_parent_area_iteration_and_tags() {
    let fake = signed().on(Method::Post, "/wit/workitems/$", made(50, "T"));
    let write = Write::Create { place: place("a@x.com"), items: vec![task("T")], before: Vec::new() };
    let Receipt::Items(rows) = go(&fake, &write).unwrap() else { panic!() };
    assert_eq!(rows[0].done().unwrap().id, 50);
    let (method, url, body, who) = one(&fake);
    assert_eq!((method, url.as_str(), who.as_str()), (Method::Post, "/contoso/Alpha/_apis/wit/workitems/$Task?api-version=7.1", "tok-a"));
    let field = |name: &str, value: &str| json!({"op": "add", "path": format!("/fields/{name}"), "value": value});
    assert_eq!(
        body,
        json!([
            field("System.Title", "T"), field("System.Description", "<p>why</p>"), field("System.AreaPath", "Alpha\\Web"),
            field("System.IterationPath", "Alpha\\S1"), field("System.Tags", "ui"),
            {"op": "add", "path": "/relations/-", "value": {"rel": "System.LinkTypes.Hierarchy-Reverse", "url": "https://dev.azure.com/contoso/_apis/wit/workItems/40"}}
        ])
    );
    let bug = NewItem { kind: "Bug".into(), ..task("B") };
    let fake = signed().on(Method::Post, "/wit/workitems/$", made(51, "B"));
    go(&fake, &Write::Create { place: place("a@x.com"), items: vec![bug], before: Vec::new() }).unwrap();
    assert_eq!(one(&fake).2[1], field("Microsoft.VSTS.TCM.ReproSteps", "<p>why</p>"));
    for bad in [NewItem { title: " ".into(), ..task("x") }, NewItem { description: "<p> </p>".into(), ..task("x") }] {
        let fake = signed();
        assert!(matches!(
            go(&fake, &Write::Create { place: place("a@x.com"), items: vec![task("ok"), bad], before: Vec::new() }),
            Err(WriteError::Plan(_))
        ));
        assert!(sent(&fake).is_empty());
    }
}

#[test]
fn a_partly_failed_batch_keeps_what_was_made_and_sends_only_the_rest() {
    let refused = HttpResponse { status: 400, ..reply(json!({"message": "rule"})) };
    let fake = signed().on(Method::Post, "/wit/workitems/$", made(50, "A")).on(Method::Post, "/wit/workitems/$", refused).on(
        Method::Post,
        "/wit/workitems/$",
        made(52, "C"),
    );
    let items = vec![task("A"), task("B"), task("C")];
    let write = |before: Vec<Row<WorkItem>>| Write::Create { place: place("a@x.com"), items: items.clone(), before };
    let Receipt::Items(rows) = go(&fake, &write(Vec::new())).unwrap() else { panic!() };
    assert!(matches!(rows[..], [Row::Done(_), Row::Failed(_), Row::Done(_)]), "{rows:?}");

    let fake = signed().on(Method::Post, "/wit/workitems/$", made(51, "B"));
    let Receipt::Items(rows) = go(&fake, &write(rows)).unwrap() else { panic!() };
    assert_eq!(rows.iter().map(|r| r.done().unwrap().id).collect::<Vec<_>>(), [50, 51, 52]);
    assert_eq!(one(&fake).2[0]["value"], "B");
}

#[test]
fn a_lost_create_is_looked_for_before_it_is_sent_again() {
    let items = vec![task("A"), task("B")];
    let write = |before: Vec<Row<WorkItem>>| Write::Create { place: place("a@x.com"), items: items.clone(), before };
    let fake = signed().on(Method::Post, "/wit/workitems/$", made(50, "A"));
    let cut = Cut { inner: &fake, method: Method::Post, needle: "/workitems/$", left: Mutex::new(1) };
    let Receipt::Items(rows) = go(&cut, &write(Vec::new())).unwrap() else { panic!() };
    assert!(matches!(rows[..], [Row::Unsure(_), Row::NotSent]), "{rows:?}");
    assert_eq!(sent(&fake).len(), 1);

    let there = json!({"value": [{"id": 50, "rev": 1, "fields": {"System.Title": "A", "System.Parent": 40}}]});
    let fake = signed()
        .on(Method::Post, "/wiql", reply(json!({"workItems": [{"id": 50}]})))
        .on(Method::Post, "workitemsbatch", reply(there))
        .on(Method::Post, "/wit/workitems/$", made(51, "B"));
    let Receipt::Items(rows) = go(&fake, &write(rows)).unwrap() else { panic!() };
    assert_eq!(rows.iter().map(|r| r.done().unwrap().id).collect::<Vec<_>>(), [50, 51]);
    assert_eq!(one(&fake).2[0]["value"], "B");
}

#[test]
fn several_items_update_with_their_own_result() {
    let fake = signed()
        .on(Method::Get, "/wit/workitems/5?", reply(server_item(3, json!({}))))
        .on(Method::Get, "/wit/workitems/6?", reply(json!({"id": 6, "rev": 9, "fields": {"System.TeamProject": "Alpha"}})))
        .on(Method::Patch, "/wit/workitems/5?", reply(server_item(4, json!({"System.State": "Closed"}))));
    let close = |id: u32| ItemPatch { id, ..patch(vec![FieldEdit::text(field::STATE, "Closed")]) };
    let write = Write::UpdateMany { patches: vec![close(6), close(5)], before: Vec::new() };
    let Receipt::Items(rows) = go(&fake, &write).unwrap() else { panic!() };
    assert!(matches!(&rows[0], Row::Failed(WriteError::Stale(_))));
    assert_eq!(rows[1].done().unwrap().state, "Closed");
    assert_eq!(one(&fake).1, "/contoso/Alpha/_apis/wit/workitems/5?api-version=7.1");
}

#[test]
fn comments_are_added_edited_and_deleted_by_their_author_only() {
    let comment = |author: &str| reply(json!({"id": 8, "version": 2, "text": "<p>old</p>", "format": "html", "createdBy": {"id": author}}));
    let base = "/contoso/Alpha/_apis/wit/workItems/5/comments";
    let fake = signed().on(Method::Post, "/comments?", comment("id-a"));
    let Receipt::Comment(saved) = go(&fake, &Write::Comment { spot: spot(), html: "<p>new</p>".into() }).unwrap() else { panic!() };
    assert!(saved.mine && saved.id == 8);
    assert_eq!(one(&fake), (Method::Post, format!("{base}?api-version=7.1-preview.4"), json!({"text": "<p>new</p>"}), "tok-a".into()));

    let edit = |version: u32| Write::EditComment { spot: spot(), comment: 8, version, html: "<p>new</p>".into() };
    let fake = signed().on(Method::Get, "/comments/8", comment("id-a")).on(Method::Patch, "/comments/8", comment("id-a"));
    go(&fake, &edit(2)).unwrap();
    assert_eq!(one(&fake), (Method::Patch, format!("{base}/8?api-version=7.1-preview.4"), json!({"text": "<p>new</p>"}), "tok-a".into()));
    assert_eq!(go(&fake, &edit(1)).unwrap_err(), WriteError::Plan(PlanError::Changed("comment")));

    let fake = signed().on(Method::Get, "/comments/8", comment("id-other"));
    assert_eq!(go(&fake, &edit(2)).unwrap_err(), WriteError::Plan(PlanError::NotYours));
    assert_eq!(go(&fake, &Write::DeleteComment { spot: spot(), comment: 8 }).unwrap_err(), WriteError::Plan(PlanError::NotYours));
    assert!(sent(&fake).is_empty());

    let fake = signed().on(Method::Get, "/comments/8", comment("id-a")).on(Method::Delete, "/comments/8", status(204));
    assert_eq!(go(&fake, &Write::DeleteComment { spot: spot(), comment: 8 }).unwrap(), Receipt::Gone(8));
    assert_eq!(one(&fake).0, Method::Delete);
}

#[test]
fn a_saved_comment_returns_absolute_picture_urls() {
    const ID: &str = "0f0f0f0f-0000-1111-2222-333333333333";
    let rendered = format!("<p>Evidence:</p><img src=\"\u{0006}/{ID}?fileName=shot.png\">");
    let fake = signed().on(
        Method::Post,
        "/comments?",
        reply(json!({"id": 8, "version": 2, "text": "<p>Evidence:</p>", "renderedText": rendered, "format": "html", "createdBy": {"id": "id-a"}})),
    );
    let Receipt::Comment(saved) = go(&fake, &Write::Comment { spot: spot(), html: "<p>Evidence:</p>".into() }).unwrap() else { panic!() };
    assert_eq!(
        saved.html,
        format!("<p>Evidence:</p><img src=\"https://dev.azure.com/contoso/Alpha/_apis/wit/attachments/{ID}?fileName=shot.png\">")
    );
}

fn upload(name: &str) -> Upload {
    Upload { name: name.into(), bytes: vec![1, 2, 3].into(), url: None }
}

#[test]
fn files_are_uploaded_then_linked_and_a_retry_does_not_upload_again() {
    let there =
        |n: u32| reply(json!({"id": n.to_string(), "url": format!("https://dev.azure.com/contoso/guid/_apis/wit/attachments/{n}")}));
    let fake = signed()
        .on(Method::Post, "/wit/attachments", there(1))
        .on(Method::Post, "/wit/attachments", status(403))
        .on(Method::Post, "/wit/attachments", there(2))
        .on(Method::Get, "/wit/workitems/5?", reply(server_item(3, json!({}))))
        .on(Method::Patch, "/wit/workitems/5?", reply(server_item(4, json!({}))));
    let attach = |files: Vec<Upload>| Write::AttachFiles { spot: spot(), rev: 3, files };
    let WriteError::NotAttached { files, .. } = go(&fake, &attach(vec![upload("a b.png"), upload("c.png")])).unwrap_err() else { panic!() };
    assert_eq!((files[0].url.is_some(), files[1].url.is_some()), (true, false));
    assert_eq!(sent(&fake)[0].1, "/contoso/Alpha/_apis/wit/attachments?fileName=a%20b.png&api-version=7.1");
    assert_eq!(fake.seen.lock().unwrap().iter().find(|r| r.method == Method::Post).unwrap().body.as_deref(), Some(&[1u8, 2, 3][..]));

    go(&fake, &attach(files)).unwrap();
    let all = sent(&fake);
    assert_eq!(all.len(), 4);
    let link = |n: u32, name: &str| json!({"op": "add", "path": "/relations/-", "value": {"rel": "AttachedFile", "url": format!("https://dev.azure.com/contoso/guid/_apis/wit/attachments/{n}"), "attributes": {"name": name}}});
    assert_eq!(all[3].2, json!([{"op": "test", "path": "/rev", "value": 3}, link(1, "a b.png"), link(2, "c.png")]));
}

#[test]
fn delete_needs_the_typed_id_and_goes_to_the_recycle_bin() {
    let fake = signed().on(Method::Get, "/wit/workitems/5?", reply(server_item(3, json!({})))).on(
        Method::Delete,
        "/wit/workitems/5?",
        reply(json!({"id": 5})),
    );
    let delete = |rev: u32, typed: u32| Write::Delete { spot: spot(), rev, typed };
    assert_eq!(go(&fake, &delete(3, 6)).unwrap_err(), WriteError::Plan(PlanError::WrongId));
    assert!(matches!(go(&fake, &delete(2, 5)), Err(WriteError::Stale(_))));
    assert!(sent(&fake).is_empty());
    assert_eq!(go(&fake, &delete(3, 5)).unwrap(), Receipt::Gone(5));
    assert_eq!(one(&fake), (Method::Delete, "/contoso/Alpha/_apis/wit/workitems/5?api-version=7.1".into(), Value::Null, "tok-a".into()));

    let fake = signed().on(Method::Patch, "/recyclebin/5", reply(json!({"id": 5})));
    assert_eq!(go(&fake, &Write::Restore(spot())).unwrap(), Receipt::Restored(5));
    assert_eq!(
        one(&fake),
        (Method::Patch, "/contoso/Alpha/_apis/wit/recyclebin/5?api-version=7.1".into(), json!({"isDeleted": false}), "tok-a".into())
    );
}

fn server_pr(more: Value) -> Value {
    let mut all = json!({
        "pullRequestId": 7, "status": "active", "title": "T", "description": "D", "mergeStatus": "succeeded",
        "sourceRefName": "refs/heads/feat", "targetRefName": "refs/heads/develop",
        "repository": {"id": "repo-1", "name": "web", "project": {"id": "proj-1", "name": "Alpha"}},
        "lastMergeSourceCommit": {"commitId": "abc"}, "reviewers": [{"id": "id-r", "displayName": "Rae"}]
    });
    all.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    all
}

fn turns(last: u32) -> HttpResponse {
    let all: Vec<Value> =
        (1..=last).map(|id| json!({"id": id, "createdDate": "2026-01-01T00:00:00Z", "author": {"displayName": "Cara"}})).collect();
    reply(json!({ "value": all }))
}

fn code(more: Value, last: u32) -> Fake {
    signed().on(Method::Get, "/git/pullrequests/7?", reply(server_pr(more))).on(Method::Get, "/iterations?", turns(last))
}

fn note(target: NoteTarget, text: &str) -> Note {
    Note { target, text: text.into() }
}

fn review(notes: Vec<Note>, vote: Option<Vote>) -> Review {
    Review { pr: pr(), seen: 2, compared_from: None, notes, vote, before: None }
}

#[test]
fn a_review_sends_comments_then_the_vote_with_the_code_account() {
    let fake = code(json!({}), 2)
        .on(Method::Get, "/iterations/2/changes", reply(json!({"changeEntries": [{"changeTrackingId": 4, "item": {"path": "/src/a.rs"}}]})))
        .on(Method::Post, "/threads/3/comments", reply(json!({"id": 2})))
        .on(Method::Post, "/threads?", reply(json!({"id": 31})))
        .on(Method::Post, "/threads?", reply(json!({"id": 32})))
        .on(Method::Post, "/threads?", reply(json!({"id": 33})))
        .on(Method::Put, "/reviewers/id-b", reply(json!({"vote": 5})));
    let lines = NoteTarget::Lines { path: "src/a.rs".into(), side: Side::New, first: 10, last: 12, last_width: 8 };
    let notes = vec![
        note(lines, "range"),
        note(NoteTarget::File("src/a.rs".into()), "file"),
        note(NoteTarget::Pr, "all"),
        note(NoteTarget::Reply(3), "re"),
    ];
    let Receipt::Review(report) = go(&fake, &Write::Review(review(notes, Some(Vote::ApprovedWithSuggestions)))).unwrap() else { panic!() };
    assert!(report.complete());
    assert_eq!(report.notes.iter().filter_map(Row::done).copied().collect::<Vec<_>>(), [31, 32, 33, 3]);
    let all = sent(&fake);
    assert!(all.iter().all(|s| s.3 == "tok-b"));
    assert_eq!((all[0].0, all[0].1.as_str()), (Method::Post, format!("{REPO}/threads?api-version=7.1").as_str()));
    let place = json!({"changeTrackingId": 4, "iterationContext": {"firstComparingIteration": 2, "secondComparingIteration": 2}});
    let said = |text: &str| json!([{"parentCommentId": 0, "content": text, "commentType": 1}]);
    assert_eq!(
        all[0].2,
        json!({
            "comments": said("range"), "status": 1, "pullRequestThreadContext": place,
            "threadContext": {"filePath": "/src/a.rs", "rightFileStart": {"line": 10, "offset": 1}, "rightFileEnd": {"line": 12, "offset": 9}}
        })
    );
    assert_eq!(
        all[1].2,
        json!({"comments": said("file"), "status": 1, "pullRequestThreadContext": place, "threadContext": {"filePath": "/src/a.rs"}})
    );
    assert_eq!(all[2].2, json!({"comments": said("all"), "status": 1}));
    assert_eq!(
        (all[3].1.clone(), all[3].2.clone()),
        (format!("{REPO}/threads/3/comments?api-version=7.1"), json!({"parentCommentId": 1, "content": "re", "commentType": 1}))
    );
    assert_eq!(
        (all[4].0, all[4].1.clone(), all[4].2.clone()),
        (Method::Put, format!("{REPO}/reviewers/id-b?api-version=7.1"), json!({"vote": 5}))
    );
}

#[test]
fn a_new_push_stops_the_review_before_anything_is_sent() {
    let fake = code(json!({}), 3);
    let write = Write::Review(review(vec![note(NoteTarget::Pr, "x")], Some(Vote::Approved)));
    let WriteError::NewPush(push) = go(&fake, &write).unwrap_err() else { panic!() };
    assert_eq!((push.seen, push.latest, push.pushed.len()), (2, 3, 1));
    assert!(matches!(go(&fake, &Write::Vote { pr: pr(), seen: 2, vote: Vote::Approved }), Err(WriteError::NewPush(_))));
    assert!(sent(&fake).is_empty());

    let fake = code(json!({}), 2).on(Method::Get, "/iterations/2/changes", reply(json!({"changeEntries": []})));
    let write = Write::Review(review(vec![note(NoteTarget::File("gone.rs".into()), "x")], None));
    assert_eq!(go(&fake, &write).unwrap_err(), WriteError::Plan(PlanError::NoFile("gone.rs".into())));
    let fake = code(json!({"status": "completed"}), 2);
    assert_eq!(go(&fake, &Write::Vote { pr: pr(), seen: 2, vote: Vote::Approved }).unwrap_err(), WriteError::Plan(PlanError::PrClosed));
}

#[test]
fn a_lost_review_comment_is_found_and_not_posted_twice() {
    let fake = code(json!({}), 2).on(Method::Post, "/threads?", reply(json!({"id": 31})));
    let cut = Cut { inner: &fake, method: Method::Post, needle: "/threads?", left: Mutex::new(1) };
    let mut wanted = review(vec![note(NoteTarget::Pr, "one"), note(NoteTarget::Pr, "two")], Some(Vote::Waiting));
    let Receipt::Review(report) = go(&cut, &Write::Review(wanted.clone())).unwrap() else { panic!() };
    assert!(matches!(report.notes[..], [Row::Unsure(_), Row::NotSent]) && report.vote == Some(Row::NotSent), "{report:?}");
    assert_eq!(sent(&fake).len(), 1);

    let there = json!({"value": [{"id": 31, "status": "active", "comments": [{"id": 1, "content": "one", "author": {"id": "id-b"}, "commentType": "text"}]}]});
    let fake = code(json!({}), 2).on(Method::Get, "/threads?", reply(there)).on(Method::Post, "/threads?", reply(json!({"id": 32}))).on(
        Method::Put,
        "/reviewers/id-b",
        reply(json!({"vote": -5})),
    );
    wanted.before = Some(report);
    let Receipt::Review(report) = go(&fake, &Write::Review(wanted)).unwrap() else { panic!() };
    assert!(report.complete());
    let all = sent(&fake);
    assert_eq!((all.len(), all[0].2["comments"][0]["content"].as_str()), (2, Some("two")));
}

#[test]
fn threads_and_reviewers_change_one_at_a_time() {
    let fake = code(json!({}), 2).on(Method::Patch, "/threads/3?", reply(json!({"status": "fixed"})));
    assert_eq!(
        go(&fake, &Write::Thread { pr: pr(), thread: 3, status: ThreadStatus::Fixed }).unwrap(),
        Receipt::Thread(ThreadStatus::Fixed)
    );
    assert_eq!(one(&fake), (Method::Patch, format!("{REPO}/threads/3?api-version=7.1"), json!({"status": "fixed"}), "tok-b".into()));

    let who = |id: &str| Person { id: id.into(), name: "N".into(), unique: "n@x.com".into() };
    let fake = code(json!({}), 2).on(Method::Put, "/reviewers/id-n", reply(json!({"vote": 0})));
    go(&fake, &Write::AddReviewer { pr: pr(), person: who("id-n"), required: true }).unwrap();
    assert_eq!(
        one(&fake),
        (Method::Put, format!("{REPO}/reviewers/id-n?api-version=7.1"), json!({"vote": 0, "isRequired": true}), "tok-b".into())
    );
    assert_eq!(
        go(&fake, &Write::AddReviewer { pr: pr(), person: who("id-r"), required: true }).unwrap_err(),
        WriteError::Plan(PlanError::NoChanges)
    );

    let fake = code(json!({}), 2).on(Method::Delete, "/reviewers/id-r", status(204));
    go(&fake, &Write::RemoveReviewer { pr: pr(), person: who("id-r") }).unwrap();
    assert_eq!(one(&fake).0, Method::Delete);

    let fake = code(json!({}), 2).on(Method::Post, "/attachments/", reply(json!({"url": "https://dev.azure.com/contoso/x"})));
    assert!(matches!(go(&fake, &Write::UploadPrFile { pr: pr(), file: upload("p.png") }), Ok(Receipt::File(_))));
    assert_eq!(one(&fake).1, format!("{REPO}/attachments/p.png?api-version=7.1"));
}

#[test]
fn a_pull_request_is_created_and_edited() {
    let fake = signed().on(Method::Get, "/Alpha/_apis/git/repositories/web?", reply(json!({"id": "repo-1"}))).on(
        Method::Post,
        "/pullrequests?",
        reply(server_pr(json!({"pullRequestId": 70, "isDraft": true}))),
    );
    let rae = Person { id: "id-r".into(), name: "Rae".into(), unique: "r@x.com".into() };
    let new = NewPr {
        place: place("b@x.com"),
        repo: "web".into(),
        source: "feat".into(),
        target: "refs/heads/develop".into(),
        title: "T".into(),
        description: "D".into(),
        draft: true,
        reviewers: vec![(rae, true)],
        items: vec![5],
    };
    let Receipt::Pr(state) = go(&fake, &Write::CreatePr(new.clone())).unwrap() else { panic!() };
    assert_eq!((state.id, state.draft), (70, true));
    assert_eq!(state.url, "https://dev.azure.com/contoso/Alpha/_git/web/pullrequest/70");
    let (method, url, body, who) = one(&fake);
    assert_eq!(
        (method, url.as_str(), who.as_str()),
        (Method::Post, "/contoso/_apis/git/repositories/repo-1/pullrequests?api-version=7.1", "tok-b")
    );
    assert_eq!(
        body,
        json!({
            "sourceRefName": "refs/heads/feat", "targetRefName": "refs/heads/develop", "title": "T", "description": "D", "isDraft": true,
            "reviewers": [{"id": "id-r", "isRequired": true}], "workItemRefs": [{"id": "5"}]
        })
    );
    let long = NewPr { description: "x".repeat(4001), ..new };
    assert_eq!(go(&fake, &Write::CreatePr(long)).unwrap_err(), WriteError::Plan(PlanError::LongText(4000)));

    let swap = |old: &str, new: &str| Some(Swap { old: old.into(), new: new.into() });
    let fake = code(json!({}), 2).on(Method::Patch, "/pullRequests/7?", reply(server_pr(json!({}))));
    let edit = PrEdit { title: swap("T", "T2"), description: swap("D", "D2"), target: None, draft: Some(false) };
    go(&fake, &Write::EditPr { pr: pr(), edit }).unwrap();
    assert_eq!(
        one(&fake),
        (Method::Patch, format!("{REPO}?api-version=7.1"), json!({"title": "T2", "description": "D2", "isDraft": false}), "tok-b".into())
    );
    let edit = PrEdit { title: swap("Other", "T2"), ..PrEdit::default() };
    assert_eq!(go(&fake, &Write::EditPr { pr: pr(), edit }).unwrap_err(), WriteError::Plan(PlanError::Changed("title")));
}

fn policy(status: &str) -> HttpResponse {
    reply(
        json!({"value": [{"evaluationId": "e1", "status": status, "configuration": {"isEnabled": true, "isBlocking": true, "type": {"displayName": "Build"}}}]}),
    )
}

fn merge() -> MergeOptions {
    MergeOptions { strategy: MergeStrategy::Squash, delete_source: true, close_items: false, message: None }
}

#[test]
fn complete_needs_green_policies_and_never_bypasses() {
    let ready = |status: &str, more: Value| {
        code(more, 2)
            .on(Method::Get, "policy/evaluations", policy(status))
            .on(Method::Get, "policy/configurations", reply(json!({"value": []})))
            .on(Method::Patch, "/pullRequests/7?", reply(server_pr(json!({"status": "completed"}))))
    };
    let complete = Write::Finish { pr: pr(), how: Finish::Complete { seen: 2, options: merge() } };
    let fake = ready("approved", json!({}));
    let Receipt::Pr(state) = go(&fake, &complete).unwrap() else { panic!() };
    assert_eq!(state.status, PrStatus::Completed);
    let (method, url, body, who) = one(&fake);
    assert_eq!((method, url, who.as_str()), (Method::Patch, format!("{REPO}?api-version=7.1"), "tok-b"));
    let options = json!({"mergeStrategy": "squash", "deleteSourceBranch": true, "transitionWorkItems": false});
    assert_eq!(body, json!({"status": "completed", "lastMergeSourceCommit": {"commitId": "abc"}, "completionOptions": options}));

    let fake = ready("queued", json!({}));
    let WriteError::Policy(waiting) = go(&fake, &complete).unwrap_err() else { panic!() };
    assert_eq!(waiting[0].name, "Build");
    for (more, wanted) in [(json!({"mergeStatus": "conflicts"}), PlanError::PrConflict), (json!({"isDraft": true}), PlanError::PrDraft)] {
        let fake = ready("approved", more);
        assert_eq!(go(&fake, &complete).unwrap_err(), WriteError::Plan(wanted));
        assert!(sent(&fake).is_empty());
    }
    let rule = json!({"value": [{"isEnabled": true, "isBlocking": true, "type": {"id": "fa4e907d-c16b-4a4c-9dfa-4916e5d171ab"}, "settings": {"allowNoFastForward": true}}]});
    let fake =
        code(json!({}), 2).on(Method::Get, "policy/configurations", reply(rule)).on(Method::Get, "policy/evaluations", policy("approved"));
    assert_eq!(go(&fake, &complete).unwrap_err(), WriteError::Plan(PlanError::Strategy(MergeStrategy::Squash)));

    let fake = ready("queued", json!({}));
    go(&fake, &Write::Finish { pr: pr(), how: Finish::AutoComplete { seen: 2, options: merge() } }).unwrap();
    assert_eq!(one(&fake).2, json!({"autoCompleteSetBy": {"id": "id-b"}, "completionOptions": options}));
}

#[test]
fn abandon_reactivate_and_cancel_auto_complete() {
    let finish = |how: Finish| Write::Finish { pr: pr(), how };
    let fake = |more: Value| code(more, 2).on(Method::Patch, "/pullRequests/7?", reply(server_pr(json!({}))));
    let open = fake(json!({}));
    go(&open, &finish(Finish::Abandon)).unwrap();
    assert_eq!(one(&open).2, json!({"status": "abandoned"}));
    let open = fake(json!({}));
    go(&open, &finish(Finish::CancelAutoComplete)).unwrap();
    assert_eq!(one(&open).2, json!({"autoCompleteSetBy": {"id": "00000000-0000-0000-0000-000000000000"}}));
    assert_eq!(go(&fake(json!({})), &finish(Finish::Reactivate)).unwrap_err(), WriteError::Plan(PlanError::PrClosed));
    let closed = fake(json!({"status": "abandoned"}));
    go(&closed, &finish(Finish::Reactivate)).unwrap();
    assert_eq!(one(&closed).2, json!({"status": "active"}));
}

#[test]
fn items_link_to_a_pull_request_with_their_own_account_and_org() {
    let artifact = "vstfs:///Git/PullRequestId/proj-1%2Frepo-1%2F7";
    let mut linked = server_item(3, json!({}));
    linked["relations"] = json!([{"rel": "ArtifactLink", "url": artifact.replace("%2F", "%2f"), "attributes": {"name": "Pull Request"}}]);
    let fake = code(json!({}), 2)
        .on(Method::Get, "/contoso/_apis/wit/workitems/5?", reply(server_item(3, json!({}))))
        .on(
            Method::Get,
            "/contoso/_apis/wit/workitems/6?",
            reply({
                linked["id"] = json!(6);
                linked
            }),
        )
        .on(Method::Get, "/fabrikam/_apis/wit/workitems/8?", reply(json!({"id": 8, "rev": 2, "fields": {"System.TeamProject": "Beta"}})))
        .on(Method::Patch, "/workitems/5?", reply(server_item(4, json!({}))))
        .on(Method::Patch, "/workitems/6?", reply(json!({"id": 6, "rev": 4})))
        .on(Method::Patch, "/workitems/8?", reply(json!({"id": 8, "rev": 3})));
    let other = Spot { place: Project { org: "fabrikam".into(), project: "Beta".into(), account: "a@x.com".into() }, id: 8 };
    let write = Write::LinkItems { pr: pr(), add: vec![spot(), other], remove: vec![Spot { id: 6, ..spot() }], before: Vec::new() };
    let Receipt::Links(rows) = go(&fake, &write).unwrap() else { panic!() };
    assert_eq!(rows, [Row::Done(5), Row::Done(8), Row::Done(6)]);
    let all = sent(&fake);
    assert_eq!(
        (all[0].2[1]["value"].clone(), all[0].3.as_str()),
        (json!({"rel": "ArtifactLink", "url": artifact, "attributes": {"name": "Pull Request"}}), "tok-a")
    );
    assert_eq!(
        (all[1].2[1]["value"]["url"].as_str(), all[1].3.as_str()),
        (Some("https://dev.azure.com/contoso/Alpha/_git/web/pullrequest/7"), "tok-c")
    );
    assert_eq!(all[2].2[1], json!({"op": "remove", "path": "/relations/0"}));
}

#[test]
fn the_desk_writes_a_log_without_text_or_token() {
    let folder = Folder::new();
    let vault = std::sync::Arc::new(FakeVault::default());
    vault.kept.lock().unwrap().insert("contoso/a@x.com".into(), Secret::new("tok-a".into()));
    let holder = Holder {
        org: "contoso".into(),
        account: "a@x.com".into(),
        enabled: true,
        access: vec![xtstack_core::accounts::account_book::Access { project: "Alpha".into(), ..Default::default() }],
        ..Holder::default()
    };
    let book = Book {
        holders: vec![holder],
        places: vec![Place { org: "contoso".into(), project: "Alpha".into(), work: Some("a@x.com".into()), ..Place::default() }],
        imported: false,
    };
    save_book(&folder.0.join("accounts.json"), &book).unwrap();
    let fake = std::sync::Arc::new(signed().on(Method::Post, "/comments?", reply(json!({"id": 8}))));
    let desk = Desk::new(fake, vault, &folder.0, None, || "2026-01-02T03:04:05Z".into());
    desk.write(&Write::Comment { spot: spot(), html: "<p>private words</p>".into() }, SystemTime::now()).unwrap();
    let acting = desk.writer("contoso", "Alpha", false).unwrap();
    assert_eq!((acting.account.as_str(), acting.confirmed), ("a@x.com", false));
    assert_eq!(pr().acting_as(&acting.account).place, place("a@x.com"));
    desk.write(&Write::Delete { spot: spot(), rev: 1, typed: 9 }, SystemTime::now()).unwrap_err();
    let text = std::fs::read_to_string(desk.audit_file()).unwrap();
    let lines: Vec<Value> = text.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(
        lines[0],
        json!({"at": "2026-01-02T03:04:05Z", "places": [{"org": "contoso", "project": "Alpha", "account": "a@x.com"}], "target": "item 5", "what": ["comment"], "result": "done"})
    );
    assert_eq!(lines[1]["result"]["unsure"], json!(false));
    assert!(!text.contains("private") && !text.contains("tok-a"));
}

#[test]
fn hours_keep_decimals_and_refuse_other_text() {
    let shown = |text: &str| Hours::parse(text).map(|h| h.to_string());
    assert_eq!(shown("1.5").as_deref(), Some("1.5"));
    assert_eq!(shown(" 1,25 ").as_deref(), Some("1.25"));
    assert_eq!(shown("8").as_deref(), Some("8"));
    for text in ["", "-1", "1h", "1e3", "NaN", "."] {
        assert_eq!(shown(text), None, "{text}");
    }
}
