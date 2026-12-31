//! The runs of the tasks: the list and the looks at Rex. `start_task_state.rs` starts them.
//! The rules for what XTStack may do with an agent are in `docs/run-tracker.md`.

use std::sync::Arc;
use std::time::Duration;

use rune::{TextEdit, Tx};
use xtstack_core::runs::run_model::{MAX_OPEN, Run, RunAsk, RunReply, RunState};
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
    /// The folder of the workspace, or why a run cannot start. `None`: not checked yet.
    pub ready: Option<Result<String, String>>,
    /// Why the last look failed.
    pub trouble: Option<String>,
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

    /// Asks if a run can start with the folder of the settings.
    pub fn check_runs(&mut self) {
        self.runs.ready = None;
        let folder = self.dash.settings.runs.folder.clone();
        if !self.ask_runs(RunAsk::Check { folder }) && self.mode == Mode::Demo {
            self.runs.ready = Some(Ok("~/coding/SXP".into()));
        }
    }

    pub fn receive_runs(&mut self, reply: RunReply, tx: &mut Tx) {
        match reply {
            RunReply::Checked(ready) => self.runs.ready = Some(ready),
            RunReply::Started(made, error) => self.runs_started(made, error, tx),
            RunReply::Looked(sights) => {
                self.runs.looking = false;
                self.runs.next = self.now() + if self.is_away() { LOOK_AWAY } else { LOOK_EVERY };
                match sights {
                    Ok(sights) => {
                        self.runs.trouble = None;
                        let mut changed = false;
                        for sight in sights {
                            // A run that was removed while the look ran has no place here.
                            let Some(run) = self.runs.list.iter_mut().find(|run| run.block == sight.block) else { continue };
                            let seen = run.seen || sight.state == RunState::Working;
                            let step = sight.step.or_else(|| run.step.clone());
                            changed |= (run.state, run.seen, &run.step) != (sight.state, seen, &step);
                            (run.state, run.seen, run.step) = (sight.state, seen, step);
                        }
                        // A session that is gone has nothing to show or to answer.
                        self.drop_closed_runs();
                        if changed {
                            self.keep_runs();
                        }
                    }
                    Err(error) => self.runs.trouble = Some(error),
                }
            }
            RunReply::Shown(Ok(())) => {}
            RunReply::Shown(Err(error)) => self.notice = Some(error),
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

    /// Shows the session in Rex. The user answers the agent there.
    pub fn show_run(&mut self, block: &str) {
        let Some(run) = self.runs.list.iter().find(|run| run.block == block) else { return };
        let ask = RunAsk::Show { session: run.session.clone(), label: run.label.clone() };
        if !self.ask_runs(ask) {
            self.notice = Some("DEMO: there is no Rex session.".into());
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

    /// Stops the tracking. The session in Rex stays as it is.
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

    pub(crate) fn run_folder_edit(&self) -> TextEdit {
        TextEdit::new(self.dash.settings.runs.folder.clone())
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
