use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::home::{HomeData, Marks, Switches, Told};
use crate::model::{PrKey, Project, Snapshot, Vote};
use crate::write::{ItemPatch, NewItem, NewPr, Note};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LocalQuery {
    pub org: String,
    pub project: String,
    pub name: String,
    pub wiql: String,
}

pub fn load_queries(path: &Path) -> Result<Vec<LocalQuery>, String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("cannot read {}: {}", path.display(), error.kind())),
    };
    let value: Value =
        serde_json::from_str(&text).map_err(|_| format!("{} is not valid JSON", path.display()))?;
    let field =
        |entry: &Value, name: &str| entry.get(name).and_then(Value::as_str).map(str::to_owned);
    let entries = value
        .get("queries")
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{} has no query list", path.display()))?;
    Ok(entries
        .iter()
        .filter_map(|entry| {
            Some(LocalQuery {
                org: field(entry, "org")?,
                project: field(entry, "project")?,
                name: field(entry, "name")?,
                wiql: field(entry, "wiql")?,
            })
        })
        .collect())
}

pub fn save_queries(path: &Path, queries: &[LocalQuery]) -> Result<(), String> {
    let entries: Vec<Value> = queries
        .iter()
        .map(|q| json!({"org": q.org, "project": q.project, "name": q.name, "wiql": q.wiql}))
        .collect();
    write_whole(path, &json!({ "queries": entries }))
}

pub(crate) fn write_whole(path: &Path, value: &Value) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    let failed =
        |error: std::io::Error| format!("cannot write {}: {}", path.display(), error.kind());
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(failed)?;
    }
    let part = path.with_extension("part");
    fs::write(&part, text).map_err(failed)?;
    fs::rename(&part, path).map_err(failed)
}

const AUDIT_LIMIT: u64 = 5 * 1024 * 1024;

pub fn record_audit(path: &Path, value: &Value) -> Result<(), String> {
    add_line(path, value)
}

pub(crate) fn add_line(path: &Path, value: &Value) -> Result<(), String> {
    static TURN: Mutex<()> = Mutex::new(());
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let failed =
        |error: std::io::Error| format!("cannot write {}: {}", path.display(), error.kind());
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(failed)?;
    }
    if fs::metadata(path).is_ok_and(|m| m.len() > AUDIT_LIMIT) {
        fs::rename(path, path.with_extension("old.jsonl")).map_err(failed)?;
    }
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(failed)?;
    file.write_all(format!("{value}\n").as_bytes())
        .map_err(failed)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WriteLog {
    pub at: String,
    pub who: String,
    pub target: String,
    pub what: String,
    pub result: String,
}

pub fn last_writes(path: &Path, count: usize) -> Vec<WriteLog> {
    let text = fs::read_to_string(path).unwrap_or_default();
    let read = |line: &str| {
        let value: Value = serde_json::from_str(line).ok()?;
        let field = |name: &str| {
            value
                .get(name)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        let place = |p: &Value| {
            Some(format!(
                "{} on {}",
                p.get("account")?.as_str()?,
                p.get("org")?.as_str()?
            ))
        };
        let mut who: Vec<String> = value
            .get("places")?
            .as_array()?
            .iter()
            .filter_map(place)
            .collect();
        who.dedup();
        let what: Vec<&str> = value
            .get("what")?
            .as_array()?
            .iter()
            .filter_map(Value::as_str)
            .collect();
        let result = value.get("result")?;
        let text = match (
            result.as_str(),
            result.get("failed").and_then(Value::as_str),
        ) {
            (Some(text), _) => text.to_owned(),
            (None, Some(cause)) if result.get("unsure").and_then(Value::as_bool) == Some(true) => {
                format!("not sure: {cause}")
            }
            (None, Some(cause)) => format!("failed: {cause}"),
            _ => result.as_array().map_or_else(
                || result.to_string(),
                |rows| {
                    rows.iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join(", ")
                },
            ),
        };
        Some(WriteLog {
            at: field("at"),
            who: who.join(", "),
            target: field("target"),
            what: what.join(", "),
            result: text,
        })
    };
    text.lines().rev().filter_map(read).take(count).collect()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Draft {
    Review {
        pr: PrKey,
        seen: u32,
        compared_from: Option<u32>,
        notes: Vec<Note>,
        vote: Option<Vote>,
    },
    Item(ItemPatch),
    New {
        place: Project,
        items: Vec<NewItem>,
    },
    NewPr(NewPr),
    Comment {
        place: Project,
        id: u32,
        html: String,
    },
}

impl Draft {
    pub fn key(&self) -> String {
        match self {
            Draft::Review { pr, .. } => format!("review/{}/{}", pr.place.org, pr.id).to_lowercase(),
            Draft::Item(patch) => format!("item/{}/{}", patch.place.org, patch.id).to_lowercase(),
            Draft::New { place, .. } => {
                format!("new/{}/{}", place.org, place.project).to_lowercase()
            }
            Draft::NewPr(new) => {
                format!("pr/{}/{}/{}", new.place.org, new.repo, new.source).to_lowercase()
            }
            Draft::Comment { place, id, .. } => {
                format!("comment/{}/{id}", place.org).to_lowercase()
            }
        }
    }
}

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
    pub const ALL: [ThemeChoice; 4] = [
        ThemeChoice::NightAscent,
        ThemeChoice::Gruvbox,
        ThemeChoice::Kanagawa,
        ThemeChoice::Catppuccin,
    ];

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
        FontPrefs {
            text: Some(text.to_owned()),
            data: Some(data.to_owned()),
        }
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
            SavedFonts::Families { text, data } => FontPrefs {
                text: named(text),
                data: named(data),
            },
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
            prs: TablePrefs {
                hidden: PR_COLUMNS_OFF.map(str::to_owned).into(),
                ..TablePrefs::default()
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cached {
    pub at: String,
    pub snapshot: Snapshot,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CachedHome {
    pub at: String,
    pub data: HomeData,
}

#[derive(Clone, Debug)]
pub struct Shelf {
    folder: PathBuf,
}

impl Shelf {
    pub fn new(folder: &Path) -> Shelf {
        Shelf {
            folder: folder.to_path_buf(),
        }
    }

    fn get<T: DeserializeOwned>(&self, name: &str) -> Result<Option<T>, String> {
        let path = self.folder.join(name);
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(format!("cannot read {}: {}", path.display(), error.kind())),
        };
        serde_json::from_str(&text)
            .map(Some)
            .map_err(|_| format!("{} is not valid", path.display()))
    }

    fn put<T: Serialize>(&self, name: &str, value: &T) -> Result<(), String> {
        write_whole(
            &self.folder.join(name),
            &serde_json::to_value(value).map_err(|e| e.to_string())?,
        )
    }

    pub fn marks(&self) -> Result<Marks, String> {
        self.get("marks.json").map(Option::unwrap_or_default)
    }

    pub fn save_marks(&self, marks: &Marks) -> Result<(), String> {
        self.put("marks.json", marks)
    }

    pub fn told(&self) -> Result<Vec<Told>, String> {
        self.get("notifications.json").map(Option::unwrap_or_default)
    }

    pub fn save_told(&self, told: &[Told]) -> Result<(), String> {
        self.put("notifications.json", &told)
    }

    pub fn settings(&self) -> Result<Settings, String> {
        self.get("settings.json").map(Option::unwrap_or_default)
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<(), String> {
        self.put("settings.json", settings)
    }

    pub fn drafts(&self) -> Result<Vec<Draft>, String> {
        self.get("drafts.json").map(Option::unwrap_or_default)
    }

    pub fn keep_draft(&self, draft: &Draft) -> Result<(), String> {
        let mut all = self.drafts()?;
        all.retain(|d| d.key() != draft.key());
        all.push(draft.clone());
        self.put("drafts.json", &all)
    }

    pub fn drop_draft(&self, key: &str) -> Result<(), String> {
        let mut all = self.drafts()?;
        all.retain(|d| d.key() != key);
        self.put("drafts.json", &all)
    }

    pub fn snapshot(&self) -> Result<Option<Cached>, String> {
        self.get("cache.json")
    }

    pub fn save_snapshot(&self, snapshot: &Snapshot, at: &str) -> Result<(), String> {
        self.put(
            "cache.json",
            &Cached {
                at: at.to_string(),
                snapshot: snapshot.clone(),
            },
        )
    }

    pub fn home(&self) -> Result<Option<CachedHome>, String> {
        self.get("home.json")
    }

    pub fn save_home(&self, data: &HomeData, at: &str) -> Result<(), String> {
        let mut data = data.clone();
        for comment in data
            .prs
            .iter_mut()
            .flat_map(|p| p.threads.iter_mut().flatten())
            .flat_map(|t| &mut t.comments)
        {
            comment.body.clear();
        }
        for watch in data.items.iter_mut().chain(&mut data.mentions) {
            watch.item.description_html.clear();
            watch.item.acceptance_html.clear();
        }
        self.put(
            "home.json",
            &CachedHome {
                at: at.to_string(),
                data,
            },
        )
    }

    pub fn forget(&self, org: &str, account: &str) -> Result<(), String> {
        let gone =
            |o: &str, a: &str| o.eq_ignore_ascii_case(org) && a.eq_ignore_ascii_case(account);
        // The kept copy of the incremental sync holds items too; it is read again.
        match fs::remove_file(self.folder.join("sync.json")) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                return Err(format!("cannot remove sync.json: {}", error.kind()));
            }
            _ => {}
        }
        let mut told = self.told()?;
        let count = told.len();
        told.retain(|t| {
            let (org, account) = t.event.target.reader();
            !gone(org, account)
        });
        if told.len() < count {
            self.save_told(&told)?;
        }
        if let Some(mut cached) = self.home()? {
            let data = &mut cached.data;
            data.prs.retain(|p| !gone(&p.pr.org, &p.pr.account));
            data.items.retain(|i| !gone(&i.item.org, &i.item.account));
            data.mentions.retain(|i| !gone(&i.item.org, &i.item.account));
            data.me.retain(|m| !gone(&m.org, &m.account));
            self.put("home.json", &cached)?;
        }
        let Some(mut cached) = self.snapshot()? else {
            return Ok(());
        };
        let snapshot = &mut cached.snapshot;
        snapshot.work_items.retain(|w| !gone(&w.org, &w.account));
        snapshot.pull_requests.retain(|p| !gone(&p.org, &p.account));
        snapshot.projects.retain(|p| !gone(&p.org, &p.account));
        self.put("cache.json", &cached)
    }
}
