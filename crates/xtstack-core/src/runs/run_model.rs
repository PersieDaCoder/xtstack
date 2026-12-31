//! A run: one task on one or more work items or pull requests, in its own terminal session.
//!
//! The user confirms each start. XTStack then opens the agent with the task as its first prompt.
//! It sends nothing after that, never answers the agent and never reads its text. See
//! `docs/run-tracker.md` before you change this.

use serde::{Deserialize, Serialize};

use crate::tasks::task_prompts::{Subject, TaskKind};

/// Runs that may be open at the same time.
pub const MAX_OPEN: usize = 3;

/// The program that holds the terminal sessions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Multiplexer {
    #[default]
    Rex,
}

/// The agent that does the task.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RunAgent {
    #[default]
    ClaudeCode,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RunSettings {
    pub multiplexer: Multiplexer,
    pub agent: RunAgent,
    /// The folder where the agents start. Empty: XTStack looks for SXP.
    pub folder: String,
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
    NeedsYou(Wait),
    /// The agent stopped and can take the next message.
    YourTurn,
    Failed,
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
            RunState::NeedsYou(Wait::Permission) => "Needs a permission",
            RunState::NeedsYou(Wait::Question) => "Has a question",
            RunState::NeedsYou(Wait::SignIn) => "Needs a sign-in",
            RunState::NeedsYou(Wait::Other) => "Needs you",
            RunState::YourTurn => "Your turn",
            RunState::Failed => "Error",
            RunState::Ended => "Agent closed",
            RunState::Closed => "Session closed",
        }
    }

    pub fn waits_for_user(self) -> bool {
        matches!(self, RunState::NeedsYou(_) | RunState::YourTurn | RunState::Failed)
    }

    pub fn is_open(self) -> bool {
        !matches!(self, RunState::Ended | RunState::Closed)
    }
}

/// The steps of xt-build, by the name in its step file.
pub const STEPS: [(&str, &str); 5] = [("01", "Clarify"), ("02", "Plan"), ("03", "Implement"), ("04", "Review"), ("05", "Present")];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Run {
    pub kind: TaskKind,
    /// At least one.
    pub subjects: Vec<Subject>,
    pub session: String,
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
        let first = self.subjects.first().map(|s| format!("{} {}", s.id, s.title)).unwrap_or_default();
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
}

impl Job {
    pub fn new(kind: TaskKind, subjects: Vec<Subject>, extra: &str) -> Job {
        let prompt = kind.prompt(&subjects, extra);
        Job { kind, subjects, prompt }
    }

    /// The name of the session.
    pub fn label(&self) -> String {
        let first = self.subjects.first().map_or(0, |s| s.id);
        match self.subjects.len() {
            0 | 1 => format!("{}-{first}", self.kind.key()),
            many => format!("{}-{first}-and-{}-more", self.kind.key(), many - 1),
        }
    }

    pub fn started(self, session: String, block: String, now: i64) -> Run {
        let label = self.label();
        let (kind, subjects) = (self.kind, self.subjects);
        Run { kind, subjects, session, block, label, started: now, state: RunState::Starting, step: None, seen: false }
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
    /// Is the multiplexer here, and is this a workspace?
    Check {
        folder: String,
    },
    Start {
        folder: String,
        jobs: Vec<Job>,
    },
    Look(Vec<Run>),
    /// Show the session in the app of the multiplexer.
    Show {
        session: String,
        label: String,
    },
}

pub enum RunReply {
    /// The folder of the workspace.
    Checked(Result<String, String>),
    /// The runs that are open now, and the first error.
    Started(Vec<Run>, Option<String>),
    Looked(Result<Vec<Sight>, String>),
    Shown(Result<(), String>),
}
