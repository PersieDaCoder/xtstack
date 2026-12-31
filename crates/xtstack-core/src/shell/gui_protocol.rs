//! What `xtstack gui` and the running app say to each other: one request line, one reply line.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// The longest a command waits for its data, in seconds.
pub const WAIT_SECS: u64 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Place {
    Home,
    Work,
    Sprint,
    Query,
    Prs,
    Board,
    Repos,
    Runs,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PrTab {
    Mine,
    Active,
    Completed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Page {
    Overview,
    Files,
    Activity,
}

/// One move of the window. Every act only changes what is on the screen.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Act {
    State,
    Show(Place),
    Tab(PrTab),
    /// An ID or a URL.
    OpenItem(String),
    OpenPr(String),
    Select(u32),
    Sort {
        column: String,
        down: bool,
    },
    /// Facet and value pairs. The values of one facet replace what it had.
    Filter(Vec<(String, String)>),
    ClearFilters,
    Search(String),
    /// `org/project`, a project name, or `all`.
    Project(String),
    Back,
    Page(Page),
    File {
        path: String,
        line: Option<u32>,
    },
    Thread(u32),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ask {
    pub act: Act,
    /// Reply when the data is on the screen, not at once.
    pub wait: bool,
    /// Bring the window to the front.
    pub focus: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Reply {
    Ok(Box<View>),
    Error(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    pub org: String,
    pub id: u32,
    pub title: String,
    pub state: String,
    /// Depth below the parent row, in Sprint and Query.
    pub depth: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenPr {
    pub org: String,
    pub repo: String,
    pub id: u32,
    pub title: String,
    pub page: String,
    pub file: Option<String>,
    pub thread: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sorted {
    pub column: String,
    pub desc: bool,
}

/// What the window shows after an act.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct View {
    pub screen: String,
    /// `None` is all projects.
    pub project: Option<String>,
    pub loading: bool,
    /// Something the caller must know, such as a missing project or a failed read.
    pub message: Option<String>,
    pub dialog: bool,
    pub tab: Option<String>,
    pub item: Option<Line>,
    pub pr: Option<OpenPr>,
    pub selected: Option<u32>,
    pub sort: Option<Sorted>,
    pub search: String,
    pub filters: BTreeMap<String, Vec<String>>,
    /// Rows in the list. `rows` holds the first ones.
    pub count: usize,
    pub rows: Vec<Line>,
}
