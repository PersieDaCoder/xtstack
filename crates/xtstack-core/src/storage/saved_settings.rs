use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::home::home_data::Switches;
use crate::runs::run_model::RunSettings;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub emails: Vec<(String, String)>,
    pub switches: Switches,
    pub widths: BTreeMap<String, f32>,
    pub tables: TableSettings,
    pub theme: ThemeChoice,
    #[serde(alias = "font")]
    pub fonts: FontPrefs,
    pub scale: Option<u16>,
    pub sidebar_open: bool,
    pub dark: Option<bool>,
    /// Lets `xtstack gui` move the running app. Off until the user turns it on in Settings.
    pub agents: bool,
    /// Where the workflows of the work items run.
    pub runs: RunSettings,
    pub tabs: TabSettings,
}

/// The project tabs of the window. Each ID is `org/project`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TabSettings {
    /// The open tabs, in the order of the strip. All projects is always there and is not in the list.
    pub open: Vec<String>,
    /// `None` is All projects.
    pub active: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            emails: Vec::new(),
            switches: Switches::default(),
            widths: BTreeMap::new(),
            tables: TableSettings::default(),
            theme: ThemeChoice::default(),
            fonts: FontPrefs::default(),
            scale: None,
            sidebar_open: true,
            dark: None,
            agents: false,
            runs: RunSettings::default(),
            tabs: TabSettings::default(),
        }
    }
}

/// A colour family. Each has a dark and a light palette; `Settings.dark` chooses the mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThemeChoice {
    #[default]
    NightAscent,
    Gruvbox,
    Kanagawa,
    Catppuccin,
}

impl ThemeChoice {
    pub const ALL: [ThemeChoice; 4] = [ThemeChoice::NightAscent, ThemeChoice::Gruvbox, ThemeChoice::Kanagawa, ThemeChoice::Catppuccin];

    pub fn key(self) -> &'static str {
        match self {
            ThemeChoice::NightAscent => "night-ascent",
            ThemeChoice::Gruvbox => "gruvbox",
            ThemeChoice::Kanagawa => "kanagawa",
            ThemeChoice::Catppuccin => "catppuccin",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ThemeChoice::NightAscent => "Night Ascent",
            ThemeChoice::Gruvbox => "Gruvbox",
            ThemeChoice::Kanagawa => "Kanagawa",
            ThemeChoice::Catppuccin => "Catppuccin",
        }
    }

    /// The name each family gives its dark and light variants.
    pub fn mode_label(self, dark: bool) -> &'static str {
        match (self, dark) {
            (ThemeChoice::Kanagawa, true) => "Wave",
            (ThemeChoice::Kanagawa, false) => "Lotus",
            (ThemeChoice::Catppuccin, true) => "Mocha",
            (ThemeChoice::Catppuccin, false) => "Latte",
            (_, true) => "Dark",
            (_, false) => "Light",
        }
    }
}

/// The font families the user picked, by family name. `None` keeps the XTStack default faces.
/// Any family installed on the computer is valid; a name that is no longer installed is kept, and
/// the interface falls back to the default face until the family is back.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "SavedFonts")]
pub struct FontPrefs {
    /// Titles and interface text.
    pub text: Option<String>,
    /// IDs, dates, labels and code.
    pub data: Option<String>,
}

impl FontPrefs {
    /// The platform's own interface font, which font lists do not name.
    pub const SYSTEM_TEXT: &'static str = "system-ui";
    /// The platform's own monospaced font.
    pub const SYSTEM_DATA: &'static str = "ui-monospace";

    pub fn new(text: &str, data: &str) -> FontPrefs {
        FontPrefs { text: Some(text.to_owned()), data: Some(data.to_owned()) }
    }
}

/// Up to 0.1.6 the settings file held the name of a fixed pairing (`"font": "inter"`).
#[derive(Deserialize)]
#[serde(untagged)]
enum SavedFonts {
    Pairing(String),
    Families {
        #[serde(default)]
        text: Option<String>,
        #[serde(default)]
        data: Option<String>,
    },
}

impl From<SavedFonts> for FontPrefs {
    fn from(saved: SavedFonts) -> FontPrefs {
        let named = |name: Option<String>| name.filter(|name| !name.trim().is_empty());
        match saved {
            SavedFonts::Families { text, data } => FontPrefs { text: named(text), data: named(data) },
            SavedFonts::Pairing(name) => match name.as_str() {
                "inter" => FontPrefs::new("Inter", "JetBrains Mono"),
                "ibm-plex" => FontPrefs::new("IBM Plex Sans", "IBM Plex Mono"),
                "system" => FontPrefs::new(FontPrefs::SYSTEM_TEXT, FontPrefs::SYSTEM_DATA),
                _ => FontPrefs::default(),
            },
        }
    }
}

/// How tightly the data tables (Work, Sprint backlog, Query results, Pull requests) pack their rows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TableDensity {
    Compact,
    #[default]
    Comfortable,
    Spacious,
}

/// Display preferences for one table. Columns are keyed by their stable field id, never by
/// header text or position, so a renamed or briefly absent field keeps its preference.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TablePrefs {
    /// Optional columns the user switched off. ID and Title are identity columns and are never
    /// stored here. Query columns live on the query itself; `hidden` is unused for Query results.
    pub hidden: BTreeSet<String>,
    /// Full column order for Work and Sprint backlog. Query order is part of the query.
    pub order: Vec<String>,
    /// Column widths the user dragged (or auto-fitted), keyed by field id.
    pub widths: BTreeMap<String, f32>,
}

/// Pull request columns that stay off until the user shows them.
pub const PR_COLUMNS_OFF: [&str; 3] = ["contributor", "target", "vote"];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TableSettings {
    pub density: TableDensity,
    pub work: TablePrefs,
    pub sprint: TablePrefs,
    pub query: TablePrefs,
    pub prs: TablePrefs,
}

impl Default for TableSettings {
    fn default() -> Self {
        TableSettings {
            density: TableDensity::default(),
            work: TablePrefs::default(),
            sprint: TablePrefs::default(),
            query: TablePrefs::default(),
            prs: TablePrefs { hidden: PR_COLUMNS_OFF.map(str::to_owned).into(), ..TablePrefs::default() },
        }
    }
}
