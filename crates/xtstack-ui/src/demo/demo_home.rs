use xtstack_core::home::home_data::{CurrentSprint, HomeData, ItemWatch, LinkedPr, Me, PrWatch, Said, Source, SourceState};
use xtstack_core::model::{Check, CheckState, PrComment, PrStatus, Project, PullRequest, Sprint, ThreadStatus, Vote, WorkItem};

use crate::app::App;
use crate::demo::demo_reads::{overview, person};
use crate::demo::{CODE_ACCOUNT, ITERATION, ORGS};

pub fn now() -> i64 {
    xtstack_core::dates::millis("2026-12-25T09:00:00Z").unwrap_or_default()
}

const TALK: [&str; 6] = [
    "DEMO comment. Can we keep the old name until the next release?",
    "DEMO comment. This query runs twice when the page opens.",
    "DEMO comment. Please add a test for the empty state.",
    "DEMO comment. The label is cut at 200% zoom.",
    "DEMO comment. Looks good, one small question about the limit.",
    "DEMO comment. The retry hides the first error.",
];

fn watch(app: &App, pr: &PullRequest) -> PrWatch {
    let mut view = overview(app, pr);
    let turn = pr.id as usize;
    for (at, thread) in view.threads.iter_mut().enumerate() {
        if let Some(last) = thread.comments.last_mut() {
            last.body = TALK[(turn + at) % TALK.len()].into();
        }
        if at > turn % 4 {
            thread.status = ThreadStatus::Closed;
        }
    }
    PrWatch {
        pr: pr.clone(),
        status: PrStatus::Active,
        creator: view.creator.id,
        repo_id: view.repo_id,
        project_id: view.project_id,
        head: view.head,
        mine: pr.author == "Robin Demo",
        auto_complete: false,
        reviewers: view.reviewers,
        checks: Some(view.checks),
        threads: Some(view.threads),
        my_last: None,
        pushed: view.iterations.last().map(|i| i.when.clone()),
        closed: None,
    }
}

fn said(watch: &mut PrWatch, name: &str, count: u32, when: &str) {
    if let Some(thread) = watch.threads.iter_mut().flatten().next() {
        for i in 0..count {
            thread.comments.push(PrComment {
                id: 90 + i,
                parent: 1,
                author: person(name),
                body: TALK[(watch.pr.id + i) as usize % TALK.len()].into(),
                when: when.into(),
                mine: false,
            });
        }
        when.clone_into(&mut thread.updated);
    }
}

fn pass(checks: &mut [Check]) {
    for check in checks {
        check.state = CheckState::Approved;
    }
}

fn item(source: &WorkItem) -> ItemWatch {
    let category = match source.state.as_str() {
        "New" => "Proposed",
        "Active" => "InProgress",
        "Resolved" => "Resolved",
        "Closed" => "Completed",
        _ => "Removed",
    };
    ItemWatch {
        item: source.clone(),
        category: category.into(),
        comments: 0,
        others: Some(Vec::new()),
        prs: Some(Vec::new()),
        screenshot: None,
        done: None,
        changed_by: None,
    }
}

pub fn home(app: &App) -> (HomeData, HomeData) {
    let mut mine: Vec<PrWatch> = app.prs.iter().filter(|p| p.author == "Robin Demo").map(|p| watch(app, p)).collect();
    // The older pull requests have nothing for this overview beyond being open: they count in
    // "My pull requests" and match Inbox > Mine without pushing the attention rows off screen.
    for watch in mine.iter_mut().skip(9) {
        watch.auto_complete = true;
        if let Some(checks) = &mut watch.checks {
            for check in checks {
                check.state = CheckState::Approved;
            }
        }
    }
    let mut prs = mine;
    prs.extend(
        app.prs.iter().filter(|p| p.author != "Robin Demo" && p.my_vote == Some(Vote::NoVote) && !p.draft).take(7).map(|p| watch(app, p)),
    );
    let answered = app.prs.iter().find(|p| p.author != "Robin Demo" && p.my_vote == Some(Vote::Waiting) && p.open_threads > 0).map(|p| {
        let mut watch = watch(app, p);
        watch.pushed = Some("2026-12-24T16:10:00Z".into());
        watch.my_last = Some("2026-12-24T17:30:00Z".into());
        watch
    });
    prs.extend(answered);
    let open: Vec<&WorkItem> = app.items[..app.listed]
        .iter()
        .filter(|i| i.assigned_to == "Alex Demo" && i.iteration.ends_with(ITERATION) && matches!(i.state.as_str(), "New" | "Active"))
        .take(40)
        .collect();
    let mut items: Vec<ItemWatch> = open.iter().map(|i| item(i)).collect();
    let orgs = ORGS.map(|(org, project)| Project { org: org.into(), project: project.into(), account: CODE_ACCOUNT.into() });
    let old = HomeData {
        me: orgs
            .iter()
            .map(|p| Me {
                org: p.org.clone(),
                account: CODE_ACCOUNT.into(),
                id: person("Robin Demo").id,
                emails: vec![CODE_ACCOUNT.into()],
            })
            .collect(),
        prs: prs.clone(),
        items: items.clone(),
        sprints: orgs
            .iter()
            .map(|place| CurrentSprint {
                place: place.clone(),
                sprint: Sprint {
                    id: format!("demo-{}", place.org),
                    name: ITERATION.into(),
                    path: format!("{}\\{ITERATION}", place.project),
                    start: Some("2026-12-14T00:00:00Z".into()),
                    finish: Some("2026-12-31T00:00:00Z".into()),
                },
            })
            .collect(),
        sources: orgs.iter().map(|p| Source { org: p.org.clone(), accounts: vec![CODE_ACCOUNT.into()], state: SourceState::Ok }).collect(),
        problems: Vec::new(),
        mentions: Vec::new(),
    };
    for (at, (name, count, when)) in
        [("Kim Example", 3, "2026-12-25T08:41:00Z"), ("Sam Sample", 1, "2026-12-25T07:20:00Z")].into_iter().enumerate()
    {
        if let Some(watch) = prs.iter_mut().filter(|w| w.mine && w.threads.as_ref().is_some_and(|t| !t.is_empty())).nth(at) {
            said(watch, name, count, when);
        }
    }
    if let Some(ready) = prs.iter_mut().take(9).filter(|w| w.mine && !w.pr.conflicts && !w.pr.draft).last() {
        pass(ready.checks.as_mut().map_or(&mut [], Vec::as_mut_slice));
    }
    if let Some(watch) = prs.last_mut() {
        let name = watch.pr.author.clone();
        said(watch, &name, 1, "2026-12-25T08:05:00Z");
    }
    let linked = |org: &str, id: u32| LinkedPr {
        org: org.into(),
        id,
        status: Some(PrStatus::Completed),
        closed: Some("2026-12-24T15:40:00Z".into()),
    };
    let complete = |i: &ItemWatch| i.item.remaining_work.is_some() && i.item.start_date.is_some();
    for (at, watch) in items.iter_mut().filter(|i| complete(i)).enumerate() {
        let org = watch.item.org.clone();
        match at {
            0 | 1 => {
                watch.prs = Some((0..=at as u32).map(|n| linked(&org, 900 + n)).collect());
                watch.screenshot = Some(at == 1);
            }
            2 | 3 => {
                watch.others =
                    Some(vec![Said { when: format!("2026-12-25T0{}:15:00Z", 6 + at), mentions_me: at == 2, by: "Kim Example".into() }]);
                watch.comments = 1;
            }
            4 | 5 => {
                watch.done = Some(format!("2026-12-25T0{}:20:00Z", at + 3));
                watch.item.state = "Closed".into();
                watch.category = "Completed".into();
            }
            6 => {
                watch.item.state = "New".into();
                watch.changed_by = Some("Sam Sample".into());
            }
            _ => {}
        }
    }
    let new = HomeData { prs, items, ..old.clone() };
    (old, new)
}
