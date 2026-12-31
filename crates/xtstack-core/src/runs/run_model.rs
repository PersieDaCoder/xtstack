//! A run: one task on one or more work items or pull requests, in its own terminal session.
//!
//! The user confirms each start. XTStack then opens the agent with the task as its first prompt.
//! It sends nothing after that, never answers the agent and never reads its text. See
//! `docs/run-tracker.md` before you change this.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::tasks::task_prompts::{Subject, TaskKind};

/// Runs that may be open at the same time.
pub const MAX_OPEN: usize = 3;

/// What holds the terminal session of a run. XTStack never turns on Rex or `hc` by itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Multiplexer {
    /// The terminal app of the system. It needs nothing else.
    #[default]
    Terminal,
    Rex,
    /// `hc`, the core of Herdr.
    Hc,
}

impl Multiplexer {
    pub const ALL: [Multiplexer; 3] = [Multiplexer::Terminal, Multiplexer::Rex, Multiplexer::Hc];

    pub fn name(self) -> &'static str {
        match self {
            Multiplexer::Terminal => "Terminal",
            Multiplexer::Rex => "Rex",
            Multiplexer::Hc => "Herdr",
        }
    }

    /// The button that shows a session.
    pub fn open_name(self) -> &'static str {
        match self {
            Multiplexer::Terminal => "Open Terminal",
            Multiplexer::Rex => "Open in Rex",
            Multiplexer::Hc => "Open in Herdr",
        }
    }

    /// An agent can report its state to it.
    pub fn hears_agents(self) -> bool {
        self != Multiplexer::Terminal
    }

    /// Why nothing starts. The user must choose another one: XTStack does not do it silently.
    pub fn refusal(self, why: &str) -> String {
        if self == Multiplexer::Terminal { why.to_owned() } else { format!("{why} Choose Terminal in Settings, Tasks.") }
    }

    /// A run that was saved before there were others is in Rex.
    fn before() -> Multiplexer {
        Multiplexer::Rex
    }
}

/// The agent that does the task.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RunAgent {
    #[default]
    ClaudeCode,
    Codex,
    Agy,
    Dsh,
}

impl RunAgent {
    pub const ALL: [RunAgent; 4] = [RunAgent::ClaudeCode, RunAgent::Codex, RunAgent::Agy, RunAgent::Dsh];

    pub fn name(self) -> &'static str {
        match self {
            RunAgent::ClaudeCode => "Claude Code",
            RunAgent::Codex => "Codex",
            RunAgent::Agy => "agy",
            RunAgent::Dsh => "dsh",
        }
    }

    pub fn command(self) -> &'static str {
        match self {
            RunAgent::ClaudeCode => "claude",
            RunAgent::Codex => "codex",
            RunAgent::Agy => "agy",
            RunAgent::Dsh => "dsh",
        }
    }

    /// What follows the command. The prompt is one argument, and never looks like an option.
    pub fn arguments(self, prompt: &str) -> Vec<String> {
        let prompt = if prompt.starts_with('-') { format!(" {prompt}") } else { prompt.to_owned() };
        match self {
            RunAgent::ClaudeCode | RunAgent::Codex => vec![prompt],
            RunAgent::Agy => vec!["--prompt-interactive".to_owned(), prompt],
            RunAgent::Dsh => vec!["headless".to_owned(), prompt],
        }
    }

    /// After the task the agent waits for the next message. `false`: it exits.
    pub fn stays_open(self) -> bool {
        self != RunAgent::Dsh
    }

    /// What the user must know before a start.
    pub fn advice(self) -> Option<&'static str> {
        match self {
            RunAgent::ClaudeCode | RunAgent::Agy => None,
            RunAgent::Codex => Some("Codex does not report what it does. Look in its session if it needs you."),
            RunAgent::Dsh => Some("dsh does the task once and exits. You cannot answer it. The result stays in its session."),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RunSettings {
    pub multiplexer: Multiplexer,
    pub agent: RunAgent,
    /// Where the agents start for a project without its own folder and without a clone.
    pub folder: String,
    /// The folder of each project, by `org/project`.
    pub folders: BTreeMap<String, String>,
}

impl RunSettings {
    /// The folder that the user set for this project. Empty: it has none of its own.
    pub fn folder_of(&self, org: &str, project: &str) -> &str {
        let id = format!("{org}/{project}");
        let own = self.folders.iter().find(|(key, folder)| key.eq_ignore_ascii_case(&id) && !folder.trim().is_empty());
        own.map_or("", |(_, folder)| folder.as_str())
    }

    /// Without text, the project has no folder of its own.
    pub fn set_folder(&mut self, id: &str, folder: &str) {
        self.folders.retain(|key, _| !key.eq_ignore_ascii_case(id));
        if !folder.trim().is_empty() {
            self.folders.insert(id.to_owned(), folder.trim().to_owned());
        }
    }
}

/// A project that needs a folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunPlace {
    pub org: String,
    pub project: String,
    /// The repository of the pull requests, when all are in one.
    pub repo: Option<String>,
    /// From the settings. Empty: look for it.
    pub folder: String,
    /// From the settings, for a project that has no folder and no clone.
    pub other_folder: String,
}

/// What a blocked agent waits for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Wait {
    Permission,
    Question,
    SignIn,
    Other,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RunState {
    /// The agent starts and has not worked yet.
    #[default]
    Starting,
    Working,
    /// The agent is open, and does not report what it does.
    Running,
    NeedsYou(Wait),
    /// The agent stopped and can take the next message.
    YourTurn,
    Failed,
    /// An agent that exits after its task is done. The result is in its session.
    Finished,
    /// The same agent stopped with an error.
    Broken,
    /// The agent is closed. Its session is still there.
    Ended,
    /// The session is gone.
    Closed,
}

impl RunState {
    pub fn name(self) -> &'static str {
        match self {
            RunState::Starting => "Starting",
            RunState::Working => "Working",
            RunState::Running => "Running",
            RunState::NeedsYou(Wait::Permission) => "Needs a permission",
            RunState::NeedsYou(Wait::Question) => "Has a question",
            RunState::NeedsYou(Wait::SignIn) => "Needs a sign-in",
            RunState::NeedsYou(Wait::Other) => "Needs you",
            RunState::YourTurn => "Your turn",
            RunState::Failed => "Error",
            RunState::Finished => "Finished",
            RunState::Broken => "Stopped with an error",
            RunState::Ended => "Agent closed",
            RunState::Closed => "Session closed",
        }
    }

    pub fn waits_for_user(self) -> bool {
        matches!(self, RunState::NeedsYou(_) | RunState::YourTurn | RunState::Failed | RunState::Finished | RunState::Broken)
    }

    pub fn is_open(self) -> bool {
        !matches!(self, RunState::Finished | RunState::Broken | RunState::Ended | RunState::Closed)
    }
}

/// The steps of xt-build, by the name in its step file.
pub const STEPS: [(&str, &str); 5] = [("01", "Clarify"), ("02", "Plan"), ("03", "Implement"), ("04", "Review"), ("05", "Present")];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Run {
    pub kind: TaskKind,
    #[serde(default)]
    pub agent: RunAgent,
    #[serde(default = "Multiplexer::before")]
    pub holder: Multiplexer,
    /// At least one.
    pub subjects: Vec<Subject>,
    pub session: String,
    /// The terminal in the session. It names the run.
    pub block: String,
    pub label: String,
    /// Milliseconds since 1970.
    pub started: i64,
    #[serde(default)]
    pub state: RunState,
    /// The newest step that xt-build wrote: `02` to `05`, or `oneshot`.
    #[serde(default)]
    pub step: Option<String>,
    /// The agent worked at least once.
    #[serde(default)]
    pub seen: bool,
}

impl Run {
    /// The first subject, and how many more there are.
    pub fn title(&self) -> String {
        let first = self.subjects.first().map(|s| format!("{} {}", s.name(), s.title)).unwrap_or_default();
        match self.subjects.len() {
            0 | 1 => first,
            many => format!("{first} and {} more", many - 1),
        }
    }

    /// The position in [`STEPS`], from 1.
    pub fn step_number(&self) -> Option<usize> {
        STEPS.iter().position(|(key, _)| self.step.as_deref() == Some(*key)).map(|at| at + 1)
    }

    pub fn step_line(&self) -> Option<String> {
        match (self.step_number(), self.step.as_deref()) {
            (Some(number), _) => Some(format!("Step {number} of {}: {}", STEPS.len(), STEPS[number - 1].1)),
            (None, Some("oneshot")) => Some("One step: implement, review and present".into()),
            _ => None,
        }
    }
}

/// One session to open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Job {
    pub kind: TaskKind,
    pub subjects: Vec<Subject>,
    pub prompt: String,
    pub agent: RunAgent,
    pub multiplexer: Multiplexer,
    /// From the settings. Empty: XTStack looks for it.
    pub folder: String,
    /// From the settings, for a project that has no folder and no clone.
    pub other_folder: String,
}

impl Job {
    pub fn new(kind: TaskKind, subjects: Vec<Subject>, extra: &str) -> Job {
        let prompt = kind.prompt(&subjects, extra);
        let (agent, multiplexer) = (RunAgent::default(), Multiplexer::default());
        Job { kind, subjects, prompt, agent, multiplexer, folder: String::new(), other_folder: String::new() }
    }

    pub fn with(self, agent: RunAgent, settings: &RunSettings) -> Job {
        let folder = self.subjects.first().map(|s| settings.folder_of(&s.org, &s.project).to_owned()).unwrap_or_default();
        Job { agent, multiplexer: settings.multiplexer, folder, other_folder: settings.folder.clone(), ..self }
    }

    /// The project of the first subject. The subjects of a job are in one project.
    pub fn place(&self) -> RunPlace {
        let (folder, other_folder) = (self.folder.clone(), self.other_folder.clone());
        let Some(first) = self.subjects.first() else { return RunPlace { folder, other_folder, ..RunPlace::default() } };
        RunPlace {
            org: first.org.clone(),
            project: first.project.clone(),
            repo: first.repo.clone().filter(|_| self.subjects.iter().all(|s| s.repo == first.repo)),
            folder,
            other_folder,
        }
    }

    /// The name of the session.
    pub fn label(&self) -> String {
        let first = self.subjects.first().map_or(0, |s| s.id);
        match self.subjects.len() {
            0 | 1 => format!("{}-{first}", self.kind.key()),
            many => format!("{}-{first}-and-{}-more", self.kind.key(), many - 1),
        }
    }

    pub fn started(self, holder: Multiplexer, session: String, block: String, now: i64) -> Run {
        let label = self.label();
        let (kind, agent, subjects) = (self.kind, self.agent, self.subjects);
        let state = RunState::Starting;
        Run { kind, agent, holder, subjects, session, block, label, started: now, state, step: None, seen: false }
    }
}

/// What one look at a run found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sight {
    pub block: String,
    pub state: RunState,
    pub step: Option<String>,
}

pub enum RunAsk {
    /// Are the multiplexer and the agent here, and where does each project start?
    Check {
        ticket: u32,
        multiplexer: Multiplexer,
        agent: RunAgent,
        places: Vec<RunPlace>,
    },
    Start(Vec<Job>),
    Look(Vec<Run>),
    /// Show the session in the app of its holder.
    Show(Run),
}

/// The folder of each place that was asked for, or why it has none.
pub type Folders = Vec<Result<String, String>>;

/// The answer to [`RunAsk::Check`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ready {
    /// What holds a new session, or why nothing can.
    pub holder: Result<Multiplexer, String>,
    /// `Err`: the agent cannot start anywhere.
    pub folders: Result<Folders, String>,
    /// Those that cannot be chosen now, and why.
    pub missing: Vec<(Multiplexer, String)>,
}

/// One look at the runs of one holder. The trouble of one holder does not hide the others.
pub struct Looked {
    pub holder: Multiplexer,
    pub sights: Result<Vec<Sight>, String>,
}

pub enum RunReply {
    /// With the ticket of the question, because a later one can be answered first.
    Checked(u32, Ready),
    /// The runs that are open now, and the first error.
    Started(Vec<Run>, Option<String>),
    /// For each holder that has a run.
    Looked(Vec<Looked>),
    Shown(Result<(), String>),
}
