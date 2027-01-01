use rune::TextEdit;
use xtstack_core::accounts::account_book::{Finding, Reach};
use xtstack_core::accounts::account_desk::Trouble;
use xtstack_core::connectors::provider::{guess, parse_any};
use xtstack_core::model::{Area, Fault, Hours, PrStatus, Vote};
use xtstack_core::runs::run_model::{Job, Multiplexer, RunAgent, RunState, Wait};
use xtstack_core::storage::saved_settings::{FontPrefs, ThemeChoice};
use xtstack_core::tasks::task_prompts::TaskKind;
use xtstack_kit::base::diff::{LineRange, LineRef, Side};

use crate::accounts::accounts_state::{Flow, Goal, Step};
use crate::app::{App, Mode, Screen};
use crate::demo;
use crate::demo::demo_services::{self, HARBOUR, SIGNAL, WEB, id_of};
use crate::pull_requests::pr_filter_state::Tab;
use crate::pull_requests::pr_page_state::PrPage;
use crate::pull_requests::pr_review_state::{DraftComment, Target};
use crate::tasks::start_task_state::{demo_run, item_subject};
use crate::work_items::create_item_state::NewItem;
use xtstack_kit::html_blocks::{Fidelity, fidelity};

pub(crate) fn typed_palette(words: &str) -> crate::shell::command_palette_state::Palette {
    crate::shell::command_palette_state::Palette { text: TextEdit::new(words), ..crate::shell::command_palette_state::Palette::default() }
}

pub(crate) fn settings(s: &mut App, table: crate::settings::settings_state::TableTab, theme: ThemeChoice, fonts: FontPrefs) {
    let emails = vec![
        ("alex.demo@example.com".to_owned(), TextEdit::new("alex@demo.example")),
        ("robin.demo@example.com".to_owned(), TextEdit::new("")),
    ];
    s.dash.settings.theme = theme;
    s.dash.settings.fonts = fonts;
    s.settings = Some(crate::settings::settings_state::SettingsForm {
        emails,
        log: crate::demo::write_log(),
        table,
        ask_agents: false,
        run_folder: TextEdit::new(""),
        project_folders: s.project_folder_edits(),
    });
    s.check_runs();
}

pub(crate) fn live(s: &mut App) {
    s.mode = Mode::Live;
    s.out.writer = Some(std::sync::Arc::new(|_, _, _| {}));
}

pub(crate) fn marked(s: &mut App) {
    s.choose_project("north-demo/Orchard");
    let keys: Vec<String> = s
        .visible
        .iter()
        .copied()
        .filter(|&i| s.items[i].kind == "Task" && s.items[i].state == "Active")
        .take(3)
        .map(|i| s.item_key(i))
        .collect();
    for key in keys {
        s.flip_mark(&key);
    }
}

pub(crate) fn breakdown(s: &mut App) {
    if let Some(index) = s.visible.iter().copied().find(|&i| s.items[i].kind == "User Story" && s.items[i].state == "Active") {
        s.select_item(index);
        s.open_split(&mut rune::Tx::default());
    }
    if let Some(split) = &mut s.split {
        for (row, (title, hours, done)) in split.rows.iter_mut().zip([
            ("FE: export button in the week view", "6", "The file has the visible week"),
            ("BE: endpoint for the week export", "4.5", "Tests pass"),
        ]) {
            row.title = TextEdit::new(title);
            row.hours = TextEdit::new(hours);
            row.done = TextEdit::new(done);
        }
    }
}

pub(crate) fn commented(s: &mut App) {
    item(s, Fidelity::Editable);
    if let Some(talk) = s.talk_mut() {
        talk.text = TextEdit::new("DEMO: the export is ready to test on the staging site.").rich();
    }
}

pub(crate) fn overview(s: &mut App) {
    open(s);
    s.show_page(PrPage::Overview);
}

pub(crate) fn draft_overview(s: &mut App) {
    open_matching_pr(s, |pr| pr.status == PrStatus::Active && pr.draft && !pr.conflicts);
}

pub(crate) fn auto_complete_overview(s: &mut App) {
    open_matching_pr(s, |pr| pr.status == PrStatus::Active && pr.auto_complete && !pr.draft && !pr.conflicts);
}

pub(crate) fn completed_overview(s: &mut App) {
    s.go(Screen::PrList);
    s.set_tab(Tab::Completed);
    if let Some(index) = s.pr_visible.first().copied() {
        let key = s.pr_key(index);
        s.open_pr_key(&key);
        s.show_page(PrPage::Overview);
    }
}

pub(crate) fn abandoned_overview(s: &mut App) {
    overview(s);
    if let Some(o) = s.pulls.overview.as_mut() {
        o.status = PrStatus::Abandoned;
        o.auto_complete = None;
        o.pr.status = PrStatus::Abandoned;
    }
    if let Some(pr) = s.open_pr.as_mut() {
        pr.status = PrStatus::Abandoned;
        pr.auto_complete = false;
    }
}

fn open_matching_pr(s: &mut App, fit: impl Fn(&xtstack_core::model::PullRequest) -> bool) {
    s.go(Screen::PrList);
    s.set_tab(Tab::Active);
    if let Some(index) = s.pr_visible.iter().copied().find(|&i| fit(&s.prs[i])) {
        let key = s.pr_key(index);
        s.open_pr_key(&key);
        s.show_page(PrPage::Overview);
    }
}

pub(crate) fn conflict_overview(s: &mut App) {
    open_matching_pr(s, |pr| pr.conflicts);
}

pub(crate) fn draft_conflict_overview(s: &mut App) {
    open_matching_pr(s, |pr| pr.conflicts && pr.draft);
}

pub(crate) fn pull(s: &mut App) {
    s.choose_project("north-demo/Orchard");
    s.go(Screen::PrList);
    s.start_pull(&mut rune::Tx::default());
    if let Some(name) = s.pull_repos().first().map(|r| r.name.clone()) {
        s.set_pull_repo(&name);
    }
    if let Some(new) = &mut s.pulls.new {
        new.source = "feature/demo-export".into();
        new.target = "main".into();
        new.title = TextEdit::new("DEMO: export the week view");
        new.description = TextEdit::new("DEMO text. The export has the visible week.");
    }
}

pub(crate) fn sprint(s: &mut App) {
    s.choose_project("north-demo/Orchard");
    s.go(Screen::Sprint);
}

pub(crate) fn add_task(s: &mut App) {
    sprint(s);
    s.set_everyone(true);
    pick(s, 0);
    s.open_add_task();
}

pub(crate) fn fill(form: &mut NewItem) {
    form.title = TextEdit::new("DEMO [FE] Show the export button in the week view");
    form.estimate = TextEdit::new("6");
    form.description = TextEdit::new(
        "Goal: staff can export the week view.\n\nSteps:\n1. Add the button.\n2. Connect the export.\n\nDone when: the file has the visible week.\n\nOpen: none.",
    );
}

pub(crate) fn taskboard(s: &mut App) {
    sprint(s);
    s.set_everyone(true);
    s.board.taskboard = true;
}

pub(crate) fn query(s: &mut App) {
    s.choose_project("north-demo/Orchard");
    s.go(Screen::Query);
}

pub(crate) fn pick(s: &mut App, at: usize) {
    if at < s.listed_len() {
        s.select_item(s.row_in(s.home, at));
    }
}

pub(crate) fn accounts(s: &mut App) {
    s.go(Screen::Accounts);
}

pub(crate) fn flow(s: &mut App, step: Step) {
    accounts(s);
    s.keyring.flow = Some(Flow { org: "north-demo".into(), ..Flow::new(Goal::New, step) });
}

pub(crate) fn typed_address(s: &mut App, text: &str) {
    if let Some(flow) = &mut s.keyring.flow {
        flow.address = TextEdit::new(text);
    }
}

/// The flow for a repository or a project of another service.
pub(crate) fn flow_on(s: &mut App, address: &str, step: Step) {
    flow(s, step);
    typed_address(s, address);
    if let (Some(flow), Ok(spot)) = (&mut s.keyring.flow, parse_any(address)) {
        flow.provider = guess(address).unwrap_or_default();
        flow.org = spot.org;
        flow.picked = vec![spot.project];
    }
}

pub(crate) fn tested_on(s: &mut App) {
    let book = s.keyring.book.clone();
    let Some(flow) = &mut s.keyring.flow else { return };
    let verdict = demo::verdict(&flow.org, &flow.picked, demo::NEW_ACCOUNT);
    let mut after = book.clone();
    after.put(book.holder_after(&verdict, None, ""), Vec::new());
    flow.places = vec![after.suggest(&flow.org, &flow.picked[0])];
    flow.verdict = Some(verdict);
}

/// Accounts of all services: two repositories share one GitHub token.
pub(crate) fn all_services(s: &mut App) {
    accounts(s);
    let (now, today) = (s.stamp(), demo::today());
    for (org, days) in [
        ("github:north-demo/harbour-web", 20),
        ("github:north-demo/harbour-api", 20),
        ("gitlab:gitlab.example.com/river-demo/tools/lantern", 90),
        ("jira:summit-demo.atlassian.net/COMP", 200),
    ] {
        let verdict = demo::verdict(org, &[], demo::NEW_ACCOUNT);
        let holder = s.keyring.book.holder_after(&verdict, Some(today.plus(days).to_string()), &now);
        s.keyring.book.put(holder, Vec::new());
        let place = s.keyring.book.suggest(org, &verdict.projects[0]);
        s.keyring.book.route(xtstack_core::accounts::account_book::Place { confirmed: true, ..place });
    }
}

pub(crate) fn tested(s: &mut App) {
    let picked = vec!["Harbour".to_owned(), "Meadow".to_owned()];
    let mut verdict = crate::demo::verdict("north-demo", &picked, crate::demo::NEW_ACCOUNT);
    let note = "HTTP 401. The PAT signs in, so it probably has no scope Code (read). Edit the PAT on the token page, add the scope, then check again.";
    for access in &mut verdict.access {
        access.code = Finding { reach: Reach::NoAccess, note: note.into() };
    }
    if let Some(flow) = &mut s.keyring.flow {
        flow.verdict = Some(verdict);
        flow.picked = picked;
        flow.expires = TextEdit::new("31/3");
    }
}

pub(crate) fn refused() -> Trouble {
    Trouble::new(
        "HTTP 401. Azure DevOps refused the PAT for north-demo. It is wrong, expired, revoked, or made for another organization.",
        "Copy the PAT again, or create a new one for north-demo on the token page.",
    )
}

pub(crate) fn failed(s: &mut App) {
    trouble(s, &[("north-demo", Area::Code), ("river-demo", Area::Code), ("summit-demo", Area::Code), ("summit-demo", Area::Code)]);
}

pub(crate) fn trouble(s: &mut App, places: &[(&str, Area)]) {
    let mut shot = demo::snapshot();
    shot.work_items.retain(|i| !places.contains(&(i.org.as_str(), Area::Items)));
    shot.pull_requests.retain(|p| !places.contains(&(p.org.as_str(), Area::Code)));
    for (org, area) in places {
        let (what, scope) = if *area == Area::Items { ("work items", "Work Items") } else { ("pull requests", "Code") };
        let text = format!("DEMO: {org} {what} as alex.demo@example.com: 401. The token is wrong or expired, or it has no {scope} scope.");
        shot.errors.push(text.clone());
        shot.faults.push(Fault { org: (*org).into(), account: "alex.demo@example.com".into(), area: *area, refused: true, text });
    }
    s.receive(shot);
}

pub(crate) fn select(s: &mut App, kind: Fidelity) {
    if let Some(index) = s.visible.iter().copied().find(|&i| fidelity(&s.items[i].description_html) == kind && s.items[i].state == "Active")
    {
        s.select_item(index);
    }
}

pub(crate) fn item(s: &mut App, kind: Fidelity) {
    select(s, kind);
    reopen(s);
}

pub(crate) fn reopen(s: &mut App) {
    if let Some(index) = s.selected_index() {
        s.open_item(index);
    }
}

pub(crate) fn long(s: &mut App) {
    select(s, Fidelity::Editable);
    let Some(index) = s.selected_index() else {
        return;
    };
    let line = |n: usize| format!("DEMO line {n}. The list keeps its filter, its order and the selected row when a save fails.");
    let old: Vec<String> = (1..=24).map(line).collect();
    let mut new = old.clone();
    new[3] = new[3].replace("a save fails", "the save or the network fails");
    new.remove(11);
    new.push("DEMO: tell the user what was kept.".into());
    s.items[index].description_html = xtstack_kit::html_blocks::from_plain(&old.join("\n"));
    s.forms.clear();
    s.selected = None;
    s.select_item(index);
    if let Some(draft) = &mut s.draft {
        draft.state = "New".into();
        draft.remaining = TextEdit::new("6");
        draft.description.set(&xtstack_kit::html_blocks::from_plain(&new.join("\n")));
        draft.title = TextEdit::new(format!("{} and in the monthly report for every school admin", draft.title.text));
        let criteria = draft.criteria.html().replace("an entry", "the first entry");
        draft.criteria.set(&criteria);
    }
}

pub(crate) fn search(s: &mut App, query: &str) {
    s.search = TextEdit::new(query);
    s.refilter();
}

pub(crate) fn edited(s: &mut App) {
    select(s, Fidelity::Editable);
    if let Some(draft) = &mut s.draft {
        draft.state = "New".into();
        draft.remaining = TextEdit::new("6");
        let description = format!("{}<div>DEMO: keep the filter too.</div>", draft.description.html());
        draft.description.set(&description);
    }
}

pub(crate) fn conflict(s: &mut App) {
    let Some(index) = s.selected_index() else {
        return;
    };
    let mut server = s.items[index].clone();
    server.rev += 1;
    server.title = format!("{} and tablets", server.title);
    server.remaining_work = Hours::new(9.0);
    s.server.insert(s.item_key(index), server);
}

pub(crate) fn open(s: &mut App) {
    s.go(Screen::PrList);
    if let Some(&index) = s.pr_visible.first() {
        let key = s.pr_key(index);
        s.open_pr_key(&key);
        s.show_page(PrPage::Files);
    }
}

pub(crate) fn line(file: usize, line: u32) -> Target {
    Target::Lines(LineRange::line(file, LineRef::new(Side::New, line)))
}

pub(crate) fn drafted(s: &mut App) {
    open(s);
    let path = |s: &App, i: usize| s.detail.as_ref().map(|d| d.files[i].path.clone()).unwrap_or_default();
    s.drafts = vec![
        DraftComment {
            id: 1,
            target: line(0, 20),
            path: path(s, 0),
            line: Some(20),
            body: "DEMO: is this limit right?".into(),
            quote: String::new(),
            lost: false,
        },
        DraftComment {
            id: 2,
            target: Target::Reply(1),
            path: path(s, 1),
            line: Some(20),
            body: "DEMO: thanks, that works for me.".into(),
            quote: String::new(),
            lost: false,
        },
    ];
    s.vote = Vote::ApprovedWithSuggestions;
    s.annotate();
}

/// Runs of the agents that report nothing: one is open, one is done and one failed.
pub(crate) fn runs_of_other_agents(s: &mut App) {
    tracked_runs(s);
    s.runs.list.truncate(3);
    let states = [(RunAgent::Codex, RunState::Running), (RunAgent::Dsh, RunState::Finished), (RunAgent::Dsh, RunState::Broken)];
    for (run, (agent, state)) in s.runs.list.iter_mut().zip(states) {
        (run.agent, run.state, run.step) = (agent, state, None);
    }
}

/// Runs of three holders side by side. One of the holders does not answer.
pub(crate) fn runs_of_other_holders(s: &mut App) {
    tracked_runs(s);
    s.runs.list.truncate(3);
    let states = [(Multiplexer::Rex, RunState::Working), (Multiplexer::Hc, RunState::YourTurn), (Multiplexer::Terminal, RunState::Running)];
    for (run, (holder, state)) in s.runs.list.iter_mut().zip(states) {
        (run.holder, run.state) = (holder, state);
    }
    s.runs.trouble = vec![(Multiplexer::Hc, "cannot start core".into())];
}

/// One run in each state that asks for something different.
pub(crate) fn tracked_runs(s: &mut App) {
    let steps: [(RunState, Option<&str>); 4] = [
        (RunState::NeedsYou(Wait::Question), Some("02")),
        (RunState::Working, Some("04")),
        (RunState::Starting, None),
        (RunState::Ended, Some("05")),
    ];
    let now = s.now();
    s.runs.list = s
        .items
        .iter()
        .take(steps.len())
        .zip(steps)
        .map(|(item, (state, step))| {
            let subject = item_subject(item);
            let kind = TaskKind::fit(std::slice::from_ref(&subject));
            let mut run = demo_run(Job::new(kind, vec![subject], ""), Multiplexer::Rex, now - 25 * 60_000);
            (run.state, run.step, run.seen) = (state, step.map(str::to_owned), state != RunState::Starting);
            run
        })
        .collect();
}

/// Tabs on all four services, and with `many` more than the strip can show.
pub(crate) fn tabs(s: &mut App, many: bool) {
    demo_services::add(s, many);
    for id in ["north-demo/Orchard", "river-demo/Lantern"] {
        s.choose_project(id);
    }
    for spot in [HARBOUR, SIGNAL, WEB] {
        s.choose_project(&id_of(spot));
    }
    if many {
        demo_services::more().for_each(|id| s.choose_project(&id));
    }
}
