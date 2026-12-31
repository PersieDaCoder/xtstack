mod support;

use std::sync::{Arc, Mutex};

use rune::{Key, Mods, TextEdit};
use support::Page;
use xtstack_core::model::PrStatus;
use xtstack_core::runs::run_model::{Job, RunAsk, RunReply, RunState, Sight, Wait};
use xtstack_core::tasks::task_prompts::TaskKind;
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
    asked.iter().flat_map(|ask| if let RunAsk::Start { jobs, .. } = ask { jobs.clone() } else { Vec::new() }).collect()
}

fn reply(page: &mut Page, reply: RunReply) {
    page.rt.update(|s, tx| s.receive_runs(reply, tx));
    page.settle();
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
    reply(&mut page, RunReply::Checked(Ok("/work/SXP".into())));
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
        RunReply::Looked(Ok(vec![Sight { block: block.into(), state, step: step.map(str::to_owned) }]))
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
    reply(&mut page, RunReply::Looked(Err("the server is not running".into())));
    assert_eq!(page.rt.state.runs.list.len(), 4, "no answer from Rex does not close a run");
    reply(&mut page, RunReply::Looked(Ok(vec![closed(&blocks[0])])));
    assert!(page.rt.state.runs.list.iter().all(|run| run.block != blocks[0]));
    assert!(!page.has("bot-run-3") && page.has("bot-run-2"));
    reply(&mut page, RunReply::Looked(Ok(blocks.iter().map(closed).collect())));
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
    reply(&mut page, RunReply::Started(vec![first.started("s".into(), "b".into(), 1)], Some("no answer".into())));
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
fn open_in_rex_shows_the_session_and_remove_only_stops_the_tracking() {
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
        assert_eq!(asked.iter().filter(|ask| matches!(ask, RunAsk::Show { .. })).count(), 1);
        assert!(asked.iter().all(|ask| matches!(ask, RunAsk::Show { .. } | RunAsk::Look(_))));
    }
    page.click("run-item-0-0");
    assert_eq!(page.rt.state.screen, Screen::Item);
}
