mod support;

use serde_json::{Value, json};
use support::{Fake, identity, json as ok, status};
use xtstack_core::accounts::credentials::{Import, parse};
use xtstack_core::ado_http::client::Method;
use xtstack_core::dates::{Day, typed};
use xtstack_core::model::{Project, Sprint};
use xtstack_core::query::read_queries::{load_queries_with, run_query_with};
use xtstack_core::query::wiql::{Clause, Op, Query};
use xtstack_core::sprint::read_sprints::{load_sprint_items_with, load_sprints_with};
use xtstack_core::storage::store::{LocalQuery, load_queries, save_queries};

fn creds() -> Import {
    parse(
        r#"{"tenants":{
        "a-work":{"org":"contoso","project":"Alpha","token":"tok-work"},
        "b-code":{"org":"contoso","project":"Alpha","token":"tok-code"}
    }}"#,
    )
    .unwrap()
}

fn place() -> Project {
    Project { org: "contoso".into(), project: "Alpha One".into(), account: "work@example.com".into() }
}

fn fake() -> Fake {
    Fake::default().on(Method::Get, "connectionData as tok-work", identity("id-work", "work@example.com", "Work")).on(
        Method::Get,
        "connectionData as tok-code",
        identity("id-code", "code@example.com", "Code"),
    )
}

fn item(id: u32, parent: Option<u32>) -> Value {
    let mut fields = json!({"System.WorkItemType": "Task", "System.Title": format!("t{id}"), "System.State": "New", "Microsoft.VSTS.Common.Priority": 2, "System.AreaPath": "Alpha One\\Web"});
    if let Some(parent) = parent {
        fields["System.Parent"] = json!(parent);
    }
    json!({"id": id, "rev": 1, "fields": fields})
}

fn sprint() -> Sprint {
    Sprint { id: "s-2".into(), name: "Sprint 2".into(), path: "Alpha One\\Sprint 2".into(), start: None, finish: None }
}

#[test]
fn sprints_come_from_the_team_of_the_user() {
    let fake = fake()
        .on(Method::Get, "teams?$top=200&$mine=true", ok(json!({"value": [{"id": "2", "name": "Web Team"}]})))
        .on(Method::Get, "/teams?", ok(json!({"value": [{"id": "1", "name": "Alpha One Team"}, {"id": "2", "name": "Web Team"}]})))
        .on(Method::Get, "Alpha%20One/Web%20Team/_apis/work/teamsettings/iterations?", ok(json!({"value": [
            {"id": "s-2", "name": "Sprint 2", "path": "Alpha One\\Sprint 2", "attributes": {"startDate": "2026-12-14T00:00:00Z", "finishDate": "2026-12-28T00:00:00Z", "timeFrame": "current"}}
        ]})))
        .on(Method::Get, "_apis/wit/workitemtypes?", ok(json!({"value": [{"name": "Task", "states": [{"name": "New", "category": "Proposed"}, {"name": "Closed", "category": "Completed"}]}]})));
    let plan = load_sprints_with(&fake, creds(), &place(), None).unwrap();
    assert_eq!((plan.team.as_deref(), plan.teams.len(), plan.reader.as_str()), (Some("Web Team"), 2, "work@example.com"));
    assert_eq!(plan.sprints[0].start.as_deref(), Some("2026-12-14T00:00:00Z"));
    assert_eq!(plan.kinds[0].states[1], ("Closed".to_owned(), "Completed".to_owned()));
    assert!(plan.notes.is_empty(), "{:?}", plan.notes);
}

#[test]
fn a_missing_team_scope_is_named_and_the_project_sprints_are_used() {
    let fake = fake().on(Method::Get, "/teams?", status(401)).on(Method::Get, "teamsettings", status(403)).on(
        Method::Get,
        "classificationnodes/Iterations",
        ok(json!({"name": "Alpha One", "children": [
            {"identifier": "s-1", "name": "Sprint 1", "attributes": {"startDate": "2026-12-01T00:00:00Z"}},
            {"identifier": "r", "name": "Release", "children": [{"identifier": "s-2", "name": "Sprint 2"}]}
        ]})),
    );
    let plan = load_sprints_with(&fake, creds(), &place(), None).unwrap();
    let paths: Vec<&str> = plan.sprints.iter().map(|s| s.path.as_str()).collect();
    assert_eq!(paths, ["Alpha One\\Sprint 1", "Alpha One\\Release\\Sprint 2"]);
    let notes = plan.notes.join("\n");
    assert!(notes.contains("scope Project and Team (read)") && notes.contains("scope Work Items (read)"), "{notes}");
}

#[test]
fn a_team_without_sprints_shows_the_project_sprints_and_reads_them_by_path() {
    let fake = fake()
        .on(Method::Get, "teams?$top=200&$mine=true", ok(json!({"value": [{"id": "2", "name": "Web Team"}]})))
        .on(Method::Get, "/teams?", ok(json!({"value": [{"id": "2", "name": "Web Team"}]})))
        .on(Method::Get, "teamsettings/iterations?", ok(json!({"value": []})))
        .on(
            Method::Get,
            "classificationnodes/Iterations",
            ok(json!({"name": "Alpha One", "children": [{"identifier": "s-2", "name": "Sprint 2"}]})),
        )
        .on(Method::Get, "_apis/wit/workitemtypes?", ok(json!({"value": []})))
        .on(Method::Post, "_apis/wit/wiql", ok(json!({"workItems": [{"id": 7}]})))
        .on(Method::Post, "workitemsbatch", ok(json!({"value": [item(7, None)]})));
    let plan = load_sprints_with(&fake, creds(), &place(), None).unwrap();
    assert_eq!(plan.sprints.iter().map(|s| s.path.as_str()).collect::<Vec<_>>(), ["Alpha One\\Sprint 2"]);
    assert_eq!(plan.notes, ["Web Team has no sprints, so these are the sprints of the project."]);
    let set = load_sprint_items_with(&fake, creds(), &place(), plan.team.as_deref(), &plan.sprints[0]).unwrap();
    assert_eq!(set.rows, [(7, None)]);
    assert!(set.notes.is_empty(), "{:?}", set.notes);
    assert!(!fake.urls().iter().any(|u| u.contains("/workitems?")), "{:?}", fake.urls());
}

#[test]
fn sprint_items_keep_parents_from_another_sprint() {
    let batch = ok(json!({"value": [item(7, Some(3)), item(8, None)]}));
    let fake = fake()
        .on(Method::Get, "iterations/s-2/workitems", ok(json!({"workItemRelations": [{"target": {"id": 7}}, {"target": {"id": 8}}]})))
        .on(Method::Post, "workitemsbatch", batch)
        .on(Method::Post, "workitemsbatch", ok(json!({"value": [item(3, None)]})));
    let set = load_sprint_items_with(&fake, creds(), &place(), Some("Web Team"), &sprint()).unwrap();
    assert_eq!(set.rows, [(7, Some(3)), (8, None), (3, None)]);
    assert_eq!((set.items[0].priority, set.items[0].area.as_str()), (Some(2), "Alpha One\\Web"));
}

#[test]
fn sprint_items_fall_back_to_the_iteration_path() {
    let fake = fake()
        .on(Method::Get, "iterations/s-2/workitems", status(401))
        .on(Method::Post, "_apis/wit/wiql", ok(json!({"workItems": [{"id": 7}]})))
        .on(Method::Post, "workitemsbatch", ok(json!({"value": [item(7, None)]})));
    let set = load_sprint_items_with(&fake, creds(), &place(), None, &sprint()).unwrap();
    assert_eq!(set.rows, [(7, None)]);
    assert!(set.notes[0].contains("read sprint items"), "{:?}", set.notes);
    let sent = fake.seen.lock().unwrap().iter().filter_map(|r| r.body.clone()).map(|b| String::from_utf8(b).unwrap()).collect::<String>();
    assert!(sent.contains("[System.IterationPath] = 'Alpha One\\\\Sprint 2'"), "{sent}");
}

#[test]
fn saved_queries_are_read_to_the_last_folder() {
    let fake = fake()
        .on(Method::Get, "queries/f-2?", ok(json!({"id": "f-2", "name": "Deep", "isFolder": true, "children": [{"id": "q-2", "name": "Two", "wiql": "SELECT [System.Id] FROM workitems"}]})))
        .on(Method::Get, "queries?", ok(json!({"value": [
            {"id": "f-1", "name": "Shared Queries", "isFolder": true, "hasChildren": true, "children": [{"id": "f-2", "name": "Deep", "isFolder": true, "hasChildren": true}]}
        ]})));
    let tree = load_queries_with(&fake, creds(), &place()).unwrap();
    assert_eq!(tree.roots[0].children[0].children[0].name, "Two");
    assert!(fake.seen.lock().unwrap().iter().all(|r| r.method == Method::Get));
}

#[test]
fn a_query_runs_as_a_read_and_shows_the_reason_when_it_fails() {
    let links = json!({"workItemRelations": [{"target": {"id": 7}}, {"source": {"id": 7}, "target": {"id": 8}}]});
    let fake = fake()
        .on(Method::Get, "/teams?", ok(json!({"value": [{"id": "2", "name": "Web Team"}]})))
        .on(Method::Post, "Alpha%20One/Web%20Team/_apis/wit/wiql", ok(links))
        .on(Method::Post, "workitemsbatch", ok(json!({"value": [item(7, None), item(8, Some(7))]})));
    let set = run_query_with(
        &fake,
        creds(),
        &place(),
        None,
        "SELECT [System.Id] FROM workitems WHERE [System.IterationPath] = @CurrentIteration",
    )
    .unwrap();
    assert_eq!(set.rows, [(7, None), (8, Some(7))]);

    let mut wrong = status(400);
    wrong.body = br#"{"message": "TF51005: The query references a field that does not exist."}"#.to_vec();
    let fake = support::Fake::default().on(Method::Get, "connectionData", identity("id-work", "work@example.com", "Work")).on(
        Method::Post,
        "wiql",
        wrong,
    );
    let error = run_query_with(&fake, creds(), &place(), None, "SELECT [Bad] FROM workitems").unwrap_err();
    assert_eq!(error.matches("TF51005").count(), 1, "{error}");
}

#[test]
fn query_rows_and_text_say_the_same() {
    let mut query = Query {
        tree: false,
        columns: vec!["System.Id".into(), "System.Title".into()],
        clauses: vec![Clause::new("System.TeamProject", Op::Is, "@Project")],
        order: vec![("System.ChangedDate".into(), true)],
    };
    query.clauses.push(Clause::new("System.State", Op::In, "New, Active"));
    query.clauses.push(Clause { grouped: true, or: true, ..Clause::new("System.Title", Op::Contains, "it's") });
    query.clauses.push(Clause::new("System.ChangedDate", Op::AtLeast, "@Today - 7"));
    query.clauses.push(Clause::new("Microsoft.VSTS.Scheduling.RemainingWork", Op::Greater, "1.5"));
    let text = query.to_text();
    assert!(text.contains("([System.State] IN ('New', 'Active')\n    OR [System.Title] CONTAINS 'it''s')"), "{text}");
    assert!(
        text.contains("[System.ChangedDate] >= @Today - 7") && text.contains("[Microsoft.VSTS.Scheduling.RemainingWork] > 1.5"),
        "{text}"
    );
    assert_eq!(Query::parse(&text).unwrap(), query);
    query.tree = true;
    assert_eq!(Query::parse(&query.to_text()).unwrap(), query);
    query.clauses.clear();
    assert_eq!(Query::parse(&query.to_text()).unwrap(), query);
}

#[test]
fn text_that_rows_cannot_show_is_named() {
    let bad = |filter: &str| Query::parse(&format!("select [System.Id] from WorkItems where {filter}")).unwrap_err();
    assert!(bad("[System.State] EVER 'New'").contains("EVER"));
    assert!(bad("([a] = 1 and ([b] = 2 or ([c] = 3 and [d] = 4)))").contains("group"));
    assert!(bad("[System.Title] = 'x").contains("quote"));
    assert!(Query::parse("select [System.Id] from WorkItemLinks where [Source].[System.Id] > 1 mode (MustContain)").is_err());
    let saved = "select [System.Id], [System.Title] from WorkItemLinks where ([Source].[System.TeamProject] = @project and [Source].[System.AssignedTo] = @me) and ([System.Links.LinkType] = 'System.LinkTypes.Hierarchy-Forward') and ([Target].[System.WorkItemType] <> '') order by [System.Id] mode (Recursive)";
    let query = Query::parse(saved).unwrap();
    assert!(query.tree && query.clauses.len() == 2 && query.clauses[1].value == "@me");
}

#[test]
fn short_dates_find_the_nearest_day() {
    let today = Day::new(2026, 12, 26).unwrap();
    let day = |text: &str| typed(text, today).map(|d| d.to_string());
    assert_eq!(day("today").as_deref(), Some("2026-12-26"));
    assert_eq!(day("+7").as_deref(), Some("2027-01-02"));
    assert_eq!(day("2").as_deref(), Some("2027-01-02"));
    assert_eq!(day("28/11").as_deref(), Some("2026-11-28"));
    assert_eq!(day("2028-02-29").as_deref(), Some("2028-02-29"));
    for text in ["2026-02-29", "31/2", "soon", "1/2/3", "", "0"] {
        assert_eq!(day(text), None, "{text}");
    }
    assert_eq!(Day::new(2026, 12, 14).unwrap().work_days_to(Day::new(2026, 12, 25).unwrap()), 10);
}

#[test]
fn local_queries_survive_a_restart() {
    let folder = std::env::temp_dir().join(format!("xtstack-store-{}", std::process::id()));
    let path = folder.join("deep/queries.json");
    assert_eq!(load_queries(&path).unwrap(), []);
    let saved = vec![LocalQuery {
        org: "contoso".into(),
        project: "Alpha".into(),
        name: "My \"open\" bugs".into(),
        wiql: "SELECT [System.Id]\nFROM workitems".into(),
    }];
    save_queries(&path, &saved).unwrap();
    assert_eq!(load_queries(&path).unwrap(), saved);
    std::fs::write(&path, "{").unwrap();
    assert!(load_queries(&path).unwrap_err().contains("not valid JSON"));
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn filtered_tasks_use_the_assignee_tag_state_type_and_title_clauses() {
    let fake = fake().on(Method::Post, "_apis/wit/wiql", ok(json!({"workItems": [{"id": 7}]}))).on(
        Method::Post,
        "workitemsbatch",
        ok(json!({"value": [item(7, None)]})),
    );
    let filter = xtstack_core::work_items::read_item_lists::TaskFilter {
        assignees: vec!["Huy Ly".into()],
        tags: vec!["sxp-int-graph-v2".into()],
        states: vec!["Testing".into()],
        kinds: vec!["Task".into()],
        text: "Graph".into(),
    };
    let places = [place(), place()];
    let set = xtstack_core::query::read_queries::load_filter_tasks_with(&fake, creds(), &places, &filter).unwrap();
    assert_eq!(set.rows, [(7, None)]);
    let sent: String = fake
        .seen
        .lock()
        .unwrap()
        .iter()
        .filter(|r| r.method == Method::Post && r.url.contains("wiql"))
        .filter_map(|r| r.body.as_ref())
        .map(|b| String::from_utf8_lossy(b).into_owned())
        .collect();
    for clause in [
        "[System.TeamProject] = 'Alpha One'",
        "[System.WorkItemType] CONTAINS 'Task'",
        "[System.State] CONTAINS 'Testing'",
        "[System.AssignedTo] CONTAINS 'Huy Ly'",
        "[System.Tags] CONTAINS 'sxp-int-graph-v2'",
        "[System.Title] CONTAINS 'Graph'",
    ] {
        assert!(sent.contains(clause), "missing {clause}: {sent}");
    }
    let expected = "SELECT [System.Id] FROM WorkItems WHERE [System.TeamProject] = 'Alpha One' AND [System.WorkItemType] CONTAINS 'Task' AND [System.State] CONTAINS 'Testing' AND [System.AssignedTo] CONTAINS 'Huy Ly' AND [System.Tags] CONTAINS 'sxp-int-graph-v2' AND [System.Title] CONTAINS 'Graph' ORDER BY [System.ChangedDate] DESC";
    assert!(sent.contains(expected), "single-value WIQL changed: {sent}");
    assert_eq!(fake.seen.lock().unwrap().iter().filter(|r| r.method == Method::Post && r.url.contains("wiql")).count(), 1);
    let empty = xtstack_core::work_items::read_item_lists::TaskFilter::default();
    assert!(xtstack_core::query::read_queries::load_filter_tasks_with(&fake, creds(), &places, &empty).is_err());
}

fn work_item(id: u32, kind: &str, state: &str, assignee: &str, tags: &str, title: &str) -> xtstack_core::model::WorkItem {
    xtstack_core::model::WorkItem {
        org: "contoso".into(),
        project: "Alpha One".into(),
        account: "work@example.com".into(),
        id,
        rev: 1,
        kind: kind.into(),
        title: title.into(),
        state: state.into(),
        assigned_to: assignee.into(),
        iteration: String::new(),
        area: String::new(),
        tags: tags.into(),
        priority: None,
        created: String::new(),
        changed: String::new(),
        description_html: String::new(),
        acceptance_html: String::new(),
        remaining_work: None,
        original_estimate: None,
        start_date: None,
        finish_date: None,
    }
}

#[test]
fn multiple_filter_values_are_ored_within_a_category_and_anded_across_categories() {
    let fake = fake().on(Method::Post, "_apis/wit/wiql", ok(json!({"workItems": [{"id": 7}]}))).on(
        Method::Post,
        "workitemsbatch",
        ok(json!({"value": [item(7, None)]})),
    );
    let filter = xtstack_core::work_items::read_item_lists::TaskFilter {
        assignees: vec!["Huy Ly".into(), "Alex Demo".into()],
        tags: vec!["sxp-int-graph-v2".into(), "urgent".into()],
        states: vec!["Testing".into(), "Active".into()],
        kinds: vec!["Task".into(), "Bug".into()],
        text: "Graph".into(),
    };
    let places = [place()];
    let set = xtstack_core::query::read_queries::load_filter_tasks_with(&fake, creds(), &places, &filter).unwrap();
    assert_eq!(set.rows, [(7, None)]);
    let sent: String = fake
        .seen
        .lock()
        .unwrap()
        .iter()
        .filter(|r| r.method == Method::Post && r.url.contains("wiql"))
        .filter_map(|r| r.body.as_ref())
        .map(|b| String::from_utf8_lossy(b).into_owned())
        .collect();
    let expected = "SELECT [System.Id] FROM WorkItems WHERE [System.TeamProject] = 'Alpha One' AND ([System.WorkItemType] CONTAINS 'Task' OR [System.WorkItemType] CONTAINS 'Bug') AND ([System.State] CONTAINS 'Testing' OR [System.State] CONTAINS 'Active') AND ([System.AssignedTo] CONTAINS 'Huy Ly' OR [System.AssignedTo] CONTAINS 'Alex Demo') AND ([System.Tags] CONTAINS 'sxp-int-graph-v2' OR [System.Tags] CONTAINS 'urgent') AND [System.Title] CONTAINS 'Graph' ORDER BY [System.ChangedDate] DESC";
    assert!(sent.contains(expected), "missing grouped WIQL: {sent}");
    assert_eq!(fake.seen.lock().unwrap().iter().filter(|r| r.method == Method::Post && r.url.contains("wiql")).count(), 1);
}

#[test]
fn wiql_filter_escapes_quotes_and_splits_tags_on_semicolons() {
    let fake = fake().on(Method::Post, "_apis/wit/wiql", ok(json!({"workItems": [{"id": 7}]}))).on(
        Method::Post,
        "workitemsbatch",
        ok(json!({"value": [item(7, None)]})),
    );
    let filter = xtstack_core::work_items::read_item_lists::TaskFilter {
        assignees: vec!["O'Brien".into()],
        tags: vec!["FE; urgent".into()],
        ..Default::default()
    };
    xtstack_core::query::read_queries::load_filter_tasks_with(&fake, creds(), &[place()], &filter).unwrap();
    let sent: String = fake
        .seen
        .lock()
        .unwrap()
        .iter()
        .filter(|r| r.method == Method::Post && r.url.contains("wiql"))
        .filter_map(|r| r.body.as_ref())
        .map(|b| String::from_utf8_lossy(b).into_owned())
        .collect();
    assert!(sent.contains("[System.AssignedTo] CONTAINS 'O''Brien'"), "{sent}");
    assert!(sent.contains("([System.Tags] CONTAINS 'FE' OR [System.Tags] CONTAINS 'urgent')"), "{sent}");
    assert!(!sent.contains("FE; urgent"), "semicolon tag value was not split: {sent}");
}

#[test]
fn local_filter_matches_or_within_categories_and_and_across_them() {
    let filter = xtstack_core::work_items::read_item_lists::TaskFilter {
        assignees: vec!["Huy Ly".into(), "Alex Demo".into()],
        tags: vec!["FE; urgent".into()],
        states: vec!["Active".into(), "Testing".into()],
        kinds: vec!["Task".into(), "Bug".into()],
        text: String::new(),
    };
    let item = work_item(1, "Bug", "Active", "Alex Demo", "FE; backend", "Graph");
    assert!(filter.matches(&item));
    assert!(filter.matches(&work_item(2, "Task", "Testing", "Huy Ly", "urgent", "Other")));
    assert!(!filter.matches(&work_item(3, "Bug", "Active", "Sam Sample", "FE", "Graph")));
    assert!(!filter.matches(&work_item(4, "Bug", "Active", "Alex Demo", "BE", "Graph")));
    assert!(!filter.matches(&work_item(5, "Bug", "New", "Alex Demo", "FE", "Graph")));
    assert!(!filter.matches(&work_item(6, "Story", "Active", "Alex Demo", "FE", "Graph")));

    let blank = xtstack_core::work_items::read_item_lists::TaskFilter {
        assignees: vec!["  ".into()],
        tags: vec![String::new()],
        states: vec![],
        kinds: vec![],
        text: "   ".into(),
    };
    assert!(blank.is_empty());
    assert!(blank.matches(&work_item(7, "Story", "New", "Sam Sample", "", "Anything")));
    assert!(!xtstack_core::work_items::read_item_lists::TaskFilter { text: "Graph".into(), ..Default::default() }.is_empty());
    assert!(!xtstack_core::work_items::read_item_lists::TaskFilter { tags: vec!["urgent".into()], ..Default::default() }.is_empty());
}
