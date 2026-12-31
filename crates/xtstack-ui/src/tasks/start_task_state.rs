//! The start of a task: what is selected in a table, and the dialog that opens the sessions.
//! A screen that wants a task calls `open_task` with its subjects.

use rune::{TextEdit, Tx};
use xtstack_core::model::{PrStatus, PullRequest, WorkItem};
use xtstack_core::runs::run_model::{Job, MAX_OPEN, Run, RunAsk, RunReply};
use xtstack_core::tasks::task_prompts::{Subject, TaskKind};

use crate::app::{App, Screen, key_of};
use crate::pull_requests::pr_filter_state::key_for;

/// Rows that one click on the box in the header can select.
const ALL_LIMIT: usize = 200;

pub struct TaskForm {
    pub kind: TaskKind,
    pub subjects: Vec<Subject>,
    /// One session for each subject. Off: one session for all.
    pub each: bool,
    /// What the user adds to the prompt.
    pub extra: TextEdit,
    pub show_prompt: bool,
    /// Subjects that are not here, because an open run has them.
    pub in_runs: usize,
    pub busy: bool,
    pub error: Option<String>,
}

impl TaskForm {
    pub fn jobs(&self, room: usize) -> Vec<Job> {
        let extra = &self.extra.text;
        if self.each {
            self.subjects.iter().take(room).map(|s| Job::new(self.kind, vec![s.clone()], extra)).collect()
        } else {
            vec![Job::new(self.kind, self.subjects.clone(), extra)]
        }
    }
}

pub fn item_subject(item: &WorkItem) -> Subject {
    Subject {
        org: item.org.clone(),
        project: item.project.clone(),
        repo: None,
        id: item.id,
        kind: item.kind.clone(),
        title: item.title.clone(),
    }
}

pub fn pr_subject(pr: &PullRequest) -> Subject {
    Subject {
        org: pr.org.clone(),
        project: pr.project.clone(),
        repo: Some(pr.repo.clone()),
        id: pr.id,
        kind: String::new(),
        title: pr.title.clone(),
    }
}

pub(crate) fn demo_run(job: Job, now: i64) -> Run {
    let label = job.label();
    let org = job.subjects.first().map(|s| s.org.clone()).unwrap_or_default();
    job.started(format!("session:{label}"), format!("block:{org}/{label}"), now)
}

impl App {
    pub fn flip_pr_mark(&mut self, key: &str) {
        let active = self.prs.iter().any(|pr| pr.status == PrStatus::Active && key_for(pr) == key);
        if !self.pr_marked.remove(key) && active {
            self.pr_marked.insert(key.to_owned());
        }
    }

    /// The keys of the listed rows that a box can select.
    fn markable(&self, home: Screen) -> Vec<String> {
        if home == Screen::PrList {
            let active = self.pr_visible.iter().filter(|&&i| self.prs[i].status == PrStatus::Active);
            return active.take(ALL_LIMIT).map(|&i| self.pr_key(i)).collect();
        }
        (0..self.rows_in(home).min(ALL_LIMIT)).map(|at| self.item_key(self.row_in(home, at))).collect()
    }

    fn marks_of(&mut self, home: Screen) -> &mut std::collections::BTreeSet<String> {
        if home == Screen::PrList { &mut self.pr_marked } else { &mut self.marked }
    }

    pub fn all_marked(&self, home: Screen) -> bool {
        let marks = if home == Screen::PrList { &self.pr_marked } else { &self.marked };
        let keys = if marks.is_empty() { Vec::new() } else { self.markable(home) };
        !keys.is_empty() && keys.iter().all(|key| marks.contains(key))
    }

    /// The box in the header of a table: selects the listed rows, or clears them.
    pub fn flip_all_marks(&mut self, home: Screen) {
        let (all, keys) = (self.all_marked(home), self.markable(home));
        let marks = self.marks_of(home);
        if all {
            marks.retain(|key| !keys.contains(key));
        } else {
            marks.extend(keys);
        }
    }

    /// What a task on this screen is about: the selected rows, or else the open or current one.
    pub fn task_subjects(&self) -> Vec<Subject> {
        let item = |key: &String| self.index_of(key).map(|i| item_subject(&self.items[i]));
        let pull = |pr: &PullRequest| (pr.status == PrStatus::Active).then(|| pr_subject(pr));
        match self.screen {
            Screen::Work | Screen::Sprint | Screen::Query if !self.marked.is_empty() => self.marked.iter().filter_map(item).collect(),
            Screen::Work | Screen::Sprint | Screen::Query | Screen::Item => self.selected.iter().filter_map(item).collect(),
            Screen::PrList => {
                let picked = self.picked_pr();
                let wanted =
                    |key: &String| if self.pr_marked.is_empty() { picked.as_ref() == Some(key) } else { self.pr_marked.contains(key) };
                self.prs.iter().filter(|pr| wanted(&key_for(pr))).filter_map(pull).collect()
            }
            Screen::PrReview => self.open_pr.iter().filter_map(pull).collect(),
            _ => Vec::new(),
        }
    }

    pub fn start_task_here(&mut self) {
        self.open_task(self.task_subjects());
    }

    /// Opens the dialog for these subjects. All are work items, or all are pull requests.
    pub fn open_task(&mut self, mut subjects: Vec<Subject>) {
        self.open_menu = None;
        let asked = subjects.len();
        subjects.retain(|s| !self.has_open_run(s));
        if subjects.is_empty() {
            self.notice = Some(if asked == 0 { "Select a row first." } else { "An open run has this already." }.into());
            return;
        }
        if self.run_room() == 0 {
            self.notice = Some(format!("{MAX_OPEN} runs are open. Close one in Rex, or remove it from Runs."));
            return;
        }
        self.runs.start = Some(TaskForm {
            kind: TaskKind::fit(&subjects),
            in_runs: asked - subjects.len(),
            subjects,
            each: false,
            extra: TextEdit::default(),
            show_prompt: false,
            busy: false,
            error: None,
        });
        self.check_runs();
    }

    pub fn close_task(&mut self, tx: &mut Tx) {
        self.runs.start = None;
        self.focus_screen(tx);
    }

    pub fn may_start_task(&self) -> bool {
        self.runs.start.as_ref().is_some_and(|form| !form.busy) && matches!(self.runs.ready, Some(Ok(_)))
    }

    pub fn confirm_task(&mut self, tx: &mut Tx) {
        if !self.may_start_task() {
            return;
        }
        let room = self.run_room();
        let Some(form) = &mut self.runs.start else { return };
        (form.busy, form.error) = (true, None);
        let jobs = form.jobs(room);
        let folder = self.dash.settings.runs.folder.clone();
        if self.ask_runs(RunAsk::Start { folder, jobs: jobs.clone() }) {
            return;
        }
        let now = self.now();
        let made = jobs.into_iter().map(|job| demo_run(job, now)).collect();
        self.receive_runs(RunReply::Started(made, None), tx);
        self.notice = Some("DEMO: no session was opened.".into());
    }

    /// Clears the box of a subject that has a run now.
    pub(crate) fn unmark(&mut self, subject: &Subject) {
        match &subject.repo {
            Some(repo) => self.pr_marked.remove(&format!("{}/{repo}/{}", subject.org, subject.id)),
            None => self.marked.remove(&key_of(&subject.org, subject.id)),
        };
    }
}
