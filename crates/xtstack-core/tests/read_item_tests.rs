mod support;

use serde_json::{Value, json};
use support::{Fake, basic, identity, json as ok, status};
use xtstack_core::accounts::credentials::parse;
use xtstack_core::ado_http::client::Method;
use xtstack_core::model::{ItemRef, LinkTarget};
use xtstack_core::work_items::read_item::load_item_detail_with;

const CREDS: &str = r#"{"tenants":{
    "a-work":{"org":"contoso","project":"Alpha","token":"tok-work"},
    "b-code":{"org":"contoso","project":"Alpha","token":"tok-code"},
    "c-other":{"org":"fabrikam","project":"Beta","token":"tok-other"}
}}"#;

fn wanted(account: &str) -> ItemRef {
    ItemRef {
        org: "contoso".into(),
        project: "Alpha One".into(),
        account: account.into(),
        id: 7,
        kind: "Task".into(),
        title: "seven".into(),
        state: "New".into(),
        assigned_to: String::new(),
        remaining: None,
    }
}

fn relation(rel: &str, url: &str, name: &str) -> Value {
    json!({"rel": rel, "url": url, "attributes": {"name": name}})
}

fn full_item() -> Value {
    let item = |id: u32| format!("https://dev.azure.com/contoso/_apis/wit/workItems/{id}");
    json!({
        "id": 7, "rev": 4,
        "fields": {
            "System.WorkItemType": "User Story", "System.Title": "seven", "System.State": "Active",
            "System.TeamProject": "Alpha One", "System.ChangedDate": "2026-02-01T00:00:00Z",
            "System.Description": "<p>full text</p>"
        },
        "relations": [
            relation("System.LinkTypes.Hierarchy-Reverse", &item(3), "Parent"),
            relation("System.LinkTypes.Hierarchy-Forward", &item(9), "Child"),
            relation("System.LinkTypes.Hierarchy-Forward", &item(8), "Child"),
            relation("System.LinkTypes.Related", &item(20), "Related"),
            relation("System.LinkTypes.Remote.Related", "https://dev.azure.com/fabrikam/_apis/wit/workItems/5", "Remote Related"),
            relation("ArtifactLink", "vstfs:///Git/PullRequestId/p-guid%2Fr-guid%2F41", "Pull Request"),
            relation("ArtifactLink", "vstfs:///Git/Commit/p-guid%2fr-guid%2fabcdef0123456789", "Fixed in Commit"),
            relation("ArtifactLink", "vstfs:///Git/Ref/p-guid%2Fr-guid%2FGBfeature%2Fx", "Branch"),
            relation("Hyperlink", "https://example.com/spec", ""),
            relation("AttachedFile", "https://dev.azure.com/contoso/_apis/wit/attachments/1", "notes.pdf")
        ]
    })
}

fn small(id: u32, kind: &str, state: &str) -> Value {
    json!({"id": id, "rev": 1, "fields": {
        "System.WorkItemType": kind, "System.Title": format!("item {id}"), "System.State": state,
        "System.TeamProject": "Alpha One", "System.AssignedTo": {"displayName": "Dev Person"}
    }})
}

fn comments() -> Value {
    json!({"comments": [
        {"id": 2, "text": "**new**", "renderedText": "<p><b>new</b></p>", "createdBy": {"displayName": "B"}, "createdDate": "2026-02-03T00:00:00Z"},
        {"id": 1, "text": "<div>old</div>", "createdBy": {"displayName": "A"}, "createdDate": "2026-02-02T00:00:00Z"},
        {"id": 3, "text": "gone", "isDeleted": true, "createdBy": {"displayName": "A"}, "createdDate": "2026-02-04T00:00:00Z"}
    ]})
}

#[test]
fn rendered_comment_pictures_use_work_item_attachment_urls() {
    const ID: &str = "0f0f0f0f-0000-1111-2222-333333333333";
    let rendered = format!("<p>Evidence:</p><img src=\"\u{0006}/{ID}?fileName=shot.png\">");
    let fake = Fake::default()
        .on(Method::Get, "connectionData as tok-work", identity("id-work", "work@example.com", "Work"))
        .on(Method::Get, "connectionData as tok-code", identity("id-code", "code@example.com", "Code"))
        .on(
            Method::Get,
            "/workItems/7/comments",
            ok(json!({"comments": [
                {"id": 1, "text": "<p>Evidence:</p>", "renderedText": rendered, "createdBy": {"displayName": "A"}, "createdDate": "2026-02-02T00:00:00Z"}
            ]})),
        )
        .on(Method::Get, "/workItems/7/updates", ok(json!({"value": []})))
        .on(Method::Post, "_apis/wit/workitemsbatch", ok(json!({"value": []})))
        .on(Method::Get, "/workitems/7?", ok(full_item()));
    let detail = load_item_detail_with(&fake, parse(CREDS).unwrap(), &wanted("work@example.com")).unwrap();
    assert_eq!(
        detail.comments[0].body,
        format!("<p>Evidence:</p><img src=\"https://dev.azure.com/contoso/Alpha%20One/_apis/wit/attachments/{ID}?fileName=shot.png\">")
    );
}

fn updates() -> Value {
    json!({"value": [
        {"id": 1, "revisedBy": {"displayName": "A"}, "revisedDate": "2026-02-01T00:00:00Z", "fields": {
            "System.State": {"newValue": "New"}, "System.ChangedDate": {"newValue": "2026-01-31T00:00:00Z"}}},
        {"id": 2, "revisedBy": {"displayName": "B"}, "revisedDate": "2026-02-02T00:00:00Z", "fields": {
            "System.Rev": {"oldValue": 1, "newValue": 2}, "System.ChangedDate": {"newValue": "2026-02-01T00:00:00Z"}}},
        {"id": 3, "revisedBy": {"displayName": "C"}, "revisedDate": "9999-01-01T00:00:00Z", "fields": {
            "System.State": {"oldValue": "New", "newValue": "Active"},
            "System.AssignedTo": {"newValue": {"displayName": "Dev Person"}},
            "Microsoft.VSTS.Scheduling.RemainingWork": {"oldValue": 4.0, "newValue": 2.5},
            "System.Description": {"oldValue": "<p>a</p>", "newValue": "<p>b</p>"},
            "System.ChangedDate": {"newValue": "2026-02-03T00:00:00Z"}},
         "relations": {"added": [{"rel": "Hyperlink"}]}}
    ]})
}

fn fake() -> Fake {
    Fake::default()
        .on(Method::Get, "connectionData as tok-work", identity("id-work", "work@example.com", "Work"))
        .on(Method::Get, "connectionData as tok-code", identity("id-code", "code@example.com", "Code"))
        .on(Method::Get, "/workItems/7/comments", ok(comments()))
        .on(Method::Get, "/workItems/7/updates", ok(updates()))
        .on(
            Method::Post,
            "_apis/wit/workitemsbatch",
            ok(json!({"value": [small(3, "Feature", "Active"), small(8, "Task", "New"), small(9, "Task", "Closed"), null]})),
        )
}

#[test]
fn an_item_loads_with_its_family_links_comments_and_history() {
    let fake = fake().on(Method::Get, "/workitems/7?", ok(full_item()));
    let detail = load_item_detail_with(&fake, parse(CREDS).unwrap(), &wanted("work@example.com")).unwrap();

    assert_eq!((detail.item.id, detail.item.rev, detail.item.description_html.as_str()), (7, 4, "<p>full text</p>"));
    let parent = detail.parent.as_ref().unwrap();
    assert_eq!(
        (parent.id, parent.kind.as_str(), parent.title.as_str(), parent.assigned_to.as_str()),
        (3, "Feature", "item 3", "Dev Person")
    );
    assert_eq!(detail.children.iter().map(|c| (c.id, c.state.as_str())).collect::<Vec<_>>(), [(8, "New"), (9, "Closed")]);

    let links: Vec<(&str, &LinkTarget)> = detail.links.iter().map(|l| (l.relation.as_str(), &l.target)).collect();
    assert_eq!(links.len(), 7);
    assert!(matches!(links[0], ("Related", LinkTarget::Item(r)) if r.id == 20 && r.title.is_empty()));
    assert!(matches!(links[1].1, LinkTarget::Address(a) if a.contains("fabrikam")));
    assert_eq!(links[2].1, &LinkTarget::PullRequest { project: "p-guid".into(), repo: "r-guid".into(), id: 41 });
    assert!(matches!(links[3].1, LinkTarget::Commit { sha, .. } if sha == "abcdef0123456789"));
    assert_eq!(links[4].1, &LinkTarget::Branch("feature/x".into()));
    assert_eq!(links[5], ("Hyperlink", &LinkTarget::Address("https://example.com/spec".into())));
    assert_eq!(links[6].1, &LinkTarget::File("notes.pdf".into()));

    let comments: Vec<(&str, &str)> = detail.comments.iter().map(|c| (c.author.as_str(), c.body.as_str())).collect();
    assert_eq!(comments, [("B", "<p><b>new</b></p>"), ("A", "<div>old</div>")]);

    assert_eq!(
        detail.history.iter().map(|h| (h.author.as_str(), h.when.as_str())).collect::<Vec<_>>(),
        [("C", "2026-02-03T00:00:00Z"), ("A", "2026-01-31T00:00:00Z")]
    );
    let latest: Vec<(&str, &str, &str)> =
        detail.history[0].changes.iter().map(|c| (c.field.as_str(), c.old.as_str(), c.new.as_str())).collect();
    assert_eq!(
        latest,
        [
            ("State", "New", "Active"),
            ("Assignee", "", "Dev Person"),
            ("Remaining", "4", "2.5"),
            ("Description", "", ""),
            ("Links", "", "1 added")
        ]
    );
    assert!(detail.errors.is_empty(), "{:?}", detail.errors);

    let seen = fake.seen.lock().unwrap();
    assert!(seen.iter().all(|r| r.method == Method::Get || r.url.contains("/workitemsbatch?")));
    let read = seen.iter().find(|r| r.url.contains("/workitems/7?")).unwrap();
    assert!(read.url.contains("$expand=all") && read.headers.iter().any(|h| h.1 == basic("tok-work")));
    assert!(seen.iter().any(|r| r.url.contains("/contoso/Alpha%20One/_apis/wit/workItems/7/comments")));
}

#[test]
fn a_failed_part_is_named_and_the_rest_still_loads() {
    let fake = Fake::default()
        .on(Method::Get, "connectionData as tok-work", identity("id-work", "work@example.com", "Work"))
        .on(Method::Get, "connectionData as tok-code", status(401))
        .on(Method::Get, "/workitems/7?", ok(full_item()))
        .on(Method::Get, "/workItems/7/comments", status(403))
        .on(Method::Get, "/workItems/7/updates", ok(updates()))
        .on(Method::Post, "_apis/wit/workitemsbatch", status(403));
    let detail = load_item_detail_with(&fake, parse(CREDS).unwrap(), &wanted("work@example.com")).unwrap();
    assert_eq!(detail.history.len(), 2);
    assert_eq!(detail.children.iter().map(|c| c.id).collect::<Vec<_>>(), [8, 9]);
    let notes = detail.errors.join("\n");
    assert!(notes.contains("read comments") && notes.contains("read linked work items"), "{notes}");
    assert!(!notes.contains("tok-"));
}

#[test]
fn another_account_of_the_same_org_is_named_when_it_had_to_read() {
    let fake =
        fake().on(Method::Get, "/workitems/7? as tok-code", status(401)).on(Method::Get, "/workitems/7? as tok-work", ok(full_item()));
    let detail = load_item_detail_with(&fake, parse(CREDS).unwrap(), &wanted("code@example.com")).unwrap();
    assert_eq!(detail.item.account, "work@example.com");
    assert!(detail.errors.iter().any(|e| e.contains("read with work@example.com") && e.contains("code@example.com")));
    assert!(fake.urls().iter().all(|u| !u.contains("fabrikam")));
}

#[test]
fn an_unreadable_item_names_account_org_and_id() {
    let error = load_item_detail_with(&fake(), parse(CREDS).unwrap(), &wanted("work@example.com")).unwrap_err();
    assert!(error.contains("7") && error.contains("contoso") && error.contains("work@example.com"), "{error}");
    let other = ItemRef { org: "unknown".into(), ..wanted("work@example.com") };
    assert!(load_item_detail_with(&fake(), parse(CREDS).unwrap(), &other).unwrap_err().contains("unknown"));
}
