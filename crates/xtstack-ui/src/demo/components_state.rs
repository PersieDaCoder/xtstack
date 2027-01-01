//! What the Components screen keeps: one small invented state for each component that needs one.

use std::collections::BTreeSet;
use std::sync::Arc;

use rune::{Image, ImageCache, TextEdit};
use xtstack_core::connectors::provider::Provider;
use xtstack_core::storage::saved_settings::TableDensity;
use xtstack_kit::base::diff::{DiffState, FileDiff};
use xtstack_kit::base::tabs::{TabDragState, apply_tab_reorder};
use xtstack_kit::base::{ComboboxState, FileNode, FileTree, TableState, TreeModel, ZoomPan};

use crate::demo::chart_canvas_view::Shown;
use crate::demo::chart_examples::Purpose;

/// One page of the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Group {
    #[default]
    Style,
    Text,
    Buttons,
    Marks,
    Forms,
    Menus,
    Rows,
    Surfaces,
    Tables,
    Files,
    Panes,
    Canvas,
    Icons,
}

impl Group {
    pub const ALL: [Group; 13] = [
        Group::Style,
        Group::Text,
        Group::Buttons,
        Group::Marks,
        Group::Forms,
        Group::Menus,
        Group::Rows,
        Group::Surfaces,
        Group::Tables,
        Group::Files,
        Group::Panes,
        Group::Canvas,
        Group::Icons,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Group::Style => "components-style",
            Group::Text => "components-text",
            Group::Buttons => "components-buttons",
            Group::Marks => "components-marks",
            Group::Forms => "components-forms",
            Group::Menus => "components-menus",
            Group::Rows => "components-rows",
            Group::Surfaces => "components-surfaces",
            Group::Tables => "components-tables",
            Group::Files => "components-files",
            Group::Panes => "components-panes",
            Group::Canvas => "components-canvas",
            Group::Icons => "components-icons",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Group::Style => "Style",
            Group::Text => "Text",
            Group::Buttons => "Buttons",
            Group::Marks => "Marks",
            Group::Forms => "Forms",
            Group::Menus => "Menus",
            Group::Rows => "Rows",
            Group::Surfaces => "Surfaces",
            Group::Tables => "Tables",
            Group::Files => "Files",
            Group::Panes => "Tabs and panes",
            Group::Canvas => "Canvas",
            Group::Icons => "Icons",
        }
    }
}

/// One row of the example table: title, kind, state and person.
pub type WorkRow = (&'static str, &'static str, &'static str, &'static str);

pub const WORK: [WorkRow; 6] = [
    ("Show the newest entry first", "User Story", "Active", "Alex Demo"),
    ("The list loses its scroll position", "Bug", "New", "Robin Demo"),
    ("Use the shared date format", "Task", "Resolved", "Sam Sample"),
    ("Plan the week", "Feature", "Active", "Kim Example"),
    ("Move the staff search", "Epic", "Closed", "Jo Placeholder"),
    ("The export is empty", "Issue", "Blocked", "Alex Demo"),
];

/// One example tab: name, service and count.
pub type ExampleTab = (&'static str, Provider, usize);

const OLD: &str = "pub fn limit(count: usize) -> usize {\n    // The old limit.\n    count.min(50)\n}\n";
const NEW: &str = "pub fn limit(count: usize) -> usize {\n    // The limit of one page.\n    count.min(200)\n}\n";

pub struct Showcase {
    pub group: Group,
    /// The control that was pressed last, so that a press has a result that shows.
    pub last: Option<String>,
    /// The switches and checkboxes that are on.
    pub on: BTreeSet<&'static str>,
    pub segment: usize,
    pub picked: usize,
    pub page: usize,
    pub line: TextEdit,
    pub area: TextEdit,
    pub person: ComboboxState,
    pub person_id: Option<String>,
    pub table: TableState,
    /// The rows of the table in their order, as places in `WORK`.
    pub order: Vec<usize>,
    pub checked: BTreeSet<usize>,
    pub density: TableDensity,
    pub tree: TreeModel<FileNode<()>>,
    pub diff: DiffState,
    /// The width that a drag gave to the side pane.
    pub side: Option<f32>,
    pub side_hidden: bool,
    pub tabs: Vec<ExampleTab>,
    pub front: usize,
    pub drag: TabDragState,
    pub dialog: bool,
    pub zoom: ZoomPan,
    /// What the chart canvas shows, and its view.
    pub chart: Shown,
    pub charts: ZoomPan,
    pub picture: Option<Image>,
}

impl Default for Showcase {
    fn default() -> Self {
        let files = ["src/pages/limit.rs", "src/pages/list.rs", "src/main.rs", "README.md"];
        let mut tree = FileTree::new().key("components-tree").build(files.map(|path| (path.to_owned(), ())));
        tree.expand_all();
        Showcase {
            group: Group::default(),
            last: None,
            on: BTreeSet::from(["check", "code"]),
            segment: 0,
            picked: 0,
            page: 0,
            line: TextEdit::new("Room picker"),
            area: TextEdit::new("The list loses its scroll position after a save."),
            person: ComboboxState::default(),
            person_id: None,
            table: TableState::new().key("components-table"),
            order: (0..WORK.len()).collect(),
            checked: BTreeSet::from([1]),
            density: TableDensity::Compact,
            tree,
            diff: DiffState::new(vec![FileDiff::from_texts("src/pages/limit.rs", OLD, NEW)]),
            side: None,
            side_hidden: false,
            tabs: vec![
                ("Orchard", Provider::AzureDevOps, 3),
                ("rocket", Provider::GitHub, 12),
                ("signal", Provider::GitLab, 0),
                ("Compass", Provider::Jira, 1),
            ],
            front: 0,
            drag: TabDragState::new(),
            dialog: false,
            zoom: ZoomPan::new(),
            chart: Shown::Group(Purpose::Compare),
            charts: ZoomPan::new(),
            picture: None,
        }
    }
}

impl Showcase {
    pub fn flip(&mut self, key: &'static str) {
        if !self.on.remove(key) {
            self.on.insert(key);
        }
    }

    pub fn press(&mut self, name: impl Into<String>) {
        self.last = Some(name.into());
    }

    pub fn sort(&mut self, column: &str, down: bool) {
        self.order.sort_by_key(|&at| {
            let (title, kind, state, person) = WORK[at];
            match column {
                "kind" => kind,
                "state" => state,
                "person" => person,
                _ => title,
            }
        });
        if down {
            self.order.reverse();
        }
    }

    pub fn close_tab(&mut self, at: usize) {
        if self.tabs.len() > 1 && at < self.tabs.len() {
            self.tabs.remove(at);
            self.front = if self.front > at { self.front - 1 } else { self.front.min(self.tabs.len() - 1) };
        }
    }

    pub fn move_tab(&mut self, from: usize, to: usize) {
        let front = self.tabs.get(self.front).copied();
        apply_tab_reorder(&mut self.tabs, from, to);
        self.front = self.tabs.iter().position(|tab| Some(*tab) == front).unwrap_or(0);
    }

    /// Reads the example picture when the screen opens for the first time.
    pub fn load_picture(&mut self) {
        if self.picture.is_none() {
            let image = ImageCache::new(Arc::new(|| {})).load(include_bytes!("shot.png").to_vec());
            self.picture = image.wait().is_ok().then_some(image);
        }
    }
}
