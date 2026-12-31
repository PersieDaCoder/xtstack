use serde_json::{Value, json};
use support::{Fake, Folder, bytes, identity, json as reply, status};
use xtstack_core::client::{HttpResponse, Method};
use xtstack_core::credentials::{Connection, Import, Secret};
use xtstack_core::html::{can_write, edit_loses, join, mention, parts};
use xtstack_core::live::*;
use xtstack_core::model::*;
use xtstack_core::store::{
    Draft, FontPrefs, Settings, Shelf, TableDensity, TablePrefs, TableSettings, ThemeChoice,
};
use xtstack_core::write::{Note, NoteTarget};

mod support;

fn found() -> Import {
    let one = |org: &str, token: &str| Connection {
        key: org.into(),
        org: org.into(),
        project: "Alpha".into(),
        token: Secret::new(token.into()),
        account: Some("a@x.com".into()),
    };
    Import {
        connections: vec![one("contoso", "tok-a"), one("fabrikam", "tok-c")],
        ..Import::default()
    }
}

fn signed() -> Fake {
    Fake::default().on(
        Method::Get,
        "connectionData",
        identity("id-a", "a@x.com", "Ann"),
    )
}

fn place() -> Project {
    Project {
        org: "contoso".into(),
        project: "Alpha".into(),
        account: "a@x.com".into(),
    }
}

fn values(value: Value) -> HttpResponse {
    reply(json!({ "value": value }))
}

#[test]
fn links_and_ids_are_understood() {
    let item = |org: &str, id: u32| {
        Some(Link::Item {
            org: org.into(),
            id,
        })
    };
    let pr = |org: &str, id: u32| {
        Some(Link::Pr {
            org: org.into(),
            id,
        })
    };
    for (typed, wanted) in [
        ("#45494", Some(Link::Bare(45494))),
        (" 45494 ", Some(Link::Bare(45494))),
        (
            "https://dev.azure.com/contoso/Alpha%20B/_workitems/edit/12/",
            item("contoso", 12),
        ),
        (
            "https://dev.azure.com/contoso/Alpha/_boards/board/t/Team/Stories/?workitem=13",
            item("contoso", 13),
        ),
        (
            "https://contoso.visualstudio.com/Alpha/_workitems/edit/12",
            item("contoso", 12),
        ),
        (
            "<https://dev.azure.com/contoso/Alpha/_git/web/pullrequest/9?_a=files>",
            pr("contoso", 9),
        ),
        (
            "https://dev.azure.com/contoso/_git/web/pullrequest/9",
            pr("contoso", 9),
        ),
        ("https://example.com/contoso/Alpha/_workitems/edit/12", None),
        (
            "http://dev.azure.com/contoso/Alpha/_workitems/edit/12",
            None,
        ),
        ("words", None),
    ] {
        assert_eq!(parse_link(typed), wanted, "{typed}");
    }
}

#[test]
fn a_git_remote_names_the_repository() {
    let at = |project: &str, repo: &str| {
        Some(Remote {
            org: "contoso".into(),
            project: project.into(),
            repo: repo.into(),
        })
    };
    for (typed, wanted) in [
        (
            "https://dev.azure.com/contoso/Alpha%20-%20B/_git/web",
            at("Alpha - B", "web"),
        ),
        (
            "https://contoso@dev.azure.com/contoso/Alpha/_git/web/",
            at("Alpha", "web"),
        ),
        (
            "https://contoso.visualstudio.com/DefaultCollection/Alpha/_git/web",
            at("Alpha", "web"),
        ),
        (
            "https://contoso.visualstudio.com/_git/web",
            at("web", "web"),
        ),
        (
            "git@ssh.dev.azure.com:v3/contoso/Alpha%20B/web",
            at("Alpha B", "web"),
        ),
        (
            "ssh://git@ssh.dev.azure.com/v3/contoso/Alpha/web",
            at("Alpha", "web"),
        ),
        (
            "contoso@vs-ssh.visualstudio.com:v3/contoso/Alpha/web",
            at("Alpha", "web"),
        ),
        ("https://github.com/contoso/web.git", None),
        ("git@ssh.dev.azure.com:v3/contoso/web", None),
        ("https://dev.azure.com/contoso/Alpha/_git/", None),
    ] {
        assert_eq!(parse_remote(typed), wanted, "{typed}");
    }
}

#[test]
fn a_branch_name_gives_its_work_item() {
    for (branch, wanted) in [
        ("fix/25107-venue-check", Some(25107)),
        ("22208-enhance-interests", Some(22208)),
        ("users/sam/43731", Some(43731)),
        ("release/2026-12", None),
        ("backup/20261228", None),
        ("feature/43731abc", None),
        ("feature/v2-report", None),
        ("main", None),
    ] {
        assert_eq!(branch_item(branch), wanted, "{branch}");
    }
}

#[test]
fn an_id_is_looked_for_in_every_organization() {
    let one = |id: u32| {
        values(
            json!([{"id": id, "rev": 1, "fields": {"System.TeamProject": "Alpha", "System.State": "Closed"}}]),
        )
    };
    let fake = signed()
        .on(Method::Post, "/contoso/_apis/wit/workitemsbatch", one(7))
        .on(Method::Post, "/fabrikam/_apis/wit/workitemsbatch", one(7))
        .on(
            Method::Get,
            "/fabrikam/_apis/git/pullrequests/7?",
            reply(json!({"pullRequestId": 7, "repository": {"name": "web"}})),
        );
    let all = load_any_with(&fake, found(), &Link::Bare(7));
    assert_eq!(
        (all.items.len(), all.prs.len(), all.notes),
        (2, 1, Vec::new())
    );
    let none = load_any_with(
        &signed(),
        found(),
        &Link::Pr {
            org: "contoso".into(),
            id: 8,
        },
    );
    assert_eq!(
        (none.items.len(), none.prs.len(), none.notes.len()),
        (0, 0, 1)
    );
    assert_eq!(
        load_any_with(
            &signed(),
            found(),
            &Link::Item {
                org: "other".into(),
                id: 8
            }
        )
        .notes,
        ["no PAT for organization other"]
    );
}

#[test]
fn a_form_holds_the_assignee_identity_all_fields_and_comments() {
    let item = json!({
        "id": 5, "rev": 3, "multilineFieldsFormat": {"System.Description": "markdown"},
        "fields": {"System.TeamProject": "Alpha", "System.AssignedTo": {"id": "p", "displayName": "Cara", "uniqueName": "c@x.com"}, "Custom.Points": 1.5, "Custom.On": true},
        "relations": [
            {"rel": "AttachedFile", "url": "https://dev.azure.com/contoso/g/_apis/wit/attachments/1", "attributes": {"name": "a.png", "resourceSize": 9}},
            {"rel": "System.LinkTypes.Hierarchy-Reverse", "url": "https://dev.azure.com/contoso/g/_apis/wit/workItems/4", "attributes": {"name": "Parent"}}
        ]
    });
    let fake = signed().on(Method::Get, "/wit/workitems/5?$expand=all", reply(item)).on(
        Method::Get,
        "/comments?",
        reply(json!({"comments": [
            {"id": 1, "version": 2, "text": "<p>hi</p>", "renderedText": "<p>hi</p>", "format": "html", "createdBy": {"id": "id-a"}},
            {"id": 2, "version": 1, "text": "# hi", "renderedText": "<h1>hi</h1>", "format": "markdown", "createdBy": {"id": "id-z"}}
        ]})),
    );
    let wanted = ItemRef {
        org: "contoso".into(),
        project: "Alpha".into(),
        account: "a@x.com".into(),
        id: 5,
        kind: String::new(),
        title: String::new(),
        state: String::new(),
        assigned_to: String::new(),
        remaining: None,
    };
    let form = load_form_with(&fake, found(), &wanted).unwrap();
    assert_eq!(
        form.assignee,
        Some(Person {
            id: "p".into(),
            name: "Cara".into(),
            unique: "c@x.com".into()
        })
    );
    assert_eq!(
        (form.value("Custom.Points"), form.value("Custom.On")),
        ("1.5", "true")
    );
    assert!(form.is_markdown("System.Description"));
    assert_eq!(
        (form.files.len(), form.files[0].size, form.relations[1].item),
        (1, 9, Some(4))
    );
    assert_eq!(
        (form.comments[0].mine, form.comments[0].source.as_deref()),
        (true, Some("<p>hi</p>"))
    );
    assert_eq!(
        (form.comments[1].mine, form.comments[1].source.as_deref()),
        (false, None)
    );
}

#[test]
fn rendered_comment_pictures_use_work_item_attachment_urls() {
    const ID: &str = "0f0f0f0f-0000-1111-2222-333333333333";
    let rendered = format!("<p>Evidence:</p><img src=\"\u{0006}/{ID}?fileName=shot.png\">");
    let item = json!({"id": 5, "rev": 3, "fields": {"System.TeamProject": "Alpha"}});
    let fake = signed()
        .on(Method::Get, "/wit/workitems/5?$expand=all", reply(item))
        .on(
            Method::Get,
            "/comments?",
            reply(json!({"comments": [
                {"id": 1, "version": 2, "text": "<p>Evidence:</p>", "renderedText": rendered, "format": "html", "createdBy": {"id": "id-a"}}
            ]})),
        );
    let wanted = ItemRef {
        org: "contoso".into(),
        project: "Alpha".into(),
        account: "a@x.com".into(),
        id: 5,
        kind: String::new(),
        title: String::new(),
        state: String::new(),
        assigned_to: String::new(),
        remaining: None,
    };
    let form = load_form_with(&fake, found(), &wanted).unwrap();
    assert_eq!(
        form.comments[0].html,
        format!(
            "<p>Evidence:</p><img src=\"https://dev.azure.com/contoso/Alpha/_apis/wit/attachments/{ID}?fileName=shot.png\">"
        )
    );
}

#[test]
fn type_rules_give_transitions_required_and_allowed_values() {
    let fake = signed()
        .on(Method::Get, "/workitemtypes/User%20Story/fields?", values(json!([{"referenceName": "System.State", "name": "State", "alwaysRequired": true, "allowedValues": ["New", "Active"], "defaultValue": "New"}])))
        .on(Method::Get, "/workitemtypes/User%20Story?", reply(json!({
            "name": "User Story", "states": [{"name": "New", "category": "Proposed"}],
            "transitions": {"": [{"to": "New"}], "New": [{"to": "New"}, {"to": "Active", "actions": []}]}
        })));
    let kind = load_kind_with(&fake, found(), &place(), "User Story").unwrap();
    assert_eq!(
        (kind.first_states(), kind.next_states("new")),
        (&["New".to_string()][..], &["Active".to_string()][..])
    );
    let rule = kind.required().next().unwrap();
    assert_eq!(
        (rule.allowed.as_slice(), rule.default.as_deref()),
        (&["New".to_string(), "Active".to_string()][..], Some("New"))
    );
}

#[test]
fn trees_tags_and_people() {
    let tree = json!({"name": "Alpha", "identifier": "r", "children": [{"name": "S1", "identifier": "s", "attributes": {"startDate": "2026-01-01T00:00:00Z"}}]});
    let fake = signed()
        .on(Method::Get, "/classificationnodes/Iterations", reply(tree))
        .on(Method::Get, "/wit/tags", values(json!([{"name": "ui"}, {"name": "Api"}])))
        .on(Method::Get, "/members?", values(json!([
            {"identity": {"id": "1", "displayName": "Cara Dee", "uniqueName": "c@x.com"}},
            {"identity": {"id": "2", "displayName": "Bob", "uniqueName": "b@x.com"}},
            {"identity": {"id": "3", "displayName": "Team", "uniqueName": "g", "isContainer": true}}
        ])))
        .on(Method::Get, "/teams?", values(json!([{"id": "t", "name": "Team"}])))
        .on(Method::Get, "/_apis/identities?", values(json!([{"id": "9", "providerDisplayName": "Zoe", "properties": {"Account": {"$value": "z@x.com"}}}])));
    let tree = load_iterations_with(&fake, found(), &place()).unwrap();
    assert_eq!(tree.paths(), ["Alpha", "Alpha\\S1"]);
    assert_eq!(
        load_tags_with(&fake, found(), &place()).unwrap(),
        ["Api", "ui"]
    );
    let names = |wanted: &str| {
        load_people_with(&fake, found(), &place(), wanted)
            .unwrap()
            .into_iter()
            .map(|p| p.unique)
            .collect::<Vec<_>>()
    };
    assert_eq!(names("dee"), ["c@x.com"]);
    assert_eq!(names(""), ["b@x.com", "c@x.com"]);
    assert_eq!(names("zoe"), ["z@x.com"]);
}

#[test]
fn files_come_only_from_the_organization_in_azure_devops() {
    const ID: &str = "0f0f0f0f-0000-1111-2222-333333333333";
    const REPO: &str = "11111111-2222-3333-4444-555555555555";
    let fake = signed()
        .on(
            Method::Get,
            "/contoso/_apis/wit/attachments/",
            bytes(b"png"),
        )
        .on(
            Method::Get,
            "/contoso/_apis/git/repositories/",
            bytes(b"shot"),
        );
    let good =
        format!("https://dev.azure.com/contoso/guid/_apis/wit/attachments/{ID}?fileName=a.png");
    let read = |url: &str| load_file_with(&fake, found(), &place(), url, 100);
    assert_eq!(read(&good).unwrap(), b"png");
    assert_eq!(
        read(&format!(
            "https://contoso.visualstudio.com/guid/_apis/wit/attachments/{ID}"
        ))
        .unwrap(),
        b"png"
    );
    let shot = format!(
        "https://dev.azure.com/contoso/guid/_apis/git/repositories/{REPO}/pullRequests/7/attachments/shot.png"
    );
    assert_eq!(read(&shot).unwrap(), b"shot");
    assert!(
        fake.urls().iter().any(|u| u == &format!("https://dev.azure.com/contoso/_apis/git/repositories/{REPO}/pullRequests/7/attachments/shot.png?api-version=7.1")),
        "git attachment URL: {:?}",
        fake.urls()
    );
    let count = fake.urls().len();
    for bad in [
        format!("https://dev.azure.com/other/_apis/wit/attachments/{ID}"),
        format!("https://dev.azure.com.evil.com/contoso/_apis/wit/attachments/{ID}"),
        format!("http://dev.azure.com/contoso/_apis/wit/attachments/{ID}"),
        format!("https://user@dev.azure.com/contoso/_apis/wit/attachments/{ID}"),
        "https://dev.azure.com/contoso/_apis/wit/attachments/../../projects".to_string(),
        "https://example.com/a.png".to_string(),
    ] {
        assert!(read(&bad).is_err(), "{bad}");
    }
    assert_eq!(fake.urls().len(), count);
}

fn overview_fake() -> Fake {
    let pr = json!({
        "pullRequestId": 7, "status": "active", "title": "T", "description": "Why", "mergeStatus": "succeeded", "createdBy": {"id": "c", "displayName": "Cara"},
        "repository": {"id": "repo-1", "name": "web", "project": {"id": "proj-1", "name": "Alpha"}}, "lastMergeSourceCommit": {"commitId": "abc"},
        "reviewers": [{"id": "id-a", "displayName": "Ann", "vote": 10, "isRequired": true}], "autoCompleteSetBy": {"id": "c", "displayName": "Cara"}
    });
    signed()
        .on(Method::Get, "/git/pullrequests/7?", reply(pr))
        .on(Method::Get, "policy/evaluations", values(json!([
            {"evaluationId": "1", "status": "rejected", "configuration": {"isBlocking": true, "type": {"displayName": "Build"}, "settings": {"displayName": "CI"}}, "context": {"buildId": 88}},
            {"evaluationId": "2", "status": "approved", "configuration": {"isBlocking": true, "type": {"displayName": "Reviewers"}}}
        ])))
        .on(Method::Get, "policy/configurations", values(json!([])))
        .on(Method::Get, "/statuses?", values(json!([{"id": 1, "state": "pending", "context": {"name": "sonar", "genre": "q"}}, {"id": 2, "state": "succeeded", "context": {"name": "sonar", "genre": "q"}}])))
        .on(Method::Get, "/commits?", values(json!([{"commitId": "abc", "comment": "fix", "author": {"name": "Cara", "email": "C@x.com", "date": "2026-01-02T00:00:00Z"}}])))
        .on(Method::Get, "/iterations?", values(json!([{"id": 2, "createdDate": "2026-01-03T00:00:00Z"}, {"id": 1, "createdDate": "2026-01-01T00:00:00Z"}])))
        .on(Method::Get, "/workitems?", values(json!([{"id": "45"}])))
        .on(Method::Post, "workitemsbatch", values(json!([{"id": 45, "fields": {"System.Title": "Story", "System.TeamProject": "Alpha"}}])))
        .on(Method::Get, "/threads?", values(json!([
            {"id": 3, "status": "active", "lastUpdatedDate": "2026-01-02T00:00:00Z",
             "threadContext": {"filePath": "/a.rs", "rightFileStart": {"line": 4, "offset": 1}, "rightFileEnd": {"line": 6, "offset": 2}},
             "comments": [{"id": 1, "content": "why", "commentType": "text", "publishedDate": "2026-01-02T00:00:00Z", "author": {"id": "id-a", "displayName": "Ann"}}]}
        ])))
}

#[test]
fn an_overview_joins_policies_statuses_commits_items_and_threads() {
    let key = PrKey {
        place: place(),
        repo: "web".into(),
        id: 7,
    };
    let all = load_overview_with(&overview_fake(), found(), &key).unwrap();
    assert_eq!(all.notes, Vec::<String>::new());
    assert_eq!(
        all.blockers()
            .map(|c| (c.name.as_str(), c.build))
            .collect::<Vec<_>>(),
        [("CI", Some(88))]
    );
    assert_eq!(
        all.checks.last().map(|c| (c.name.as_str(), c.state)),
        Some(("sonar", CheckState::Approved))
    );
    assert_eq!(
        (all.commits[0].email.as_str(), all.latest(), all.reviewed),
        ("c@x.com", 2, Some(1))
    );
    assert_eq!(
        (
            all.items[0].title.as_str(),
            all.strategies.len(),
            all.head.as_str()
        ),
        ("Story", 4, "abc")
    );
    assert!(all.reviewers[0].me && all.reviewers[0].required && all.auto_complete.is_some());
    let thread = &all.threads[0];
    assert_eq!(
        (
            thread.first,
            thread.last,
            thread.comments[0].mine,
            all.pr.open_threads
        ),
        (Some(4), Some(6), true, 1)
    );
}

#[test]
fn compare_reads_the_changes_between_two_iterations() {
    let fake = overview_fake().on(
        Method::Get,
        "/iterations/2/changes?$compareTo=1&",
        reply(json!({"changeEntries": []})),
    );
    let pr = load_overview_with(
        &fake,
        found(),
        &PrKey {
            place: place(),
            repo: "web".into(),
            id: 7,
        },
    )
    .unwrap()
    .pr;
    load_compare_with(&fake, found(), &pr, 1, 2, Limits::default()).unwrap();
    assert!(
        fake.urls()
            .iter()
            .any(|u| u.contains("$iteration=2&$baseIteration=1"))
    );
    assert!(load_compare_with(&fake, found(), &pr, 2, 2, Limits::default()).is_err());
}

#[test]
fn changed_items_are_asked_with_time_and_known_ids() {
    let fake = signed().on(
        Method::Post,
        "/wiql?timePrecision=true",
        reply(json!({"workItems": []})),
    );
    load_changed_with(&fake, found(), &place(), "2026-01-02T03:04:05Z", &[5, 6]).unwrap();
    let seen = fake.seen.lock().unwrap();
    let body = String::from_utf8(
        seen.iter()
            .find(|r| r.url.contains("wiql"))
            .unwrap()
            .body
            .clone()
            .unwrap(),
    )
    .unwrap();
    assert!(
        body.contains("[System.ChangedDate] > '2026-01-02T03:04:05Z'")
            && body.contains("[System.Id] IN (5, 6)"),
        "{body}"
    );
}

#[test]
fn search_words_stay_inside_the_query() {
    let fake = signed().on(Method::Post, "/wiql", reply(json!({"workItems": []})));
    search_items_with(&fake, found(), &place(), "it's").unwrap();
    let seen = fake.seen.lock().unwrap();
    let body = String::from_utf8(
        seen.iter()
            .find(|r| r.url.contains("wiql"))
            .unwrap()
            .body
            .clone()
            .unwrap(),
    )
    .unwrap();
    assert!(body.contains("'it''s'"), "{body}");
}

#[test]
fn repos_branches_builds_and_a_refused_read() {
    let key = PrKey {
        place: place(),
        repo: "web".into(),
        id: 7,
    };
    let fake = signed()
        .on(Method::Get, "/repositories?", values(json!([{"id": "1", "name": "web", "defaultBranch": "refs/heads/main"}, {"id": "2", "name": "old", "isDisabled": true}])))
        .on(Method::Get, "/refs?filter=heads/&filterContains=fe%2Fa", values(json!([{"name": "refs/heads/fe/a", "objectId": "abc"}])))
        .on(Method::Get, "/build/builds", status(401));
    let repos = load_repos_with(&fake, found(), &place()).unwrap();
    assert_eq!((repos.len(), repos[0].default_branch.as_str()), (1, "main"));
    assert_eq!(
        load_branches_with(&fake, found(), &place(), "web", "fe/a").unwrap()[0].name,
        "fe/a"
    );
    assert!(
        load_builds_with(&fake, found(), &key)
            .unwrap_err()
            .contains("401")
    );
}

#[test]
fn rich_text_splits_into_parts_that_join_to_the_same_text() {
    let table = "<table><tr><td>x</td></tr></table>";
    for html in [
        "<p>a</p><p>b</p>".to_string(),
        format!("<p>a</p>{table}<p>b <b>c</b></p>"),
        format!("<div><p>a</p>{table}<ul><li>b</li></ul></div>"),
        format!("lead {table} tail &amp; <br>"),
        "<p>open <b>x".to_string(),
        "<p title='a>b'>x</p><!-- <p> --><p>y</p>".to_string(),
        "a < b and c".to_string(),
        String::new(),
    ] {
        assert_eq!(join(&parts(&html)), html);
    }
    let html = format!("<p>a</p>{table}<p>b</p>");
    let split: Vec<(String, bool)> = parts(&html)
        .into_iter()
        .map(|p| (p.html, p.editable))
        .collect();
    assert_eq!(
        split,
        [
            ("<p>a</p>".to_string(), true),
            (table.to_string(), false),
            ("<p>b</p>".to_string(), true)
        ]
    );
    assert!(!edit_loses(&html, &format!("<p>new <b>x</b></p>{table}")));
    assert!(edit_loses(&html, "<p>new</p>"));
    assert!(edit_loses(&html, &format!("<script>x</script>{table}")));
    assert!(!edit_loses("<p>a</p>", ""));
    assert!(can_write(
        "<p>see</p><p><img src=\"https://dev.azure.com/contoso/g/_apis/wit/attachments/1?fileName=a.png\"></p>"
    ));
    let tag = format!("<p>{} look</p>", mention("id-1", "Ann <x>"));
    assert!(can_write(&tag), "{tag}");
    assert!(tag.contains("version:2.0,id-1") && tag.contains("@Ann &lt;x&gt;"));
    assert!(parts(&tag).iter().all(|p| p.editable));
}

#[test]
fn drafts_settings_and_the_cache_live_in_the_given_folder() {
    let folder = Folder::new();
    let shelf = Shelf::new(&folder.0);
    assert!(
        shelf.drafts().unwrap().is_empty()
            && shelf.snapshot().unwrap().is_none()
            && shelf.marks().unwrap().is_first()
    );
    let key = PrKey {
        place: place(),
        repo: "web".into(),
        id: 7,
    };
    let draft = |text: &str| Draft::Review {
        pr: key.clone(),
        seen: 2,
        compared_from: None,
        notes: vec![Note {
            target: NoteTarget::Pr,
            text: text.into(),
        }],
        vote: Some(Vote::Approved),
    };
    shelf.keep_draft(&draft("one")).unwrap();
    shelf.keep_draft(&draft("two")).unwrap();
    assert_eq!(shelf.drafts().unwrap(), [draft("two")]);
    shelf.drop_draft(&draft("two").key()).unwrap();
    assert!(shelf.drafts().unwrap().is_empty());
    let fresh = Settings::default();
    assert!(fresh.sidebar_open && fresh.dark.is_none() && fresh.scale.is_none());
    assert_eq!(fresh.tables.density, TableDensity::Comfortable);
    assert_eq!(
        (fresh.theme, fresh.fonts),
        (ThemeChoice::NightAscent, FontPrefs::default())
    );
    let old: Settings = serde_json::from_str("{}").unwrap();
    assert!(
        old.sidebar_open && old.dark.is_none(),
        "older settings open the sidebar and keep following the system theme"
    );
    assert_eq!(
        old.tables,
        TableSettings::default(),
        "older settings files gain the default table preferences"
    );
    assert_eq!(
        (old.theme, old.fonts),
        (ThemeChoice::NightAscent, FontPrefs::default()),
        "older settings keep the default palette and fonts"
    );
    for (pairing, fonts) in [
        ("host", FontPrefs::default()),
        ("inter", FontPrefs::new("Inter", "JetBrains Mono")),
        ("ibm-plex", FontPrefs::new("IBM Plex Sans", "IBM Plex Mono")),
        (
            "system",
            FontPrefs::new(FontPrefs::SYSTEM_TEXT, FontPrefs::SYSTEM_DATA),
        ),
    ] {
        let old: Settings = serde_json::from_str(&format!(r#"{{"font":"{pairing}"}}"#)).unwrap();
        assert_eq!(old.fonts, fonts, "the {pairing} pairing keeps its families");
    }
    let settings = Settings {
        emails: vec![("a@x.com".into(), "dev@mail.com".into())],
        ..Settings::default()
    };
    shelf.save_settings(&settings).unwrap();
    assert_eq!(shelf.settings().unwrap(), settings);
    let tables = TableSettings {
        density: TableDensity::Compact,
        work: TablePrefs {
            hidden: ["type".into()].into(),
            order: vec!["title".into(), "id".into()],
            widths: [("id".to_owned(), 88.0)].into(),
        },
        ..TableSettings::default()
    };
    let tuned = Settings {
        tables: tables.clone(),
        theme: ThemeChoice::Kanagawa,
        fonts: FontPrefs::new("Avenir Next", "Menlo"),
        ..settings.clone()
    };
    shelf.save_settings(&tuned).unwrap();
    let kept = shelf.settings().unwrap();
    assert_eq!(
        kept.tables, tables,
        "table preferences round-trip through the shelf"
    );
    assert_eq!(
        (kept.theme, kept.fonts),
        (
            ThemeChoice::Kanagawa,
            FontPrefs::new("Avenir Next", "Menlo")
        ),
        "theme and font choices round-trip through the shelf"
    );
    let snapshot = Snapshot {
        projects: vec![
            place(),
            Project {
                org: "fabrikam".into(),
                ..place()
            },
        ],
        ..Snapshot::default()
    };
    shelf.save_snapshot(&snapshot, "2026-01-02").unwrap();
    shelf.forget("CONTOSO", "A@x.com").unwrap();
    let kept = shelf.snapshot().unwrap().unwrap();
    assert_eq!(
        (kept.at.as_str(), kept.snapshot.projects.len()),
        ("2026-01-02", 1)
    );
}

#[test]
fn avatars_use_the_custom_azure_devops_picture_and_skip_generated_ones() {
    let fake = signed()
        .on(
            Method::Get,
            "vssps.dev.azure.com/contoso/_apis/identities",
            reply(json!({"value": [
                {"id": "other", "providerDisplayName": "Someone Else", "properties": {"Account": {"$value": "other@x.com"}}},
                {"id": "id-mason", "providerDisplayName": "Mason Torres", "subjectDescriptor": "aad.mason", "properties": {"Account": {"$value": "mason@x.com"}}}
            ]})),
        )
        .on(Method::Get, "graph/Subjects/aad.mason/avatars", reply(json!({"isAutoGenerated": false, "value": "iVBORw0KGgo="})));
    let bytes = load_avatar_with(&fake, found(), "contoso", "mason@x.com").unwrap();
    assert_eq!(bytes, vec![137, 80, 78, 71, 13, 10, 26, 10]);

    let generated = signed()
        .on(
            Method::Get,
            "vssps.dev.azure.com/contoso/_apis/identities",
            reply(json!({"value": [{"id": "id-auto", "providerDisplayName": "Auto User", "subjectDescriptor": "aad.auto", "properties": {"Account": {"$value": "auto@x.com"}}}]})),
        )
        .on(Method::Get, "graph/Subjects/aad.auto/avatars", reply(json!({"isAutoGenerated": true, "value": "iVBORw0KGgo="})));
    assert!(
        load_avatar_with(&generated, found(), "contoso", "auto@x.com")
            .unwrap()
            .is_empty()
    );
}

#[test]
fn people_search_without_a_project_uses_the_directory() {
    let fake = signed().on(
        Method::Get,
        "/_apis/identities?",
        values(json!([
            {"id": "1", "providerDisplayName": "Thinh Pham", "properties": {"Account": {"$value": "thinh@x.com"}}}
        ])),
    );
    let blank = Project {
        project: String::new(),
        ..place()
    };
    let people = load_people_with(&fake, found(), &blank, "Thi").unwrap();
    assert_eq!(
        people
            .iter()
            .map(|p| (p.name.as_str(), p.unique.as_str()))
            .collect::<Vec<_>>(),
        [("Thinh Pham", "thinh@x.com")]
    );
    assert!(
        !fake
            .urls()
            .iter()
            .any(|u| u.contains("/teams") || u.contains("/members")),
        "project teams were read without a project"
    );
}
