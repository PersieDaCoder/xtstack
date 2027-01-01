use std::collections::BTreeMap;

use xtstack_core::data::read_dispatch::{Data, Read};
use xtstack_core::data::write_edits::field;
use xtstack_core::model::{
    Branch, BuildInfo, Check, CheckState, CommitInfo, FieldRule, FileRef, ItemComment, ItemForm, Iteration, KindInfo, LinkTarget,
    MergeStrategy, Person, PrComment, PrConflict, PrConflicts, PrOverview, PrStatus, PrThread, Project, PullRequest, Relation, Repo,
    Reviewer, TreeNode, Vote, WorkItem,
};
use xtstack_core::work_items::search_items::{Link, Matches};

use crate::app::{App, key_of};
use crate::demo::{CODE_ACCOUNT, NEW_ACCOUNT, PEOPLE, WORK_ACCOUNT, demo_services, detail, item_detail, next_states};

const KINDS: [&str; 5] = ["User Story", "Task", "Bug", "Feature", "Epic"];

const STATES: [(&str, &str); 5] =
    [("New", "Proposed"), ("Active", "InProgress"), ("Resolved", "Resolved"), ("Closed", "Completed"), ("Removed", "Removed")];

pub fn person(name: &str) -> Person {
    let unique = match name {
        "Alex Demo" => WORK_ACCOUNT.into(),
        "Robin Demo" => CODE_ACCOUNT.into(),
        "Sam Sample" => NEW_ACCOUNT.into(),
        _ => format!("{}@example.com", name.to_lowercase().replace(' ', ".")),
    };
    Person { id: format!("demo-{}", name.to_lowercase().replace(' ', "-")), name: name.into(), unique }
}

pub fn kind(name: &str) -> KindInfo {
    let moves: BTreeMap<String, Vec<String>> = STATES
        .iter()
        .map(|(state, _)| ((*state).to_owned(), next_states(name, state).iter().filter(|s| *s != state).map(|s| (*s).to_owned()).collect()))
        .chain([(String::new(), vec!["New".to_owned()])])
        .collect();
    let rule = |reference: &str, label: &str, required: bool, allowed: &[&str]| FieldRule {
        field: reference.into(),
        name: label.into(),
        required,
        allowed: allowed.iter().map(|a| (*a).to_owned()).collect(),
        default: None,
        help: String::new(),
    };
    let mut fields = vec![
        rule(field::TITLE, "Title", true, &[]),
        rule(field::STATE, "State", true, &[]),
        rule(field::PRIORITY, "Priority", false, &["1", "2", "3", "4"]),
    ];
    if name == "Bug" {
        fields.push(rule(field::SEVERITY, "Severity", false, &["1 - Critical", "2 - High", "3 - Medium", "4 - Low"]));
    }
    if name == "Task" {
        fields.push(rule(field::ACTIVITY, "Activity", false, &["Design", "Development", "Testing"]));
        fields.push(rule(field::COMPLETED, "Completed Work", false, &[]));
    }
    KindInfo { name: name.into(), states: STATES.iter().map(|(n, c)| ((*n).to_owned(), (*c).to_owned())).collect(), moves, fields }
}

fn form(app: &App, item: &WorkItem) -> ItemForm {
    let detail = item_detail(&app.items[..app.listed], item);
    let comments = detail
        .comments
        .iter()
        .enumerate()
        .map(|(i, c)| ItemComment {
            id: 900 + i as u32,
            version: 1,
            author: person(&c.author),
            html: c.body.clone(),
            source: Some(c.body.clone()),
            mine: c.author == "Sam Sample",
            when: c.when.clone(),
        })
        .collect();
    let mut fields: BTreeMap<String, String> = [
        (field::TITLE, item.title.clone()),
        (field::STATE, item.state.clone()),
        (field::DESCRIPTION, item.description_html.clone()),
        (field::CRITERIA, item.acceptance_html.clone()),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v))
    .collect();
    let here = demo_services::is_here(&item.org);
    if item.kind == "Bug" && !here {
        fields.insert(field::REPRO.into(), "<p>DEMO text. Open the page.</p><ol><li>Choose a filter</li><li>Save</li></ol>".into());
        fields.insert(field::SEVERITY.into(), "3 - Medium".into());
    }
    if item.kind == "Task" && !here {
        fields.insert(field::ACTIVITY.into(), "Development".into());
    }
    let file = FileRef {
        url: format!("https://dev.azure.com/{}/_apis/wit/attachments/demo-{}", item.org, item.id),
        name: "demo-screenshot.png".into(),
        size: 48_200,
    };
    let mut relations: Vec<Relation> = Vec::new();
    if let Some(parent) = &detail.parent {
        relations.push(Relation {
            rel: "System.LinkTypes.Hierarchy-Reverse".into(),
            url: format!("https://dev.azure.com/{}/_apis/wit/workItems/{}", item.org, parent.id),
            name: "Parent".into(),
            comment: String::new(),
            item: Some(parent.id),
        });
    }
    for link in &detail.links {
        let (rel, url, wanted) = match &link.target {
            LinkTarget::Item(other) => (
                "System.LinkTypes.Related",
                format!("https://dev.azure.com/{}/_apis/wit/workItems/{}", other.org, other.id),
                Some(other.id),
            ),
            LinkTarget::PullRequest { id, .. } => {
                ("ArtifactLink", format!("vstfs:///Git/PullRequestId/demo-project%2Fdemo-repo%2F{id}"), None)
            }
            LinkTarget::Commit { sha, .. } => ("ArtifactLink", format!("vstfs:///Git/Commit/demo-project%2Fdemo-repo%2F{sha}"), None),
            LinkTarget::Address(url) | LinkTarget::Branch(url) | LinkTarget::File(url) | LinkTarget::Other(url) => {
                ("Hyperlink", url.clone(), None)
            }
        };
        relations.push(Relation { rel: rel.into(), url, name: link.relation.clone(), comment: String::new(), item: wanted });
    }
    let files = if item.id.is_multiple_of(2) && !here { vec![file] } else { Vec::new() };
    ItemForm {
        item: item.clone(),
        assignee: (!item.assigned_to.is_empty()).then(|| person(&item.assigned_to)),
        fields,
        markdown: Vec::new(),
        relations,
        files,
        comments,
        notes: Vec::new(),
    }
}

fn tree(place: &Project, names: &[&str]) -> TreeNode {
    let node = |name: &str, path: String| TreeNode { id: format!("demo-{path}"), name: name.into(), path, ..TreeNode::default() };
    TreeNode {
        children: names.iter().map(|n| node(n, format!("{}\\{n}", place.project))).collect(),
        ..node(&place.project, place.project.clone())
    }
}

fn any(app: &App, link: &Link) -> Matches {
    let (only, id, item, pr) = match link {
        Link::Item { org, id } => (Some(org), *id, true, false),
        Link::Pr { org, id } => (Some(org), *id, false, true),
        Link::Bare(id) => (None, *id, true, true),
    };
    let on = |org: &str| only.is_none_or(|o| o.eq_ignore_ascii_case(org));
    Matches {
        items: app.items.iter().filter(|i| item && i.id == id && on(&i.org)).cloned().collect(),
        prs: app.prs.iter().filter(|p| pr && p.id == id && on(&p.org)).cloned().collect(),
        notes: Vec::new(),
    }
}

fn find<'a>(app: &'a App, key: &xtstack_core::model::PrKey) -> Result<&'a PullRequest, String> {
    app.prs.iter().find(|p| p.id == key.id && p.org == key.place.org).ok_or_else(|| "DEMO: this pull request does not exist.".to_owned())
}

fn builds(id: u32) -> Vec<BuildInfo> {
    [("demo-web-checks", "succeeded"), ("demo-api-checks", if id.is_multiple_of(3) { "failed" } else { "succeeded" })]
        .into_iter()
        .enumerate()
        .map(|(i, (name, result))| BuildInfo {
            id: 7000 + id * 2 + i as u32,
            name: name.into(),
            number: format!("20261224.{}", i + 1),
            status: "completed".into(),
            result: result.into(),
            finished: "2026-12-24T09:12:00Z".into(),
            url: "https://dev.azure.com/demo".into(),
        })
        .collect()
}

fn conflicts(pr: &PullRequest) -> PrConflicts {
    if !pr.conflicts {
        return PrConflicts::default();
    }
    let files: Vec<PrConflict> = [
        ("web/src/routes/reports.tsx", "editEdit"),
        ("web/src/components/ExportMenu.tsx", "addAdd"),
        ("web/src/lib/date-range.ts", "editEdit"),
        ("api/Controllers/AttendanceController.cs", "editEdit"),
        ("api/Models/AttendanceSummary.cs", "renameRename"),
        ("api/Migrations/20261224_AddExport.cs", "addAdd"),
        ("api/Services/AttendanceService.cs", "editDelete"),
        ("agent/src/workflows/export.py", "editEdit"),
        ("agent/tests/test_export.py", "deleteRename"),
    ]
    .into_iter()
    .map(|(path, kind)| PrConflict { path: path.into(), kind: kind.into() })
    .collect();
    PrConflicts { total: files.len() as u32, files }
}

pub fn overview(app: &App, pr: &PullRequest) -> PrOverview {
    let author = person(&pr.author);
    let iterations: Vec<Iteration> = (1..=3u32)
        .map(|id| Iteration {
            id,
            author: author.clone(),
            when: format!("2026-12-2{}T0{}:15:00Z", 1 + id, 6 + id),
            commit: format!("{id}").repeat(40),
        })
        .collect();
    let mine = pr.author == "Robin Demo";
    let mut reviewers = vec![
        Reviewer { person: person("Sam Sample"), vote: Vote::Approved, required: true, declined: false, me: false },
        Reviewer {
            person: person("Kim Example"),
            vote: if pr.id.is_multiple_of(4) { Vote::Waiting } else { Vote::NoVote },
            required: false,
            declined: false,
            me: false,
        },
    ];
    if !mine {
        reviewers.push(Reviewer {
            person: person("Robin Demo"),
            vote: pr.my_vote.unwrap_or(Vote::NoVote),
            required: pr.required,
            declined: false,
            me: true,
        });
    }
    let check = |id: &str, name: &str, state: CheckState, blocking: bool, build: Option<u32>| Check {
        id: id.into(),
        name: name.into(),
        state,
        blocking,
        build,
        url: None,
    };
    let checks = vec![
        check("1", "Minimum number of reviewers (2)", CheckState::Running, true, None),
        check("2", "demo-web-checks", CheckState::Approved, true, Some(7000 + pr.id * 2)),
        check(
            "3",
            "demo-api-checks",
            if pr.id.is_multiple_of(3) { CheckState::Rejected } else { CheckState::Approved },
            true,
            Some(7001 + pr.id * 2),
        ),
        check("4", "Work item linking", CheckState::Approved, false, None),
    ];
    let threads = detail(pr)
        .threads
        .into_iter()
        .map(|t| PrThread {
            id: t.id,
            path: t.path.map(|p| p.trim_start_matches('/').to_owned()),
            side: t.side,
            first: t.line,
            last: t.line,
            status: app.threads.iter().find(|k| k.id == t.id).map_or(t.status, |k| k.status),
            updated: t.comments.last().map(|c| c.when.clone()).unwrap_or_default(),
            comments: t
                .comments
                .into_iter()
                .enumerate()
                .map(|(i, c)| PrComment {
                    id: i as u32 + 1,
                    parent: u32::from(i > 0),
                    author: person(&c.author),
                    body: c.body,
                    when: c.when,
                    mine: c.author == "Robin Demo",
                })
                .collect(),
        })
        .collect();
    let main_author = if pr.main_contributor.trim().is_empty() { pr.author.clone() } else { pr.main_contributor.clone() };
    let mut others = ["Sam Sample", "Kim Example", "Jo Placeholder", "Alex Demo"].into_iter().filter(|n| *n != main_author.as_str());
    let other = others.next().unwrap_or("Sam Sample");
    let extra = others.next().unwrap_or("Kim Example");
    let commits: Vec<CommitInfo> = [main_author.clone(), other.to_owned(), main_author.clone(), extra.to_owned(), main_author]
        .into_iter()
        .enumerate()
        .map(|(i, who)| CommitInfo {
            sha: format!("{i}abcdef{i}").repeat(5),
            author: who.clone(),
            email: person(&who).unique,
            message: format!("DEMO commit {}", 5 - i),
            when: format!("2026-12-2{}T08:00:00Z", 4 - i),
        })
        .collect();
    PrOverview {
        pr: pr.clone(),
        status: pr.status,
        description: format!("DEMO text. {}.\n\n- The change is small.\n- The tests are new.", pr.title),
        creator: author.clone(),
        url: crate::shell::urls::pr_url(pr),
        repo_id: "demo-repo".into(),
        project_id: "demo-project".into(),
        head: "3".repeat(40),
        merge: if pr.conflicts { "conflicts" } else { "succeeded" }.into(),
        conflicts: conflicts(pr),
        auto_complete: (pr.status == PrStatus::Active && pr.auto_complete).then(|| person("Robin Demo")),
        reviewers,
        checks,
        commits,
        iterations,
        items: app.items[..app.listed].iter().filter(|i| i.org == pr.org).take(2).map(WorkItem::reference).collect(),
        strategies: vec![MergeStrategy::NoFastForward, MergeStrategy::Squash],
        threads,
        my_last: Some("2026-12-23T10:02:00Z".into()),
        reviewed: Some(2),
        reader: CODE_ACCOUNT.into(),
        notes: Vec::new(),
    }
}

pub fn read(app: &App, read: &Read) -> Result<Data, String> {
    Ok(match read {
        Read::Kinds(place) if demo_services::is_here(&place.org) => Data::Kinds(demo_services::kinds(&place.org)),
        Read::Kind { place, kind } if demo_services::is_here(&place.org) => Data::Kind(demo_services::kind(&place.org, kind)),
        Read::Kinds(_) => Data::Kinds(KINDS.iter().map(|k| kind(k)).collect()),
        Read::Kind { kind: name, .. } => Data::Kind(kind(name)),
        Read::Form(wanted) => {
            let index = app.index_of(&key_of(&wanted.org, wanted.id)).ok_or("DEMO: this item does not exist.")?;
            Data::Form(Box::new(form(app, &app.items[index])))
        }
        Read::Areas(place) => Data::Tree(tree(place, &["Agent", "Api", "Web"])),
        Read::Iterations(place) => Data::Tree(tree(place, &["Sprint 40", "Sprint 41", "Sprint 42", "Sprint 43"])),
        Read::Tags(_) => Data::Tags(["BE", "FE", "urgent"].map(str::to_owned).into()),
        Read::People { wanted, .. } => {
            let wanted = wanted.to_lowercase();
            Data::People(PEOPLE.iter().filter(|p| !p.is_empty() && p.to_lowercase().contains(&wanted)).map(|p| person(p)).collect())
        }
        Read::Overview(key) => Data::Overview(Box::new(overview(app, find(app, key)?))),
        Read::Builds(key) => Data::Builds(builds(key.id)),
        Read::Contributors(keys) => Data::Contributors(
            keys.iter()
                .map(|key| {
                    let result = app
                        .prs
                        .iter()
                        .find(|pr| pr.id == key.id && pr.org == key.place.org && pr.repo == key.repo)
                        .map(|pr| (crate::demo::demo_contributor(pr.id, &pr.author), 3));
                    (key.clone(), Ok(result))
                })
                .collect(),
        ),
        Read::Compare { pr, from, to } => {
            let mut detail = detail(pr);
            detail.files = detail.files.into_iter().step_by(9).collect();
            (detail.from, detail.seen) = (*from, *to);
            Data::Compare(Box::new(detail))
        }
        Read::Repos(_) => Data::Repos(
            ["agent-demo", "api-demo", "web-demo"]
                .map(|name| Repo {
                    id: format!("demo-{name}"),
                    name: name.into(),
                    project_id: "demo".into(),
                    default_branch: "develop".into(),
                })
                .into(),
        ),
        Read::Branches { wanted, .. } => {
            let names = ["develop", "main", "feature/demo-export", "feature/demo-filters", "bug/demo-empty-list"];
            Data::Branches(
                names.iter().filter(|n| n.contains(wanted.trim())).map(|n| Branch { name: (*n).into(), commit: "0".repeat(40) }).collect(),
            )
        }
        Read::Any(link) => Data::Any(any(app, link)),
        Read::File { .. } => Data::File(include_bytes!("shot.png").to_vec()),
        _ => return Err("DEMO: this data is not invented.".into()),
    })
}
