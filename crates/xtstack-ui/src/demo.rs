pub mod chart_canvas_view;
pub mod chart_examples;
mod component_controls;
mod component_data;
mod component_surfaces;
pub mod components_state;
pub mod components_view;
pub(crate) mod demo_home;
pub(crate) mod demo_reads;
pub mod demo_services;
mod diagram_sources;
mod scene_steps;
pub mod scenes;

use std::collections::{BTreeMap, BTreeSet};

use xtstack_core::accounts::account_book::{Access, Book, Finding, Holder, Place, Reach};
use xtstack_core::accounts::account_desk::{Done, Order, Trouble};
use xtstack_core::accounts::check_access::Verdict;
use xtstack_core::connectors::provider::Provider;
use xtstack_core::data::read_dispatch::{Reply, Request};
use xtstack_core::dates::Day;
use xtstack_core::model::{
    Account, ChangedFile, Comment, FieldChange, HistoryEntry, Hours, ItemDetail, ItemLink, ItemSet, KindStates, LinkTarget, PrDetail,
    PrStatus, Project, PullRequest, QueryTree, SavedQuery, Side, Snapshot, Sprint, SprintPlan, Team, Thread, ThreadStatus, Vote, WorkItem,
};
use xtstack_core::query::wiql;
use xtstack_core::query::wiql::{Context, Query};

pub use crate::demo::demo_home::{home, now};
pub use crate::demo::demo_reads::{kind, person, read};

pub const ITEM_COUNT: usize = 10_000;
pub const FILE_COUNT: usize = 300;
pub const WORK_ACCOUNT: &str = "alex.demo@example.com";
pub const CODE_ACCOUNT: &str = "robin.demo@example.com";
pub const NEW_ACCOUNT: &str = "sam.demo@example.com";
pub const NEW_LOGIN: &str = "sam-demo";
pub const ORGS: [(&str, &str); 3] = [("north-demo", "Orchard"), ("river-demo", "Lantern"), ("summit-demo", "Compass")];
pub const ITERATION: &str = "Sprint 42";
const KINDS: [&str; 8] = ["User Story", "Task", "Task", "Bug", "Task", "User Story", "Feature", "Task"];
const STATES: [&str; 6] = ["New", "Active", "Active", "Resolved", "Closed", "Removed"];
const VERBS: [&str; 10] = ["Add", "Fix", "Show", "Move", "Rename", "Check", "Split", "Sort", "Export", "Cache"];

const THINGS: [&str; 12] = [
    "timetable filter",
    "room picker",
    "attendance summary",
    "report header",
    "message list",
    "absence form",
    "course card",
    "calendar export",
    "profile photo",
    "search index",
    "sign-in page",
    "week view",
];

const PLACES: [&str; 8] = [
    "on small screens",
    "for school admins",
    "in the staff area",
    "after a failed save",
    "when the list is empty",
    "for shared rooms",
    "in the weekly email",
    "before the term starts",
];

pub(crate) const PEOPLE: [&str; 6] = ["Alex Demo", "Robin Demo", "Sam Sample", "Kim Example", "Jo Placeholder", ""];
const FAMILIES: usize = 156;

pub fn today() -> Day {
    Day::from_iso("2026-12-25").unwrap_or_else(|| unreachable!())
}

struct Rng(u64);

impl Rng {
    pub(crate) fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        ((self.next() >> 16) % n as u64) as usize
    }

    fn pick<'a>(&mut self, list: &[&'a str]) -> &'a str {
        list[self.below(list.len())]
    }
}

fn stamp(minutes_ago: usize) -> String {
    let total = 25 * 24 * 60 + 9 * 60 - minutes_ago % (24 * 24 * 60);
    let (day, minute) = (total / (24 * 60) + 1, total % (24 * 60));
    format!("2026-12-{day:02}T{:02}:{:02}:00Z", minute / 60, minute % 60)
}

fn description(i: usize) -> String {
    match i % 4 {
        0 => "<p>DEMO text. Staff need this to plan the week.</p><table><tr><th>Role</th><th>Can edit</th></tr><tr><td>Admin</td><td>Yes</td></tr><tr><td>Teacher</td><td>Own rows only</td></tr></table><p>Keep the current order.</p>".into(),
        1 => "<p>DEMO text. The list loses its scroll position after a save.</p><p>Keep the position and the selected row.</p>".into(),
        2 => "<h3>Goal</h3><p>DEMO text. Show the <b>newest</b> entry first.</p><ul><li>Sort by date</li><li>Keep the filter</li></ul>".into(),
        _ => "<p>DEMO text. Use the shared date format.</p>".into(),
    }
}

fn criteria(i: usize) -> String {
    if i.is_multiple_of(3) {
        "<p>Given a saved filter</p><p>When I open the page</p><p>Then the filter is applied</p>".into()
    } else {
        "<p>Given an empty list</p><p>When the page loads</p><p>Then I see how to add an entry</p>".into()
    }
}

pub fn work_items() -> Vec<WorkItem> {
    let mut rng = Rng(0x2545_F491_4F6C_DD1D);
    (0..ITEM_COUNT)
        .map(|i| {
            let (org, project) = ORGS[i % ORGS.len()];
            let kind = family_kind(i, rng.pick(&KINDS));
            let state = rng.pick(&STATES);
            let title = format!("{} {} {}", rng.pick(&VERBS), rng.pick(&THINGS), rng.pick(&PLACES));
            let sprint = if rng.below(3) == 0 { ITERATION.to_owned() } else { format!("Sprint {}", 36 + rng.below(6)) };
            let planned = rng.below(4) != 0;
            let sprint = if i / ORGS.len() < FAMILIES {
                [ITERATION, ITERATION, "Sprint 41", "Sprint 43"][root(i / ORGS.len()) % 4].to_owned()
            } else {
                sprint
            };
            let hours = |n: usize| Hours::new(n as f64);
            WorkItem {
                org: org.into(),
                project: project.into(),
                account: WORK_ACCOUNT.into(),
                id: 1000 + (i / ORGS.len()) as u32,
                rev: 1 + rng.below(12) as u32,
                kind: kind.into(),
                title,
                state: state.into(),
                assigned_to: rng.pick(&PEOPLE).into(),
                iteration: format!("{project}\\{sprint}"),
                area: format!("{project}\\{}", ["Web", "Api", "Agent"][i % 7 % 3]),
                tags: ["FE", "BE", "", "FE; urgent"][i % 11 % 4].into(),
                priority: Some(1 + (i % 13 % 4) as u32),
                created: "2026-11-28T08:30:00Z".into(),
                changed: stamp(i * 3),
                description_html: description(i),
                acceptance_html: criteria(i),
                remaining_work: planned.then(|| rng.below(16)).and_then(hours),
                original_estimate: planned.then(|| 4 + rng.below(16)).and_then(hours),
                start_date: planned.then(|| "2026-12-14".into()),
                finish_date: planned
                    .then(|| ["2026-12-31", "2026-12-24", "2026-12-29", "2026-12-25", "2026-12-30"][i / ORGS.len() % 5].into()),
            }
        })
        .collect()
}

fn position(item: &WorkItem) -> usize {
    let org = ORGS.iter().position(|(org, _)| *org == item.org).unwrap_or(0);
    (item.id as usize).saturating_sub(1000) * ORGS.len() + org
}

fn child_positions(i: usize) -> Vec<usize> {
    let (n, org) = (i / ORGS.len(), i % ORGS.len());
    let wanted = (1000 + n) % 5;
    (1..=wanted).map(|c| (5 * n + c) * ORGS.len() + org).filter(|&c| c < ITEM_COUNT).collect()
}

fn parent_position(i: usize) -> Option<usize> {
    let (n, org) = (i / ORGS.len(), i % ORGS.len());
    let up = n.checked_sub(1)? / 5 * ORGS.len() + org;
    child_positions(up).contains(&i).then_some(up)
}

fn family_kind(i: usize, kind: &'static str) -> &'static str {
    match (parent_position(i), child_positions(i).is_empty(), kind) {
        (None, false, "Task") if i.is_multiple_of(2) => "User Story",
        (Some(_), _, "User Story" | "Feature") => "Task",
        _ => kind,
    }
}

pub fn child_count(item: &WorkItem) -> usize {
    if demo_services::is_here(&item.org) {
        return 0;
    }
    child_positions(position(item)).len()
}

pub fn item_detail(items: &[WorkItem], item: &WorkItem) -> ItemDetail {
    if demo_services::is_here(&item.org) {
        return demo_services::item_detail(item);
    }
    let i = position(item);
    let n = i / ORGS.len();
    let comment = |author: &str, body: &str, when: &str| Comment { author: author.into(), body: body.into(), when: when.into() };
    let mut comments = vec![
        comment(
            "Kim Example",
            "<p>DEMO comment. I checked this with the school admins. They want the <b>newest</b> entry first.</p>",
            "2026-12-23T14:20:00Z",
        ),
        comment(
            "Sam Sample",
            "<p>DEMO comment. Three steps are left:</p><ul><li>Update the filter</li><li>Test on a phone</li><li>Tell support</li></ul>",
            "2026-12-22T09:05:00Z",
        ),
        comment("Jo Placeholder", "<p>DEMO comment. Can this go into the current sprint?</p>", "2026-12-21T16:48:00Z"),
    ];
    comments.truncate(n % 4);
    let related =
        items.get(i + ORGS.len() * 7).map(|other| ItemLink { relation: "Related".into(), target: LinkTarget::Item(other.reference()) });
    let pr = 500 + (i % ORGS.len() + ORGS.len() * (n % 21)) as u32;
    let text = |t: &str| t.to_owned();
    let links = related
        .into_iter()
        .chain([
            ItemLink {
                relation: text("Pull Request"),
                target: LinkTarget::PullRequest { project: item.project.clone(), repo: text("web-demo"), id: pr },
            },
            ItemLink {
                relation: text("Fixed in Commit"),
                target: LinkTarget::Commit {
                    project: item.project.clone(),
                    repo: text("web-demo"),
                    sha: format!("{:08x}{:032x}", 0x00de_0000 + i, i),
                },
            },
            ItemLink { relation: text("Hyperlink"), target: LinkTarget::Address(text("https://example.com/demo/spec")) },
        ])
        .collect();
    let entry = |author: &str, when: &str, changes: &[(&str, &str, &str)]| HistoryEntry {
        author: author.into(),
        when: when.into(),
        changes: changes.iter().map(|(field, old, new)| FieldChange { field: text(field), old: text(old), new: text(new) }).collect(),
    };
    let created = [("State", "New", item.state.as_str()), ("Description", "", "")];
    let history = vec![
        entry("Alex Demo", &item.changed, if item.state == "New" { &created[1..] } else { &created }),
        entry("Sam Sample", "2026-12-01T10:15:00Z", &[("Assignee", "", &item.assigned_to), ("Sprint", &item.project, &item.iteration)]),
        entry("Kim Example", "2026-11-28T08:30:00Z", &[("State", "", "New"), ("Links", "", "1 added")]),
    ];
    ItemDetail {
        item: item.clone(),
        parent: parent_position(i).and_then(|p| items.get(p)).map(WorkItem::reference),
        children: child_positions(i).into_iter().filter_map(|c| items.get(c)).map(WorkItem::reference).collect(),
        links,
        comments,
        history,
        errors: Vec::new(),
    }
}

/// The invented commit pattern for a demo pull request: one author has three of its five commits.
pub fn demo_contributor(id: u32, author: &str) -> String {
    match id % 4 {
        0 => author.to_owned(),
        1 => "Robin Demo".into(),
        2 => "Kim Example".into(),
        _ => "Sam Sample".into(),
    }
}

pub fn pull_requests() -> Vec<PullRequest> {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let votes =
        [Some(Vote::NoVote), Some(Vote::Waiting), None, Some(Vote::Approved), Some(Vote::NoVote), Some(Vote::ApprovedWithSuggestions)];
    let mut all: Vec<PullRequest> = (0..63)
        .map(|i| {
            let (org, project) = ORGS[i % ORGS.len()];
            let author = if i % 4 == 3 { "Robin Demo" } else { ["Sam Sample", "Kim Example", "Jo Placeholder"][rng.below(3)] };
            let title = format!("{} {} {}", rng.pick(&VERBS), rng.pick(&THINGS), rng.pick(&PLACES));
            let branch = title.to_lowercase().replace(' ', "-");
            let created = stamp(i * 190);
            let updated = stamp((i * 190).saturating_sub([30, 280, 900, 1500, 2100, 3100, 5000][i % 7]));
            let id = 500 + i as u32;
            PullRequest {
                org: org.into(),
                project: project.into(),
                repo: ["web-demo", "api-demo", "agent-demo"][rng.below(3)].into(),
                account: CODE_ACCOUNT.into(),
                id,
                title,
                author: author.into(),
                source_branch: format!("feature/{branch}"),
                target_branch: "develop".into(),
                created,
                updated,
                status: PrStatus::Active,
                draft: i % 11 == 5,
                auto_complete: i % 13 == 7 && i % 11 != 5,
                my_vote: if author == "Robin Demo" { None } else { votes[i % votes.len()] },
                required: i % 3 == 0,
                conflicts: i % 9 == 4,
                open_threads: (i % 5) as u32,
                threads_loaded: true,
                main_contributor: demo_contributor(id, author),
                main_contributor_commits: 3,
                contributors_loaded: true,
            }
        })
        .collect();
    let mut done = Rng(0xD1B5_4A32_9C7E_2F01);
    all.extend((0..14).map(|i| {
        let (org, project) = ORGS[i % ORGS.len()];
        let author = if i % 3 == 0 { "Robin Demo" } else { ["Sam Sample", "Kim Example", "Jo Placeholder"][done.below(3)] };
        let title = format!("{} {} {}", done.pick(&VERBS), done.pick(&THINGS), done.pick(&PLACES));
        let branch = title.to_lowercase().replace(' ', "-");
        let created = stamp((63 + i) * 190);
        let updated = stamp(((63 + i) * 190).saturating_sub(1200 + i * 240));
        let id = 600 + i as u32;
        PullRequest {
            org: org.into(),
            project: project.into(),
            repo: ["web-demo", "api-demo", "agent-demo"][done.below(3)].into(),
            account: CODE_ACCOUNT.into(),
            id,
            title,
            author: author.into(),
            source_branch: format!("feature/{branch}"),
            target_branch: "develop".into(),
            created,
            updated,
            status: PrStatus::Completed,
            draft: false,
            auto_complete: false,
            my_vote: if author == "Robin Demo" { None } else { Some(Vote::Approved) },
            required: false,
            conflicts: false,
            open_threads: done.below(3) as u32,
            threads_loaded: true,
            main_contributor: demo_contributor(id, author),
            main_contributor_commits: 3,
            contributors_loaded: true,
        }
    }));
    all
}

pub fn write_log() -> Vec<xtstack_core::storage::write_log::WriteLog> {
    let line = |at: &str, who: &str, target: &str, what: &str, result: &str| xtstack_core::storage::write_log::WriteLog {
        at: at.into(),
        who: format!("{who} on north-demo"),
        target: target.into(),
        what: what.into(),
        result: result.into(),
    };
    vec![
        line("2026-12-25T08:52", WORK_ACCOUNT, "item 1041", "System.State, Microsoft.VSTS.Scheduling.RemainingWork", "done, revision 7"),
        line("2026-12-25T08:31", CODE_ACCOUNT, "pull request 512", "2 comments, vote true", "done"),
        line("2026-12-24T17:04", WORK_ACCOUNT, "item 1033", "comment", "not sure: Network"),
    ]
}

pub fn snapshot() -> Snapshot {
    Snapshot {
        accounts: vec![
            Account { sign_in_name: WORK_ACCOUNT.into(), display_name: "Alex Demo".into() },
            Account { sign_in_name: CODE_ACCOUNT.into(), display_name: "Robin Demo".into() },
        ],
        projects: ORGS
            .iter()
            .flat_map(|(org, project)| {
                [WORK_ACCOUNT, CODE_ACCOUNT].map(|account| Project {
                    org: (*org).into(),
                    project: (*project).into(),
                    account: account.into(),
                })
            })
            .collect(),
        work_items: work_items(),
        pull_requests: pull_requests(),
        errors: Vec::new(),
        faults: Vec::new(),
    }
}

fn source(ext: &str, name: &str, i: usize, lines: usize, new: bool) -> String {
    let mut out = String::new();
    let changed = |n: usize| new && (n % 23 == 6 || n % 41 == 17);
    match ext {
        "ts" | "tsx" => {
            out.push_str("import { list } from '../shared/list'\n\n");
            for n in 0..lines {
                let limit = if changed(n) { "limit: 50, sort: 'date'" } else { "limit: 20" };
                out.push_str(&format!("export const {name}{n} = list({{ page: {n}, {limit} }})\n"));
                if changed(n) && n % 2 == 0 {
                    out.push_str(&format!("export const {name}{n}Label = 'Demo {i}'\n"));
                }
            }
        }
        "cs" => {
            out.push_str("namespace Demo.Api;\n\npublic static class Rules\n{\n");
            for n in 0..lines {
                let body = if changed(n) { format!("value > {n} && value < {}", n + 100) } else { format!("value > {n}") };
                out.push_str(&format!("    public static bool Check{n}(int value) => {body};\n"));
            }
            out.push_str("}\n");
        }
        "py" => {
            for n in 0..lines {
                let body = if changed(n) { "rows[:50]" } else { "rows[:20]" };
                out.push_str(&format!("def {name}_{n}(rows):\n    return {body}\n\n"));
            }
        }
        _ => {
            for n in 0..lines {
                let word = if changed(n) { "updated" } else { "sample" };
                out.push_str(&format!("Demo line {n} with {word} text.\n"));
            }
        }
    }
    out
}

pub fn files() -> Vec<ChangedFile> {
    let areas = ["src/calendar", "src/reports", "src/shared/list", "api/Rules", "api/Tests", "agent/tools", "docs", "src/messages"];
    (0..FILE_COUNT)
        .map(|i| {
            let area = areas[i % areas.len()];
            let ext = match area {
                a if a.starts_with("api") => "cs",
                a if a.starts_with("agent") => "py",
                "docs" => "md",
                _ if i % 3 == 0 => "tsx",
                _ => "ts",
            };
            let group = i / 40;
            let path = format!("{area}/part{group}/demo_{i:03}.{ext}");
            let lines = 30 + (i * 7) % 70;
            let old_text = if i % 17 == 3 { String::new() } else { source(ext, "demo", i, lines, false) };
            let new_text = if i % 29 == 8 { String::new() } else { source(ext, "demo", i, lines, true) };
            ChangedFile { path, old_text, new_text }
        })
        .collect()
}

pub fn detail(pr: &PullRequest) -> PrDetail {
    let files = files();
    let mut order: Vec<&ChangedFile> = files.iter().collect();
    order.sort_by(|a, b| a.path.cmp(&b.path));
    let comment = |author: &str, body: &str, when: &str| Comment { author: author.into(), body: body.into(), when: when.into() };
    let at = |n: usize| Some(order[n].path.clone());
    let threads = vec![
        Thread {
            id: 1,
            path: at(1),
            side: Side::New,
            line: Some(20),
            status: ThreadStatus::Active,
            comments: vec![
                comment("Sam Sample", "DEMO comment. Can this limit come from the shared settings?", "2026-12-23T09:10:00Z"),
                comment("Kim Example", "DEMO reply. Yes, I will move it.", "2026-12-23T10:02:00Z"),
            ],
        },
        Thread {
            id: 2,
            path: at(2),
            side: Side::New,
            line: Some(20),
            status: ThreadStatus::Fixed,
            comments: vec![comment("Jo Placeholder", "DEMO comment. Name the upper limit.", "2026-12-22T15:40:00Z")],
        },
        Thread {
            id: 3,
            path: at(40),
            side: Side::New,
            line: Some(11),
            status: ThreadStatus::Active,
            comments: vec![comment("Sam Sample", "DEMO comment. Add a test for the empty list.", "2026-12-24T08:05:00Z")],
        },
        Thread {
            id: 4,
            path: None,
            side: Side::New,
            line: None,
            status: ThreadStatus::Pending,
            comments: vec![comment("Kim Example", "DEMO comment on the whole pull request.", "2026-12-24T11:30:00Z")],
        },
    ];
    PrDetail { pr: pr.clone(), files, threads, errors: Vec::new(), from: 0, seen: 3 }
}

fn root(n: usize) -> usize {
    match parent_position(n * ORGS.len()) {
        Some(up) => root(up / ORGS.len()),
        None => n,
    }
}

fn sprints(project: &str) -> Vec<Sprint> {
    let dates = [
        ("Sprint 40", "2026-11-16", "2026-11-27"),
        ("Sprint 41", "2026-11-30", "2026-12-11"),
        (ITERATION, "2026-12-14", "2027-01-01"),
        ("Sprint 43", "2027-01-04", "2027-01-15"),
    ];
    dates
        .iter()
        .map(|(name, start, finish)| Sprint {
            id: name.to_lowercase().replace(' ', "-"),
            name: (*name).into(),
            path: format!("{project}\\{name}"),
            start: Some(format!("{start}T00:00:00Z")),
            finish: Some(format!("{finish}T00:00:00Z")),
        })
        .collect()
}

fn teams(project: &str) -> Vec<Team> {
    let mut out = vec![Team { id: "1".into(), name: format!("{project} Team") }];
    if project == "Orchard" {
        out.push(Team { id: "2".into(), name: "Reports Team".into() });
    }
    out
}

fn kinds() -> Vec<KindStates> {
    let states = |list: &[(&str, &str)]| list.iter().map(|(n, c)| ((*n).to_owned(), (*c).to_owned())).collect::<Vec<_>>();
    let long = [("New", "Proposed"), ("Active", "InProgress"), ("Resolved", "Resolved"), ("Closed", "Completed"), ("Removed", "Removed")];
    let short = [("New", "Proposed"), ("Active", "InProgress"), ("Closed", "Completed"), ("Removed", "Removed")];
    ["User Story", "Bug", "Feature", "Epic", "Task"]
        .iter()
        .map(|kind| KindStates { kind: (*kind).into(), states: states(if *kind == "Task" { &short } else { &long }) })
        .collect()
}

fn saved_queries() -> Vec<SavedQuery> {
    let query =
        |id: &str, name: &str, wiql: &str| SavedQuery { id: id.into(), name: name.into(), wiql: wiql.into(), ..SavedQuery::default() };
    let folder = |id: &str, name: &str, children: Vec<SavedQuery>| SavedQuery {
        id: id.into(),
        name: name.into(),
        folder: true,
        children,
        ..SavedQuery::default()
    };
    let columns = "[System.Id], [System.WorkItemType], [System.Title], [System.State], [System.AssignedTo]";
    vec![
        folder(
            "my",
            "My Queries",
            vec![
                query(
                    "open-tasks",
                    "My open tasks",
                    &format!(
                        "SELECT {columns}, [Microsoft.VSTS.Scheduling.RemainingWork]\nFROM workitems\nWHERE [System.TeamProject] = @Project\n    AND [System.WorkItemType] = 'Task'\n    AND [System.AssignedTo] = @Me\n    AND [System.State] IN ('New', 'Active')\nORDER BY [System.ChangedDate] DESC"
                    ),
                ),
                query(
                    "week",
                    "Changed this week",
                    &format!(
                        "SELECT {columns}, [System.ChangedDate]\nFROM workitems\nWHERE [System.TeamProject] = @Project\n    AND [System.ChangedDate] >= @Today - 7\nORDER BY [System.ChangedDate] DESC"
                    ),
                ),
            ],
        ),
        folder(
            "shared",
            "Shared Queries",
            vec![
                folder(
                    "sprint",
                    "Current sprint",
                    vec![
                        query(
                            "stories",
                            "Stories with tasks",
                            &format!(
                                "SELECT {columns}, [Microsoft.VSTS.Scheduling.RemainingWork]\nFROM workitemLinks\nWHERE ([Source].[System.TeamProject] = @Project\n    AND [Source].[System.WorkItemType] = 'User Story'\n    AND [Source].[System.IterationPath] UNDER @CurrentIteration)\n    AND ([System.Links.LinkType] = 'System.LinkTypes.Hierarchy-Forward')\n    AND ([Target].[System.WorkItemType] <> '')\nORDER BY [Source].[System.Id]\nMODE (Recursive)"
                            ),
                        ),
                        query(
                            "urgent",
                            "Urgent or first priority",
                            &format!(
                                "SELECT {columns}, [System.Tags], [Microsoft.VSTS.Common.Priority]\nFROM workitems\nWHERE [System.IterationPath] = @CurrentIteration\n    AND ([System.Tags] CONTAINS 'urgent'\n    OR [Microsoft.VSTS.Common.Priority] = 1)\nORDER BY [Microsoft.VSTS.Common.Priority]"
                            ),
                        ),
                    ],
                ),
                query(
                    "reopened",
                    "Reopened bugs",
                    &format!(
                        "SELECT {columns}\nFROM workitems\nWHERE [System.WorkItemType] = 'Bug'\n    AND [System.State] = 'Active'\n    AND [System.State] EVER 'Closed'"
                    ),
                ),
            ],
        ),
    ]
}

fn family(items: &[WorkItem], place: &Project, wanted: impl Fn(usize) -> bool) -> ItemSet {
    let org = ORGS.iter().position(|(o, _)| *o == place.org).unwrap_or(0);
    let mut set = ItemSet { reader: WORK_ACCOUNT.into(), ..ItemSet::default() };
    for n in (0..FAMILIES).filter(|&n| wanted(n)) {
        let Some(item) = items.get(n * ORGS.len() + org) else { continue };
        set.rows.push((item.id, parent_position(n * ORGS.len() + org).map(|p| 1000 + (p / ORGS.len()) as u32)));
        set.items.push(item.clone());
    }
    set
}

fn run(items: &[WorkItem], place: &Project, today: Day, text: &str) -> Result<ItemSet, String> {
    let query = Query::parse(text).map_err(|reason| format!("DEMO: this query runs only in Azure DevOps. {reason}"))?;
    let current = sprints(&place.project).into_iter().find(|s| s.name == ITERATION).map(|s| s.path).unwrap_or_default();
    let about = Context { me: vec!["Alex Demo".into(), WORK_ACCOUNT.into()], project: place.project.clone(), iteration: current, today };
    let here: Vec<usize> = (0..items.len()).filter(|&i| items[i].org == place.org && items[i].project == place.project).collect();
    let mut found = Vec::new();
    for &i in &here {
        if wiql::matches(&query, &items[i], &about)? {
            found.push(i);
        }
    }
    found.sort_by(|&a, &b| {
        query.order.iter().fold(std::cmp::Ordering::Equal, |order, (column, down)| {
            order.then_with(|| {
                let next = wiql::compare(&items[a], &items[b], column);
                if *down { next.reverse() } else { next }
            })
        })
    });
    let id = |i: usize| items[i].id;
    let mut rows = BTreeMap::new();
    let mut order = Vec::new();
    if query.tree {
        let tops: BTreeSet<usize> = found.iter().copied().collect();
        let mut left: Vec<usize> = found.iter().rev().copied().collect();
        while let Some(i) = left.pop() {
            if rows.contains_key(&i) {
                continue;
            }
            let up = parent_position(i).filter(|p| rows.contains_key(p) || tops.contains(p));
            rows.insert(i, up.map(id));
            order.push(i);
            left.extend(child_positions(i).into_iter().rev());
        }
    } else {
        order = found;
    }
    let cut = order.len() > 1000;
    order.truncate(1000);
    Ok(ItemSet {
        rows: order.iter().map(|&i| (id(i), rows.get(&i).copied().flatten())).collect(),
        items: order.iter().map(|&i| items[i].clone()).collect(),
        reader: WORK_ACCOUNT.into(),
        notes: if cut { vec!["showing only the first 1000 results".into()] } else { Vec::new() },
    })
}

pub fn answer(items: &[WorkItem], today: Day, request: &Request) -> Result<Reply, String> {
    if let Some(reply) = demo_services::answer(items, request) {
        return Ok(reply);
    }
    match request {
        Request::Sprints { place, team } => {
            let teams = teams(&place.project);
            Ok(Reply::Sprints(SprintPlan {
                team: team.clone().or_else(|| teams.first().map(|t| t.name.clone())),
                teams,
                sprints: sprints(&place.project),
                kinds: kinds(),
                reader: WORK_ACCOUNT.into(),
                notes: Vec::new(),
            }))
        }
        Request::SprintItems { place, team, sprint } => {
            let reports = team.as_deref() == Some("Reports Team");
            let org = ORGS.iter().position(|(o, _)| *o == place.org).unwrap_or(0);
            let split = teams(&place.project).len() > 1;
            Ok(Reply::Items(family(items, place, |n| {
                items.get(n * ORGS.len() + org).is_some_and(|i| i.iteration == sprint.path) && (!split || (root(n) % 8 > 3) == reports)
            })))
        }
        Request::Queries { place: _ } => {
            Ok(Reply::Queries(QueryTree { roots: saved_queries(), reader: WORK_ACCOUNT.into(), notes: Vec::new() }))
        }
        Request::Run { place, text, .. } => run(items, place, today, text).map(Reply::Items),
        Request::FilterTasks { places, filter } => {
            let items: Vec<WorkItem> = items
                .iter()
                .filter(|item| {
                    places.is_empty()
                        || places.iter().any(|p| p.org.eq_ignore_ascii_case(&item.org) && p.project.eq_ignore_ascii_case(&item.project))
                })
                .filter(|item| filter.matches(item))
                .cloned()
                .collect();
            let rows = items.iter().map(|item| (item.id, None)).collect();
            Ok(Reply::Items(ItemSet { rows, items, reader: WORK_ACCOUNT.into(), notes: Vec::new() }))
        }
    }
}

fn access(org: &str, project: &str, account: &str) -> Access {
    let denied = "HTTP 401. The PAT signs in, so it probably has no scope Code (read). Edit the PAT on the token page, add the scope, then check again.";
    let work_only = account == WORK_ACCOUNT && org == ORGS[0].0;
    let code = if work_only { Finding { reach: Reach::NoAccess, note: denied.into() } } else { Finding::reads() };
    Access { project: project.into(), work: Finding::reads(), code, build: Finding::reads() }
}

pub fn book() -> Book {
    let mut book = Book::default();
    let time = xtstack_core::dates::local(&xtstack_core::dates::iso(now()))
        .map_or_else(|| "09:00".to_owned(), |t| format!("{:02}:{:02}", t.hour, t.minute));
    for (i, (org, project)) in ORGS.into_iter().enumerate() {
        for (account, name) in [(WORK_ACCOUNT, "Alex Demo"), (CODE_ACCOUNT, "Robin Demo")] {
            let holder = Holder {
                org: org.into(),
                account: account.into(),
                display_name: name.into(),
                expires: Some(today().plus(60 + 30 * i as i64).to_string()),
                enabled: true,
                checked: format!("{}T{time}", today()),
                listing: Finding::reads(),
                access: vec![access(org, project, account)],
            };
            book.put(holder, Vec::new());
        }
        let place = Place {
            org: org.into(),
            project: project.into(),
            work: Some(WORK_ACCOUNT.into()),
            code: Some(CODE_ACCOUNT.into()),
            confirmed: true,
        };
        book.route(place);
    }
    book
}

pub fn verdict(org: &str, projects: &[String], account: &str) -> Verdict {
    if Provider::of(org) != Provider::AzureDevOps {
        return place_verdict(org, account);
    }
    let mut listed: Vec<String> = ORGS.iter().filter(|o| o.0.eq_ignore_ascii_case(org)).map(|o| o.1.to_owned()).collect();
    listed.extend(["Harbour".to_owned(), "Meadow".to_owned()]);
    let mut access: Vec<Access> = projects.iter().map(|p| access(org, p, account)).collect();
    if access.is_empty() {
        access.push(Access { build: Finding::reads(), ..self::access(org, "", account) });
    }
    let display_name = if account == WORK_ACCOUNT {
        "Alex Demo"
    } else if account == CODE_ACCOUNT {
        "Robin Demo"
    } else {
        "Sam Demo"
    };
    Verdict {
        id: String::new(),
        org: org.into(),
        account: account.into(),
        display_name: display_name.into(),
        listing: Finding::reads(),
        projects: listed,
        access,
    }
}

/// Elsewhere than in Azure DevOps one address is one project.
fn place_verdict(org: &str, account: &str) -> Verdict {
    let project = org.rsplit('/').next().unwrap_or_default().to_owned();
    let read = Finding::reads;
    Verdict {
        org: org.into(),
        account: if account == NEW_ACCOUNT && Provider::of(org) != Provider::Jira { NEW_LOGIN.into() } else { account.into() },
        display_name: "Sam Demo".into(),
        listing: read(),
        projects: vec![project.clone()],
        access: vec![Access { project, work: read(), code: read(), build: read() }],
        ..Verdict::default()
    }
}

pub fn accounts(book: &Book, order: Order, now: &str) -> Result<Done, Trouble> {
    let mut book = book.clone();
    match order {
        Order::Verify { org, projects, expect, .. } => {
            return Ok(Done::Verdict(verdict(&org, &projects, expect.as_deref().unwrap_or(NEW_ACCOUNT))));
        }
        Order::Load | Order::Import => {}
        Order::Save { holder, places, .. } => book.put(holder, places),
        Order::Check { org, account } => {
            let projects = book.holder(&org, &account).map(Holder::projects).unwrap_or_default();
            book.recheck(&org, &account, verdict(&org, &projects, &account), now);
        }
        Order::Enable { org, account, on } => book.enable(&org, &account, on),
        Order::Route(place) => book.route(place),
        Order::Remove { org, account } => book.remove(&org, &account),
        Order::DropProject { org, project } => book.drop_project(&org, &project),
    }
    Ok(Done::Book { book, notes: Vec::new(), can_import: false })
}

pub fn next_states(kind: &str, state: &str) -> &'static [&'static str] {
    match (kind, state) {
        (_, "New") => &["New", "Active", "Removed"],
        ("Task", "Active") => &["Active", "New", "Closed", "Removed"],
        (_, "Active") => &["Active", "New", "Resolved", "Removed"],
        (_, "Resolved") => &["Resolved", "Active", "Closed"],
        (_, "Closed") => &["Closed", "Active"],
        _ => &["Removed", "New"],
    }
}
