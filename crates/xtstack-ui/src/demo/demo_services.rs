//! Invented projects on GitHub, GitLab and Jira, for the tabs.

use xtstack_core::accounts::account_book::{Finding, Holder, Place};
use xtstack_core::connectors::provider::Provider;
use xtstack_core::data::read_dispatch::{Reply, Request};
use xtstack_core::data::write_edits::field;
use xtstack_core::model::{Comment, FieldRule, ItemDetail, ItemSet, KindInfo, PrStatus, Project, PullRequest, Vote, WorkItem};

use crate::app::App;
use crate::demo::{ITERATION, WORK_ACCOUNT, access, demo_contributor, snapshot, stamp, today};

/// `org` and project, in the form that each service has.
pub const HARBOUR: (&str, &str) = ("github:birch-demo/harbour", "harbour");
pub const SIGNAL: (&str, &str) = ("gitlab:gitlab.com/cedar-demo/signal", "signal");
pub const WEB: (&str, &str) = ("jira:maple-demo.atlassian.net/WEB", "WEB");
/// More repositories, to fill the strip.
const MORE: [&str; 8] = ["anchor", "beacon", "compass-rose", "dock-planner", "ferry", "lighthouse", "mooring-calendar", "tide"];

const TITLES: [&str; 12] = [
    "Show the berth number on the arrival card",
    "Keep the filter after a reload",
    "The export stops at 1000 rows",
    "Add a dark theme for the wall display",
    "Read the tide table one time each day",
    "Sort the crew list by shift",
    "The map jumps when a ship leaves",
    "Send one message for each delay",
    "Split the settings page",
    "Show who changed the plan",
    "Use the local time in the report",
    "Retry a failed upload",
];

pub fn id_of((org, project): (&str, &str)) -> String {
    format!("{org}/{project}")
}

fn items((org, project): (&str, &str)) -> Vec<WorkItem> {
    let jira = Provider::of(org) == Provider::Jira;
    (0..TITLES.len())
        .map(|i| WorkItem {
            org: org.into(),
            project: project.into(),
            account: WORK_ACCOUNT.into(),
            id: 118 + 3 * i as u32,
            rev: 1,
            kind: if jira { ["Story", "Bug", "Task"][i % 3] } else { "Issue" }.into(),
            title: TITLES[(i * 5 + org.len()) % TITLES.len()].into(),
            state: if jira { ["To Do", "In Progress", "In Progress", "Done"][i % 4] } else { ["Open", "Open", "Open", "Closed"][i % 4] }
                .into(),
            assigned_to: ["Alex Demo", "Robin Demo", "Alex Demo", "Kim Example"][i % 4].into(),
            iteration: format!("{project}\\{}", if i % 3 == 2 { "Sprint 43" } else { ITERATION }),
            area: String::new(),
            tags: ["bug", "", "good first issue", "ui; urgent"][i % 4].into(),
            priority: None,
            created: "2026-12-01T08:30:00Z".into(),
            changed: stamp(40 + i * 320),
            description_html: "<p>DEMO text. The harbour office needs this before the spring season.</p>".into(),
            acceptance_html: String::new(),
            remaining_work: None,
            original_estimate: None,
            start_date: None,
            finish_date: None,
        })
        .collect()
}

fn pulls((org, project): (&str, &str)) -> Vec<PullRequest> {
    (0..5)
        .map(|i| {
            let author = ["Kim Example", "Robin Demo", "Sam Sample", "Jo Placeholder", "Kim Example"][i];
            let title = TITLES[(i * 7 + org.len()) % TITLES.len()];
            let id = 204 + 6 * i as u32;
            PullRequest {
                org: org.into(),
                project: project.into(),
                repo: project.into(),
                account: WORK_ACCOUNT.into(),
                id,
                title: title.into(),
                author: author.into(),
                source_branch: title.to_lowercase().replace(' ', "-"),
                target_branch: "main".into(),
                created: stamp(900 + i * 800),
                updated: stamp(60 + i * 500),
                status: PrStatus::Active,
                draft: i == 3,
                auto_complete: false,
                my_vote: match i {
                    1 => None,
                    4 => Some(Vote::Approved),
                    _ => Some(Vote::NoVote),
                },
                required: false,
                conflicts: false,
                open_threads: i as u32 % 3,
                threads_loaded: true,
                main_contributor: demo_contributor(id, author),
                main_contributor_commits: 3,
                contributors_loaded: true,
            }
        })
        .collect()
}

/// Adds the projects of the other services to the demo. `many` adds more repositories.
pub fn add(s: &mut App, many: bool) {
    let mut shot = snapshot();
    let place = |org: &str, project: &str| Project { org: org.into(), project: project.into(), account: WORK_ACCOUNT.into() };
    for spot in [HARBOUR, SIGNAL, WEB] {
        shot.projects.push(place(spot.0, spot.1));
        shot.work_items.extend(items(spot));
        if Provider::of(spot.0).abilities().code {
            shot.pull_requests.extend(pulls(spot));
        }
        let holder = Holder {
            org: spot.0.into(),
            account: WORK_ACCOUNT.into(),
            display_name: "Alex Demo".into(),
            expires: Some(today().plus(90).to_string()),
            enabled: true,
            checked: format!("{}T09:00", today()),
            listing: Finding::reads(),
            access: vec![access(spot.0, spot.1, WORK_ACCOUNT)],
        };
        s.keyring.book.put(holder, Vec::new());
        s.keyring.book.route(Place {
            org: spot.0.into(),
            project: spot.1.into(),
            work: Some(WORK_ACCOUNT.into()),
            code: Some(WORK_ACCOUNT.into()),
            confirmed: true,
        });
    }
    if many {
        shot.projects.extend(MORE.map(|name| place(&format!("github:birch-demo/{name}"), name)));
    }
    s.receive(shot);
}

/// The IDs of the repositories that `many` adds.
pub fn more() -> impl Iterator<Item = String> {
    MORE.iter().map(|name| format!("github:birch-demo/{name}/{name}"))
}

pub(crate) fn is_here(org: &str) -> bool {
    Provider::of(org) != Provider::AzureDevOps
}

/// The items of a sprint. The other requests have the same answer for each service.
pub(crate) fn answer(items: &[WorkItem], request: &Request) -> Option<Reply> {
    let Request::SprintItems { place, sprint, .. } = request else { return None };
    is_here(&place.org).then(|| {
        let items: Vec<WorkItem> = items.iter().filter(|i| i.org == place.org && i.iteration == sprint.path).cloned().collect();
        Reply::Items(ItemSet {
            rows: items.iter().map(|i| (i.id, None)).collect(),
            items,
            reader: WORK_ACCOUNT.into(),
            ..ItemSet::default()
        })
    })
}

pub(crate) fn item_detail(item: &WorkItem) -> ItemDetail {
    ItemDetail {
        item: item.clone(),
        parent: None,
        children: Vec::new(),
        links: Vec::new(),
        comments: vec![Comment {
            author: "Kim Example".into(),
            body: "<p>DEMO comment. The office asked for this two times.</p>".into(),
            when: "2026-12-23T14:20:00Z".into(),
        }],
        history: Vec::new(),
        errors: Vec::new(),
    }
}

fn states(org: &str) -> &'static [(&'static str, &'static str)] {
    if Provider::of(org) == Provider::Jira {
        &[("To Do", "Proposed"), ("In Progress", "InProgress"), ("Done", "Completed")]
    } else {
        &[("Open", "Proposed"), ("Closed", "Completed")]
    }
}

pub(crate) fn kinds(org: &str) -> Vec<KindInfo> {
    let names: &[&str] = if Provider::of(org) == Provider::Jira { &["Story", "Bug", "Task"] } else { &["Issue"] };
    names.iter().map(|name| kind(org, name)).collect()
}

/// Each state can follow each other state, and only the title is required.
pub(crate) fn kind(org: &str, name: &str) -> KindInfo {
    let states = states(org);
    let after = |from: &str| states.iter().map(|s| s.0.to_owned()).filter(|s| s != from).collect();
    let moves = states.iter().map(|s| (s.0.to_owned(), after(s.0))).chain([(String::new(), vec![states[0].0.to_owned()])]).collect();
    let rule = |field: &str, label: &str| FieldRule {
        field: field.into(),
        name: label.into(),
        required: true,
        allowed: Vec::new(),
        default: None,
        help: String::new(),
    };
    KindInfo {
        name: name.into(),
        states: states.iter().map(|(n, c)| ((*n).to_owned(), (*c).to_owned())).collect(),
        moves,
        fields: vec![rule(field::TITLE, "Title"), rule(field::STATE, "State")],
    }
}
