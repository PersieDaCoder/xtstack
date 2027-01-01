mod support;

use std::sync::{Arc, Mutex};

use rune::{Key, Mods, TextEdit};
use support::Page;
use xtstack_core::model::PrStatus;
use xtstack_core::runs::run_model::{
    Folders, Job, Looked, Multiplexer, Ready, RunAgent, RunAsk, RunPlace, RunReply, RunState, Sight, Wait,
};
use xtstack_core::tasks::task_prompts::{Subject, TaskKind};
use xtstack_ui::app::{Screen, Tab};

type Asked = Arc<Mutex<Vec<RunAsk>>>;

fn asks(page: &mut Page) -> Asked {
    let seen: Asked = Arc::default();
    let inbox = seen.clone();
    page.rt.state.runs.sender = Some(Arc::new(move |ask| inbox.lock().unwrap().push(ask)));
    seen
}

fn jobs(asked: &Asked) -> Vec<Job> {
    let asked = asked.lock().unwrap();
    asked.iter().flat_map(|ask| if let RunAsk::Start(jobs) = ask { jobs.clone() } else { Vec::new() }).collect()
}

fn reply(page: &mut Page, reply: RunReply) {
    page.rt.update(|s, tx| s.receive_runs(reply, tx));
    page.settle();
}

/// The newest question about the agent and the folders.
fn check(asked: &Asked) -> (u32, RunAgent, Vec<RunPlace>) {
    let asked = asked.lock().unwrap();
    let last = asked.iter().rev().find_map(|ask| match ask {
        RunAsk::Check { ticket, agent, places, .. } => Some((*ticket, *agent, places.clone())),
        _ => None,
    });
    last.expect("nothing was checked")
}

fn checked(page: &mut Page, asked: &Asked, folders: Result<Folders, String>) {
    checked_in(page, asked, Ok(Multiplexer::Rex), folders);
}

fn checked_in(page: &mut Page, asked: &Asked, holder: Result<Multiplexer, String>, folders: Result<Folders, String>) {
    let ticket = check(asked).0;
    reply(page, RunReply::Checked(ticket, Ready { holder, folders, missing: Vec::new() }));
}

fn looked(holder: Multiplexer, sights: Result<Vec<Sight>, String>) -> RunReply {
    RunReply::Looked(vec![Looked { holder, sights }])
}

fn x(page: &mut Page) {
    page.press(Key::Text("x".into()), Mods::default());
}

#[test]
fn a_task_starts_only_after_the_dialog_with_its_kind_and_the_extra_text() {
    let mut page = Page::scene("item", true);
    let asked = asks(&mut page);
    page.click("task-open");
    assert!(page.disabled("task-confirm"), "the folder is not checked yet");
    assert!(jobs(&asked).is_empty());
    checked(&mut page, &asked, Ok(vec![Ok("/work/SXP".into())]));
    assert!(page.under("task-dialog").contains("Claude Code starts at once in /work/SXP."));
    page.click("task-refactor");
    page.click("task-extra");
    page.typed("Only the backend");
    page.click_scrolled("task-prompt-toggle");
    assert!(page.under("task-prompt").contains("Only the backend"));
    page.cmd(Key::Enter);
    let jobs = jobs(&asked);
    assert_eq!((jobs.len(), jobs[0].subjects.len(), jobs[0].kind), (1, 1, TaskKind::Refactor));
    assert!(jobs[0].prompt.ends_with("More from me\nOnly the backend\n"), "{}", jobs[0].prompt);
}

#[test]
fn selected_items_share_one_session_or_get_one_each() {
    let mut page = Page::scene("task-start", true);
    let asked = asks(&mut page);
    page.click("task-confirm");
    page.rt.update(|s, _| s.runs.start.as_mut().unwrap().busy = false);
    page.settle();
    page.click("task-each");
    page.click("task-confirm");
    let sizes: Vec<usize> = jobs(&asked).iter().map(|job| job.subjects.len()).collect();
    assert_eq!(sizes, [3, 1, 1, 1]);
}

#[test]
fn a_box_selects_a_row_and_does_not_open_it() {
    for (scene, screen) in [("work", Screen::Work), ("sprint", Screen::Sprint), ("query-results", Screen::Query)] {
        let mut page = Page::scene(scene, true);
        let key = page.rt.state.item_key(page.rt.state.row_in(screen, 0));
        page.click(&format!("box-{key}"));
        assert_eq!(page.rt.state.screen, screen, "{scene}: the box opened the row");
        assert!(page.under("marks").contains("1 selected"), "{scene}");
        page.click("box-all");
        assert!(page.rt.state.all_marked(screen), "{scene}");
        page.click("box-all");
        assert!(!page.has("marks"), "{scene}");
    }
}

#[test]
fn only_active_pull_requests_are_selected_and_they_have_no_kind_to_choose() {
    let mut page = Page::scene("inbox", true);
    page.click("tab-active");
    let first = page.rt.state.pr_key(page.rt.state.pr_visible[0]);
    page.click(&format!("box-{first}"));
    assert_eq!(page.rt.state.screen, Screen::PrList);
    assert!(page.under("marks-run").contains("Resolve"));
    page.click("marks-run");
    assert!(page.has("task-dialog") && !page.has("task-kind") && !page.has("task-sessions"));
    page.click("task-confirm");
    let run = page.rt.state.runs.list[0].clone();
    assert_eq!((run.kind, run.subjects.len()), (TaskKind::Resolve, 1));
    assert!(page.rt.state.pr_marked.is_empty(), "a row that started stays selected");

    page.rt.update(|s, tx| {
        s.show(Screen::PrList, tx);
        s.set_tab(Tab::Completed);
    });
    page.settle();
    page.click("box-all");
    let done = page.rt.state.pr_visible[0];
    let key = page.rt.state.pr_key(done);
    page.rt.update(|s, _| s.flip_pr_mark(&key));
    assert_eq!(page.rt.state.prs[done].status, PrStatus::Completed);
    assert!(page.rt.state.pr_marked.is_empty() && !page.has(&format!("box-{key}")));
}

#[test]
fn x_selects_the_current_pull_request() {
    let mut page = Page::scene("inbox", true);
    page.rt.update(|s, tx| s.focus_screen(tx));
    page.press(Key::Down, Mods::default());
    let picked = page.rt.state.picked_pr().unwrap();
    x(&mut page);
    assert!(page.rt.state.pr_marked.contains(&picked));
    x(&mut page);
    assert!(page.rt.state.pr_marked.is_empty());
}

#[test]
fn a_look_moves_a_run_from_starting_to_your_turn() {
    let mut page = Page::scene("runs", true);
    let block = page.rt.state.runs.list.iter().find(|run| run.state == RunState::Starting).unwrap().block.clone();
    let run = |page: &Page| page.rt.state.runs.list.iter().find(|run| run.block == block).unwrap().clone();
    let look = |block: &str, state, step: Option<&str>| {
        looked(Multiplexer::Rex, Ok(vec![Sight { block: block.into(), state, step: step.map(str::to_owned) }]))
    };
    for (state, step, seen) in
        [(RunState::NeedsYou(Wait::Other), None, false), (RunState::Working, Some("02"), true), (RunState::YourTurn, None, true)]
    {
        reply(&mut page, look(&block, state, step));
        assert_eq!((run(&page).state, run(&page).seen), (state, seen));
    }
    assert_eq!(run(&page).step_line().as_deref(), Some("Step 2 of 5: Plan"), "a look without a step keeps the old one");
    reply(&mut page, look("block:gone", RunState::Working, None));
    assert_eq!(page.rt.state.runs.list.len(), 4, "a removed run does not come back");
}

#[test]
fn a_run_leaves_the_list_and_the_sidebar_when_its_session_is_closed() {
    let mut page = Page::scene("runs", true);
    let blocks: Vec<String> = page.rt.state.runs.list.iter().map(|run| run.block.clone()).collect();
    assert!(page.has("bot-run-3"));
    let closed = |block: &String| Sight { block: block.clone(), state: RunState::Closed, step: None };
    reply(&mut page, looked(Multiplexer::Rex, Err("the server is not running".into())));
    assert_eq!(page.rt.state.runs.list.len(), 4, "no answer from Rex does not close a run");
    reply(&mut page, looked(Multiplexer::Rex, Ok(vec![closed(&blocks[0])])));
    assert!(page.rt.state.runs.list.iter().all(|run| run.block != blocks[0]));
    assert!(!page.has("bot-run-3") && page.has("bot-run-2"));
    reply(&mut page, looked(Multiplexer::Rex, Ok(blocks.iter().map(closed).collect())));
    assert!(page.has("runs-empty") && !page.has("bot-run-0"));
}

#[test]
fn a_failed_start_keeps_what_did_not_start_and_the_extra_text() {
    let mut page = Page::scene("task-start", true);
    let asked = asks(&mut page);
    page.click("task-each");
    page.rt.update(|s, _| s.runs.start.as_mut().unwrap().extra = TextEdit::new("Keep me"));
    page.click("task-confirm");
    let first = jobs(&asked).remove(0);
    let started = first.subjects[0].clone();
    reply(&mut page, RunReply::Started(vec![first.started(Multiplexer::Rex, "s".into(), "b".into(), 1)], Some("no answer".into())));
    assert!(page.has("task-error"));
    let form = page.rt.state.runs.start.as_ref().unwrap();
    assert_eq!((form.subjects.len(), form.busy, form.extra.text.as_str()), (2, false, "Keep me"));
    assert!(form.subjects.iter().all(|subject| !subject.is(&started)));
    assert_eq!(page.rt.state.marked.len(), 2);
}

#[test]
fn what_an_open_run_has_cannot_start_again() {
    let mut page = Page::scene("task-start", true);
    let subjects = page.rt.state.runs.start.as_ref().unwrap().subjects.clone();
    page.click("task-confirm");
    page.rt.update(|s, _| s.open_task(subjects));
    page.settle();
    assert!(!page.has("task-dialog") && page.under("notice").contains("open run"));
}

#[test]
fn the_button_shows_the_session_and_remove_only_stops_the_tracking() {
    let mut page = Page::demo();
    page.cmd(Key::Command('8'));
    assert!(page.rt.state.screen == Screen::Runs && page.has("runs-empty"));
    let mut page = Page::scene("runs", false);
    let asked = asks(&mut page);
    page.click("run-show-0");
    page.click("run-remove-0");
    assert_eq!(page.rt.state.runs.list.len(), 3);
    {
        let asked = asked.lock().unwrap();
        assert_eq!(asked.iter().filter(|ask| matches!(ask, RunAsk::Show(_))).count(), 1);
        assert!(asked.iter().all(|ask| matches!(ask, RunAsk::Show(_) | RunAsk::Look(_))));
    }
    page.click("run-item-0-0");
    assert_eq!(page.rt.state.screen, Screen::Item);
}

#[test]
fn the_dialog_changes_the_agent_for_one_start_and_checks_it_again() {
    let mut page = Page::scene("item", true);
    let asked = asks(&mut page);
    page.click("task-open");
    let (old, agent, _) = check(&asked);
    assert_eq!(agent, RunAgent::ClaudeCode);
    page.click("task-agent-codex");
    assert_eq!(check(&asked).1, RunAgent::Codex);
    reply(
        &mut page,
        RunReply::Checked(old, Ready { holder: Ok(Multiplexer::Rex), folders: Ok(vec![Ok("/work".into())]), missing: Vec::new() }),
    );
    assert!(page.disabled("task-confirm"), "a late answer about another agent does not count");
    checked(&mut page, &asked, Err("Codex is not installed.".into()));
    assert!(page.disabled("task-confirm") && page.under("task-problem").contains("Codex is not installed"));
    page.click("task-agent-dsh");
    checked(&mut page, &asked, Ok(vec![Ok("/work".into())]));
    assert!(page.under("task-dialog").contains("dsh starts at once in /work."));
    assert!(page.has("task-agent-note"), "the user knows that dsh cannot be answered");
    page.click_scrolled("task-confirm");
    let job = jobs(&asked).remove(0);
    assert_eq!(job.agent, RunAgent::Dsh);
    assert_eq!(page.rt.state.dash.settings.runs.agent, RunAgent::ClaudeCode, "the usual agent stays");
    reply(&mut page, RunReply::Started(vec![job.started(Multiplexer::Rex, "s".into(), "b".into(), 1)], None));
    assert_eq!(page.rt.state.runs.list[0].agent, RunAgent::Dsh);
}

#[test]
fn each_project_starts_in_its_own_folder() {
    let mut page = Page::demo();
    let asked = asks(&mut page);
    page.rt.update(|s, _| {
        let place = |at: usize| (s.projects[at].org.clone(), s.projects[at].project.clone());
        let (first, other) = (place(0), place(1));
        let subject = |id, place: &(String, String)| Subject {
            org: place.0.clone(),
            project: place.1.clone(),
            repo: None,
            id,
            kind: "Bug".into(),
            title: "Demo".into(),
        };
        let subjects = vec![subject(900_001, &first), subject(900_002, &other), subject(900_003, &first)];
        s.dash.settings.runs.folder = "~/other".into();
        s.dash.settings.runs.set_folder(&format!("{}/{}", subjects[0].org, subjects[0].project), "~/first");
        s.open_task(subjects);
    });
    page.settle();
    let folders: Vec<(String, String)> = check(&asked).2.into_iter().map(|place| (place.folder, place.other_folder)).collect();
    assert_eq!(folders, [("~/first".into(), "~/other".into()), (String::new(), "~/other".into())]);
    checked(&mut page, &asked, Ok(vec![Ok("/first".into()), Err("~/other is not a folder.".into())]));
    assert!(page.disabled("task-confirm") && page.under("task-problem").contains("~/other"));
    page.rt.update(|s, _| s.check_runs());
    checked(&mut page, &asked, Ok(vec![Ok("/first".into()), Ok("/other".into())]));
    page.click_scrolled("task-confirm");
    let started: Vec<(usize, String)> = jobs(&asked).into_iter().map(|job| (job.subjects.len(), job.folder)).collect();
    assert_eq!(started, [(2, "~/first".into()), (1, String::new())], "projects do not share a session");
}

#[test]
fn the_settings_keep_the_agent_and_the_folder_of_a_project() {
    let mut page = Page::scene("work", true);
    let asked = asks(&mut page);
    page.rt.update(|s, tx| s.open_settings(tx));
    page.settle();
    page.click_scrolled("runs-agy");
    assert_eq!((page.rt.state.dash.settings.runs.agent, check(&asked).1), (RunAgent::Agy, RunAgent::Agy));
    page.click_scrolled("runs-folder-0");
    page.typed("~/a");
    let id = page.rt.state.projects[0].id();
    assert_eq!(page.rt.state.dash.settings.runs.folders.get(&id).map(String::as_str), Some("~/a"));
    let places = check(&asked).2;
    assert_eq!(places[0].folder, "~/a");
    let mut folders: Vec<Result<String, String>> = places.iter().map(|_| Ok("/x".into())).collect();
    folders[0] = Err("~/a is not a folder.".into());
    checked(&mut page, &asked, Ok(folders));
    assert!(page.says("~/a is not a folder."));
}

#[test]
fn a_run_that_reports_nothing_claims_nothing_and_a_finished_one_makes_room() {
    let page = Page::scene("runs-agents", true);
    assert!(page.under("run-0").contains("Codex does not report what it does"));
    assert!(page.under("run-1").contains("Finished") && page.under("run-2").contains("Stopped with an error"));
    assert_eq!((page.rt.state.open_runs(), page.rt.state.run_room()), (1, 2));
}

#[test]
fn a_new_user_starts_in_terminal_and_turns_on_a_multiplexer_only_by_hand() {
    let mut page = Page::scene("work", true);
    let asked = asks(&mut page);
    page.rt.update(|s, tx| s.open_settings(tx));
    page.settle();
    let chosen = |asked: &Asked| {
        let asked = asked.lock().unwrap();
        asked.iter().rev().find_map(|ask| if let RunAsk::Check { multiplexer, .. } = ask { Some(*multiplexer) } else { None })
    };
    assert_eq!(chosen(&asked), Some(Multiplexer::Terminal));
    let missing = vec![(Multiplexer::Hc, "Herdr is not installed.".into())];
    let ready = Ready { holder: Ok(Multiplexer::Terminal), folders: Ok(Vec::new()), missing };
    let ticket = check(&asked).0;
    reply(&mut page, RunReply::Checked(ticket, ready));
    assert_eq!(page.under("runs-ready").trim(), "Claude Code is installed.", "a multiplexer is not asked for");
    assert!(page.under("runs-multiplexer-note").contains("Optional, and not installed here: Herdr."));
    assert!(page.disabled("runs-herdr") && !page.disabled("runs-rex") && !page.disabled("runs-terminal"));
    page.click_scrolled("runs-rex");
    assert_eq!((page.rt.state.dash.settings.runs.multiplexer, chosen(&asked)), (Multiplexer::Rex, Some(Multiplexer::Rex)));
    assert!(page.rt.state.runs.ready.is_none(), "the answer about another one does not count");
    page.click_scrolled("runs-terminal");
    assert_eq!(chosen(&asked), Some(Multiplexer::Terminal));
}

#[test]
fn a_start_uses_the_chosen_multiplexer_and_never_another_one() {
    let mut page = Page::scene("item", true);
    let asked = asks(&mut page);
    page.click("task-open");
    checked_in(&mut page, &asked, Ok(Multiplexer::Terminal), Ok(vec![Ok("/work".into())]));
    assert!(page.under("task-folder").contains("It opens in Terminal."));
    page.click_scrolled("task-confirm");
    assert_eq!(jobs(&asked)[0].multiplexer, Multiplexer::Terminal);

    let mut page = Page::scene("item", true);
    let asked = asks(&mut page);
    page.rt.state.dash.settings.runs.multiplexer = Multiplexer::Rex;
    page.click("task-open");
    checked_in(&mut page, &asked, Err(Multiplexer::Rex.refusal("Rex is not installed.")), Ok(vec![Ok("/work".into())]));
    assert!(page.disabled("task-confirm"));
    assert!(page.under("task-problem").contains("Rex is not installed. Choose Terminal in Settings, Tasks."));
    page.cmd(Key::Enter);
    assert!(jobs(&asked).is_empty());
}

#[test]
fn runs_of_several_holders_are_watched_side_by_side() {
    let mut page = Page::scene("runs-holders", true);
    for (at, name) in ["Open in Rex", "Open in Herdr", "Open Terminal"].iter().enumerate() {
        assert!(page.under(&format!("run-show-{at}")).contains(name), "{name}");
    }
    assert!(page.under("run-2").contains("Claude Code is open in Terminal"));
    let runs = page.rt.state.runs.list.clone();
    let sight = |at: usize, state| Sight { block: runs[at].block.clone(), state, step: None };
    let looks = vec![
        Looked { holder: Multiplexer::Rex, sights: Err("the server is not running".into()) },
        Looked { holder: Multiplexer::Hc, sights: Ok(vec![sight(1, RunState::Working)]) },
        // It cannot tell about a run of another holder.
        Looked { holder: Multiplexer::Terminal, sights: Ok(vec![sight(2, RunState::Finished), sight(0, RunState::Closed)]) },
    ];
    reply(&mut page, RunReply::Looked(looks));
    let states: Vec<RunState> = page.rt.state.runs.list.iter().map(|run| run.state).collect();
    assert_eq!(states, [runs[0].state, RunState::Working, RunState::Finished]);
    let trouble = page.under("runs-trouble");
    assert!(trouble.contains("Rex does not answer: the server is not running") && !trouble.contains("Herdr"), "{trouble}");
    reply(&mut page, looked(Multiplexer::Rex, Ok(vec![sight(0, RunState::Working)])));
    assert!(!page.has("runs-trouble"));
}
