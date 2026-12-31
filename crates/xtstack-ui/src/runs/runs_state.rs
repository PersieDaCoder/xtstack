//! The runs of the tasks: the list and the looks at their sessions. `start_task_state.rs` starts them.
//! The rules for what XTStack may do with an agent are in `docs/run-tracker.md`.

use std::sync::Arc;
use std::time::Duration;

use rune::{TextEdit, Tx};
use xtstack_core::runs::run_model::{
    Folders, Job, Looked, MAX_OPEN, Multiplexer, Ready, Run, RunAgent, RunAsk, RunPlace, RunReply, RunSettings, RunState,
};
use xtstack_core::tasks::task_prompts::{Subject, TaskKind};

use crate::app::{App, Mode, Screen, key_of};
use crate::home::home_state::Keep;
use crate::tasks::start_task_state::TaskForm;
use crate::widgets::bot_icons::BotKind;

pub type RunSender = Arc<dyn Fn(RunAsk) + Send + Sync>;

const LOOK_EVERY: i64 = 3_000;
const LOOK_AWAY: i64 = 10_000;

#[derive(Default)]
pub struct Runs {
    /// The newest first.
    pub list: Vec<Run>,
    pub sender: Option<RunSender>,
    pub start: Option<TaskForm>,
    /// What holds a new session, and the folder of each place in `places`. `None`: not checked yet.
    pub ready: Option<Ready>,
    pub places: Vec<RunPlace>,
    agent: RunAgent,
    multiplexer: Multiplexer,
    ticket: u32,
    /// Why the last look at a holder failed.
    pub trouble: Vec<(Multiplexer, String)>,
    looking: bool,
    next: i64,
}

pub fn bot_of_run(run: &Run) -> BotKind {
    match run.kind {
        TaskKind::BuildFeature => BotKind::Builder,
        TaskKind::FixBug => BotKind::Fixer,
        TaskKind::Refactor => BotKind::Planner,
        TaskKind::Resolve => BotKind::Replier,
    }
}

fn run_place(settings: &RunSettings, org: &str, project: &str) -> RunPlace {
    RunPlace {
        org: org.to_owned(),
        project: project.to_owned(),
        repo: None,
        folder: settings.folder_of(org, project).to_owned(),
        other_folder: settings.folder.clone(),
    }
}

impl App {
    pub fn open_runs(&self) -> usize {
        self.runs.list.iter().filter(|run| run.state.is_open()).count()
    }

    /// Runs that may still open.
    pub fn run_room(&self) -> usize {
        MAX_OPEN.saturating_sub(self.open_runs())
    }

    pub(crate) fn has_open_run(&self, subject: &Subject) -> bool {
        self.runs.list.iter().any(|run| run.state.is_open() && run.subjects.iter().any(|s| s.is(subject)))
    }

    pub(crate) fn ask_runs(&self, ask: RunAsk) -> bool {
        self.runs.sender.as_ref().inspect(|send| send(ask)).is_some()
    }

    /// Asks if a run can start, and in which folders: those of the dialog, or those of all projects.
    pub fn check_runs(&mut self) {
        let settings = &self.dash.settings.runs;
        let multiplexer = settings.multiplexer;
        let (agent, places) = match &self.runs.start {
            Some(form) => (form.agent, form.jobs(usize::MAX, settings).iter().map(Job::place).collect::<Vec<_>>()),
            None => (settings.agent, self.projects.iter().map(|p| run_place(settings, &p.org, &p.project)).collect()),
        };
        let mut known: Vec<RunPlace> = Vec::new();
        for place in places {
            if !known.contains(&place) {
                known.push(place);
            }
        }
        let places = known;
        // While the user types a folder, the last answer stays until the next one.
        let same = |a: &RunPlace, b: &RunPlace| (&a.org, &a.project, &a.repo) == (&b.org, &b.project, &b.repo);
        let asked = &self.runs.places;
        let chosen = (self.runs.agent, self.runs.multiplexer) == (agent, multiplexer);
        if !chosen || asked.len() != places.len() || !asked.iter().zip(&places).all(|(a, b)| same(a, b)) {
            self.runs.ready = None;
        }
        self.runs.ticket = self.runs.ticket.wrapping_add(1);
        (self.runs.agent, self.runs.multiplexer, self.runs.places) = (agent, multiplexer, places.clone());
        let count = places.len();
        if !self.ask_runs(RunAsk::Check { ticket: self.runs.ticket, multiplexer, agent, places }) && self.mode == Mode::Demo {
            let folders = Ok(vec![Ok("~/coding/SXP".into()); count]);
            self.runs.ready = Some(Ready { holder: Ok(multiplexer), folders, missing: Vec::new() });
        }
    }

    /// Why no run can start with these places. `None` also while the answer is not here.
    pub fn run_problem(&self) -> Option<&str> {
        let ready = self.runs.ready.as_ref()?;
        match (&ready.holder, &ready.folders) {
            (Err(error), _) | (_, Err(error)) => Some(error),
            (Ok(_), Ok(folders)) => folders.iter().find_map(|folder| folder.as_ref().err().map(String::as_str)),
        }
    }

    /// What would hold a new session. `None` also while the answer is not here.
    pub fn run_holder(&self) -> Option<Multiplexer> {
        self.runs.ready.as_ref()?.holder.as_ref().ok().copied()
    }

    /// The folder of each place in `places`.
    pub fn run_folders(&self) -> Option<&Folders> {
        self.runs.ready.as_ref()?.folders.as_ref().ok()
    }

    /// Why this multiplexer cannot be chosen. `None` also while the answer is not here.
    pub fn missing(&self, multiplexer: Multiplexer) -> Option<&str> {
        let missing = &self.runs.ready.as_ref()?.missing;
        missing.iter().find(|(one, _)| *one == multiplexer).map(|(_, why)| why.as_str())
    }

    pub fn choose_multiplexer(&mut self, multiplexer: Multiplexer) {
        self.dash.settings.runs.multiplexer = multiplexer;
        self.keep_settings();
        self.check_runs();
    }

    pub fn choose_run_agent(&mut self, agent: RunAgent) {
        self.dash.settings.runs.agent = agent;
        self.keep_settings();
        self.check_runs();
    }

    pub fn receive_runs(&mut self, reply: RunReply, tx: &mut Tx) {
        match reply {
            RunReply::Checked(ticket, ready) if ticket == self.runs.ticket => self.runs.ready = Some(ready),
            RunReply::Checked(..) => {}
            RunReply::Started(made, error) => self.runs_started(made, error, tx),
            RunReply::Looked(looks) => self.runs_looked(looks),
            RunReply::Shown(Ok(())) => {}
            RunReply::Shown(Err(error)) => self.notice = Some(error),
        }
    }

    fn runs_looked(&mut self, looks: Vec<Looked>) {
        self.runs.looking = false;
        self.runs.next = self.now() + if self.is_away() { LOOK_AWAY } else { LOOK_EVERY };
        self.runs.trouble.clear();
        let mut changed = false;
        for Looked { holder, sights } in looks {
            let sights = match sights {
                Ok(sights) => sights,
                Err(error) => {
                    self.runs.trouble.push((holder, error));
                    continue;
                }
            };
            for sight in sights {
                // A run that was removed while the look ran has no place here.
                let here = self.runs.list.iter_mut().find(|run| run.holder == holder && run.block == sight.block);
                let Some(run) = here else { continue };
                let seen = run.seen || sight.state == RunState::Working;
                let step = sight.step.or_else(|| run.step.clone());
                changed |= (run.state, run.seen, &run.step) != (sight.state, seen, &step);
                (run.state, run.seen, run.step) = (sight.state, seen, step);
            }
        }
        // A session that is gone has nothing to show or to answer.
        self.drop_closed_runs();
        if changed {
            self.keep_runs();
        }
    }

    fn runs_started(&mut self, made: Vec<Run>, error: Option<String>, tx: &mut Tx) {
        for run in made.into_iter().rev() {
            run.subjects.iter().for_each(|subject| self.unmark(subject));
            self.runs.list.insert(0, run);
        }
        self.runs.next = 0;
        self.keep_runs();
        if let Some(error) = error {
            // What started leaves the form, so a second try does not open it again.
            let mut form = self.runs.start.take();
            if let Some(form) = &mut form {
                form.subjects.retain(|subject| !self.has_open_run(subject));
                (form.busy, form.error) = (false, Some(error.clone()));
            }
            self.runs.start = form.filter(|form| !form.subjects.is_empty());
            if self.runs.start.is_some() {
                return;
            }
            self.notice = Some(error);
        }
        self.runs.start = None;
        self.show(Screen::Runs, tx);
    }

    /// Shows the session in the app of its holder. The user answers the agent there.
    pub fn show_run(&mut self, block: &str) {
        let Some(run) = self.runs.list.iter().find(|run| run.block == block) else { return };
        if !self.ask_runs(RunAsk::Show(run.clone())) {
            self.notice = Some("DEMO: there is no session.".into());
        }
    }

    /// Opens a work item or a pull request of a run.
    pub fn open_subject(&mut self, subject: &Subject, tx: &mut Tx) {
        let found = match &subject.repo {
            Some(repo) => {
                let key = format!("{}/{repo}/{}", subject.org, subject.id);
                let here = (0..self.prs.len()).any(|i| self.pr_key(i) == key);
                if here {
                    self.go(Screen::PrList);
                    self.open_pr_key(&key);
                }
                here
            }
            None => {
                let key = key_of(&subject.org, subject.id);
                let here = self.index_of(&key).is_some();
                if here {
                    self.go(Screen::Work);
                    self.open_item_key(&key);
                }
                here
            }
        };
        if found {
            self.focus_screen(tx);
        } else {
            self.notice = Some(format!("{} is not in your lists now. Use Search to open it.", subject.id));
        }
    }

    pub(crate) fn drop_closed_runs(&mut self) {
        self.runs.list.retain(|run| run.state != RunState::Closed);
    }

    /// Stops the tracking. The session stays as it is.
    pub fn remove_run(&mut self, block: &str) {
        self.runs.list.retain(|run| run.block != block);
        self.keep_runs();
    }

    fn keep_runs(&self) {
        self.keep(Keep::Runs(self.runs.list.clone()));
    }

    pub fn edit_run_folder(&mut self) {
        let Some(form) = &self.settings else { return };
        let folder = form.run_folder.text.trim().to_owned();
        if folder != self.dash.settings.runs.folder {
            self.dash.settings.runs.folder = folder;
            self.keep_settings();
            self.check_runs();
        }
    }

    /// Keeps the folder that the user types for a project.
    pub fn edit_project_folder(&mut self, id: &str) {
        let typed = self.settings.as_ref().and_then(|form| form.project_folders.iter().find(|(key, _)| key == id));
        let Some((_, folder)) = typed else { return };
        let folder = folder.text.clone();
        self.dash.settings.runs.set_folder(id, &folder);
        self.keep_settings();
        self.check_runs();
    }

    pub(crate) fn run_folder_edit(&self) -> TextEdit {
        TextEdit::new(self.dash.settings.runs.folder.clone())
    }

    /// One field for each project. It is empty when the project has no folder of its own.
    pub(crate) fn project_folder_edits(&self) -> Vec<(String, TextEdit)> {
        let own = |id: &str| self.dash.settings.runs.folders.iter().find(|(key, _)| key.eq_ignore_ascii_case(id));
        let edit = |id: String| (id.clone(), TextEdit::new(own(&id).map(|(_, folder)| folder.clone()).unwrap_or_default()));
        self.projects.iter().map(|project| edit(project.id())).collect()
    }

    pub(crate) fn tick_runs(&mut self, tx: &mut Tx) {
        if self.runs.sender.is_none() || self.runs.looking || self.runs.list.is_empty() {
            return;
        }
        let left = self.runs.next - self.now();
        if left > 0 {
            tx.wake_after(Duration::from_millis(left as u64));
            return;
        }
        self.runs.looking = self.ask_runs(RunAsk::Look(self.runs.list.clone()));
    }
}
