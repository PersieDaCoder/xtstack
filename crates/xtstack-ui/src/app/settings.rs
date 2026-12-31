use xtstack_core::home::Switches;
use xtstack_core::store::{TableDensity, TablePrefs, WriteLog};

use crate::grid;

use super::*;

pub type Auditor = Arc<dyn Fn() -> Vec<WriteLog> + Send + Sync>;

pub struct SettingsForm {
    pub emails: Vec<(String, TextEdit)>,
    pub log: Vec<WriteLog>,
    pub table: TableTab,
    /// The warning before agents may move the window.
    pub ask_agents: bool,
}

pub const SCALES: [u16; 6] = [70, 80, 90, 100, 110, 125];
const DEFAULT_SCALE: u16 = 100;
const SIDEBAR_CLOSED: f32 = 48.0;
const SIDEBAR_OPEN: f32 = 144.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TableTab {
    #[default]
    Work,
    Sprint,
    Query,
    Prs,
}

impl TableTab {
    pub const ALL: [TableTab; 4] = [
        TableTab::Work,
        TableTab::Sprint,
        TableTab::Query,
        TableTab::Prs,
    ];

    pub fn home(self) -> Screen {
        match self {
            TableTab::Work => Screen::Work,
            TableTab::Sprint => Screen::Sprint,
            TableTab::Query => Screen::Query,
            TableTab::Prs => Screen::Inbox,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            TableTab::Work => "work",
            TableTab::Sprint => "sprint",
            TableTab::Query => "query",
            TableTab::Prs => "prs",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            TableTab::Work => "Work",
            TableTab::Sprint => "Sprint backlog",
            TableTab::Query => "Query results",
            TableTab::Prs => "Pull requests",
        }
    }

    pub fn from_home(home: Screen) -> TableTab {
        match home {
            Screen::Sprint => TableTab::Sprint,
            Screen::Query => TableTab::Query,
            Screen::Inbox => TableTab::Prs,
            _ => TableTab::Work,
        }
    }
}

/// The two uses of type a user can give a font family.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontSlot {
    /// Titles and interface text.
    Text,
    /// IDs, dates, labels and code.
    Data,
}

impl FontSlot {
    pub const ALL: [FontSlot; 2] = [FontSlot::Text, FontSlot::Data];

    pub fn key(self) -> &'static str {
        match self {
            FontSlot::Text => "font-text",
            FontSlot::Data => "font-data",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            FontSlot::Text => "Titles and text",
            FontSlot::Data => "Data and code",
        }
    }
}

/// One row in the Columns checklist, shared by the in-table popover and Settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableColumnChoice {
    pub id: String,
    pub label: &'static str,
    pub note: &'static str,
    pub visible: bool,
    pub locked: bool,
}

fn split(text: &str) -> Vec<String> {
    text.split([',', ';', ' ', '\n'])
        .map(str::trim)
        .filter(|e| !e.is_empty())
        .map(str::to_owned)
        .collect()
}

impl App {
    pub fn rail_w(&self) -> f32 {
        if self.dash.settings.sidebar_open {
            SIDEBAR_OPEN
        } else {
            SIDEBAR_CLOSED
        }
    }

    pub fn toggle_sidebar(&mut self) {
        self.dash.settings.sidebar_open = !self.dash.settings.sidebar_open;
        self.keep_settings();
    }

    pub fn scale(&self) -> u16 {
        self.dash
            .settings
            .scale
            .unwrap_or(DEFAULT_SCALE)
            .clamp(SCALES[0], SCALES[SCALES.len() - 1])
    }

    pub fn set_scale(&mut self, percent: u16) {
        self.dash.settings.scale = Some(percent);
        self.keep_settings();
    }

    fn present_settings(&mut self, tx: &mut Tx, table: TableTab, focus: String) {
        let mut accounts: Vec<String> = Vec::new();
        for holder in &self.keyring.book.holders {
            if !accounts
                .iter()
                .any(|a| a.eq_ignore_ascii_case(&holder.account))
            {
                accounts.push(holder.account.clone());
            }
        }
        let known = &self.dash.settings.emails;
        let emails = accounts
            .into_iter()
            .map(|account| {
                let list: Vec<&str> = known
                    .iter()
                    .filter(|(a, _)| a.eq_ignore_ascii_case(&account))
                    .map(|(_, e)| e.as_str())
                    .collect();
                let edit = TextEdit::new(list.join(", "));
                (account, edit)
            })
            .collect();
        let log = match (&self.dash.auditor, self.mode) {
            (Some(read), _) => read(),
            (None, Mode::Demo) => demo::write_log(),
            (None, Mode::Live) => Vec::new(),
        };
        self.open_menu = None;
        self.font_picks = Default::default();
        self.settings = Some(SettingsForm { emails, log, table, ask_agents: false });
        // The ring is for keyboard use: a click on the gear moves focus here without it.
        let ring = tx.by_keys();
        tx.focus_when_shown(focus, ring);
    }

    pub fn open_settings(&mut self, tx: &mut Tx) {
        self.dash.tested = false;
        let table = TableTab::from_home(self.screen);
        let dark = self.theme.unwrap_or(self.was_dark);
        let focus = if dark { "theme-dark" } else { "theme-light" };
        self.present_settings(tx, table, focus.to_owned());
    }

    pub fn open_table_settings(&mut self, tx: &mut Tx, home: Screen) {
        let table = TableTab::from_home(home);
        self.present_settings(tx, table, format!("table-tab-{}", table.key()));
    }

    pub fn settings_problem(&self) -> Option<String> {
        let form = self.settings.as_ref()?;
        let bad = form
            .emails
            .iter()
            .flat_map(|(_, e)| split(&e.text))
            .find(|e| {
                !e.split_once('@')
                    .is_some_and(|(name, host)| !name.is_empty() && host.contains('.'))
            })?;
        Some(format!("{bad} is not an email address."))
    }

    pub fn close_settings(&mut self, tx: &mut Tx) {
        self.settings = None;
        self.focus_screen(tx);
    }

    pub fn save_settings(&mut self, tx: &mut Tx) {
        if self.settings_problem().is_some() {
            return;
        }
        let Some(form) = self.settings.take() else {
            return;
        };
        let mine: Vec<String> = form.emails.iter().map(|(a, _)| a.to_lowercase()).collect();
        let mut emails: Vec<(String, String)> = self
            .dash
            .settings
            .emails
            .iter()
            .filter(|(a, _)| !mine.contains(&a.to_lowercase()))
            .cloned()
            .collect();
        for (account, edit) in &form.emails {
            emails.extend(split(&edit.text).into_iter().map(|e| (account.clone(), e)));
        }
        let changed = emails != self.dash.settings.emails;
        self.dash.settings.emails = emails;
        self.keep_settings();
        self.focus_screen(tx);
        self.notice = Some("Settings are saved on this computer.".into());
        if changed {
            self.read_home();
        }
    }

    pub fn flip_switch(&mut self, at: usize) {
        let on: &mut Switches = &mut self.dash.settings.switches;
        let slot = match at {
            0 => &mut on.comments,
            1 => &mut on.checks,
            2 => &mut on.merged,
            3 => &mut on.review,
            4 => &mut on.answered,
            5 => &mut on.votes,
            6 => &mut on.mentions,
            7 => &mut on.assigned,
            _ => &mut on.items,
        };
        *slot = !*slot;
        self.keep_settings();
    }

    fn table_prefs(&self, home: Screen) -> &TablePrefs {
        match home {
            Screen::Sprint => &self.dash.settings.tables.sprint,
            Screen::Query => &self.dash.settings.tables.query,
            Screen::Inbox => &self.dash.settings.tables.prs,
            _ => &self.dash.settings.tables.work,
        }
    }

    fn table_prefs_mut(&mut self, home: Screen) -> &mut TablePrefs {
        match home {
            Screen::Sprint => &mut self.dash.settings.tables.sprint,
            Screen::Query => &mut self.dash.settings.tables.query,
            Screen::Inbox => &mut self.dash.settings.tables.prs,
            _ => &mut self.dash.settings.tables.work,
        }
    }

    /// Every column of a table in its current order. Locked columns (ID and Title) are always
    /// visible; optional columns carry the user's visibility choice.
    pub fn table_columns(&self, home: Screen) -> Vec<TableColumnChoice> {
        let specs = grid::column_specs(home);
        let prefs = self.table_prefs(home);
        let mut order: Vec<String> = Vec::new();
        let push = |order: &mut Vec<String>, id: &str| {
            if !order.iter().any(|kept| kept.eq_ignore_ascii_case(id)) {
                order.push(id.to_owned());
            }
        };
        match home {
            Screen::Query => {
                for id in grid::effective_query_columns(&self.queries.columns) {
                    push(&mut order, &id);
                }
                for (id, _, _) in &specs {
                    push(&mut order, id);
                }
            }
            _ => {
                for id in &prefs.order {
                    if specs.iter().any(|(known, _, _)| known == id) {
                        push(&mut order, id);
                    }
                }
                for (id, _, _) in &specs {
                    push(&mut order, id);
                }
            }
        }
        order
            .into_iter()
            .filter_map(|id| {
                let (_, label, note) = specs.iter().find(|(known, _, _)| known == &id)?;
                let locked = grid::is_identity(home, &id);
                let visible = locked
                    || match home {
                        Screen::Query => self
                            .queries
                            .columns
                            .iter()
                            .any(|column| column.eq_ignore_ascii_case(&id)),
                        _ => !prefs.hidden.contains(&id),
                    };
                Some(TableColumnChoice {
                    id,
                    label,
                    note,
                    visible,
                    locked,
                })
            })
            .collect()
    }

    pub fn table_column_visible(&self, home: Screen, id: &str) -> bool {
        if grid::is_identity(home, id) {
            return true;
        }
        match home {
            Screen::Query => self
                .queries
                .columns
                .iter()
                .any(|column| column.eq_ignore_ascii_case(id)),
            _ => !self.table_prefs(home).hidden.contains(id),
        }
    }

    /// How many columns the current context can actually draw: Work drops Org when one project is
    /// selected and swaps Changed for Missing plan while that filter is on.
    pub fn table_visible_count(&self, home: Screen) -> usize {
        let choices = self.table_columns(home);
        let mut count = choices.iter().filter(|choice| choice.visible).count();
        if home == Screen::Inbox
            && self.project.is_some()
            && self.table_column_visible(home, "org")
        {
            count -= 1;
        }
        if home == Screen::Work {
            let visible = |id: &str| {
                choices
                    .iter()
                    .any(|choice| choice.id == id && choice.visible)
            };
            if self.project.is_some() && visible("org") {
                count -= 1;
            }
            if self.missing_plan {
                if visible("changed") {
                    count -= 1;
                }
            } else if visible("missing") {
                count -= 1;
            }
        }
        count
    }

    pub fn table_has_hidden(&self, home: Screen) -> bool {
        self.table_columns(home)
            .iter()
            .any(|choice| !choice.locked && !choice.visible)
    }

    pub fn table_customized(&self, home: Screen) -> bool {
        let prefs = self.table_prefs(home);
        if !prefs.widths.is_empty() {
            return true;
        }
        match home {
            Screen::Query => {
                grid::effective_query_columns(&self.queries.columns)
                    != grid::default_query_columns()
            }
            _ => {
                let default: Vec<String> = grid::column_specs(home)
                    .into_iter()
                    .map(|(id, _, _)| id)
                    .collect();
                let current: Vec<String> = self
                    .table_columns(home)
                    .into_iter()
                    .map(|choice| choice.id)
                    .collect();
                prefs.hidden != grid::hidden_by_default(home) || current != default
            }
        }
    }

    pub fn table_can_move(&self, home: Screen, id: &str, up: bool) -> bool {
        let choices = self.table_columns(home);
        let Some(at) = choices.iter().position(|choice| choice.id == id) else {
            return false;
        };
        let target = if up {
            at.checked_sub(1)
        } else {
            (at + 1 < choices.len()).then_some(at + 1)
        };
        let Some(target) = target else { return false };
        if home == Screen::Query {
            choices[at].visible && choices[target].visible
        } else {
            true
        }
    }

    pub fn set_table_column(&mut self, home: Screen, id: &str, visible: bool) {
        if grid::is_identity(home, id) || self.table_column_visible(home, id) == visible {
            return;
        }
        if home == Screen::Query {
            if self.queries.show_text || self.queries.text_only.is_some() {
                return;
            }
            self.queries.toggle_column(id);
            let order = grid::effective_query_columns(&self.queries.columns);
            self.queries.columns = order.clone();
            self.queries.table.set_column_order(order);
        } else {
            let prefs = self.table_prefs_mut(home);
            if visible {
                prefs.hidden.remove(id);
            } else {
                prefs.hidden.insert(id.to_owned());
            }
            let order: Vec<String> = self
                .table_columns(home)
                .into_iter()
                .map(|choice| choice.id)
                .collect();
            self.grid_mut(home).set_column_order(order);
            self.keep_settings();
        }
    }

    pub fn show_all_table_columns(&mut self, home: Screen) {
        if home == Screen::Query {
            if self.queries.show_text || self.queries.text_only.is_some() {
                return;
            }
            self.queries.columns = grid::column_specs(Screen::Query)
                .into_iter()
                .map(|(id, _, _)| id)
                .collect();
            self.queries.rows_changed();
            self.apply_table_prefs(Screen::Query);
        } else {
            self.table_prefs_mut(home).hidden.clear();
            self.keep_settings();
        }
    }

    pub fn reset_table_layout(&mut self, home: Screen) {
        if home == Screen::Query {
            if self.queries.show_text || self.queries.text_only.is_some() {
                return;
            }
            self.queries.columns = grid::default_query_columns();
            self.queries.rows_changed();
            self.queries.table.reset_column_order();
            for (id, _, _) in grid::column_specs(Screen::Query) {
                self.queries.table.reset_column_width(&id);
            }
            let prefs = self.table_prefs_mut(home);
            prefs.hidden.clear();
            prefs.order.clear();
            prefs.widths.clear();
        } else {
            let prefs = self.table_prefs_mut(home);
            prefs.hidden = grid::hidden_by_default(home);
            prefs.order.clear();
            prefs.widths.clear();
            let specs = grid::column_specs(home);
            let state = self.grid_mut(home);
            state.reset_column_order();
            for (id, _, _) in specs {
                state.reset_column_width(&id);
            }
        }
        self.keep_settings();
    }

    pub fn move_table_column(&mut self, home: Screen, id: &str, up: bool) {
        if !self.table_can_move(home, id, up) {
            return;
        }
        if home == Screen::Query {
            if self.queries.show_text || self.queries.text_only.is_some() {
                return;
            }
            let mut order = grid::effective_query_columns(&self.queries.columns);
            let Some(at) = order
                .iter()
                .position(|column| column.eq_ignore_ascii_case(id))
            else {
                return;
            };
            let to = if up { at - 1 } else { at + 1 };
            order.swap(at, to);
            self.queries.columns = order.clone();
            self.queries.rows_changed();
            self.queries.table.set_column_order(order);
        } else {
            let mut order: Vec<String> = self
                .table_columns(home)
                .into_iter()
                .map(|choice| choice.id)
                .collect();
            let Some(at) = order.iter().position(|column| column == id) else {
                return;
            };
            let to = if up { at - 1 } else { at + 1 };
            order.swap(at, to);
            self.table_prefs_mut(home).order = order.clone();
            self.grid_mut(home).set_column_order(order);
            self.keep_settings();
        }
    }

    /// Header drag: Rune has already moved the column in the table state. Fold that visible order
    /// back into the full order (keeping hidden and auto-dropped columns in their slots).
    pub fn table_reordered(&mut self, home: Screen) {
        if home == Screen::Query {
            if self.queries.show_text || self.queries.text_only.is_some() {
                return;
            }
            let moved = self.queries.table.column_order().to_vec();
            if moved.is_empty() {
                return;
            }
            let mut full = grid::effective_query_columns(&self.queries.columns);
            let slots: Vec<usize> = full
                .iter()
                .enumerate()
                .filter(|(_, id)| moved.iter().any(|column| column.eq_ignore_ascii_case(id)))
                .map(|(at, _)| at)
                .collect();
            if slots.len() != moved.len() {
                return;
            }
            for (slot, id) in slots.into_iter().zip(moved) {
                full[slot] = id;
            }
            self.queries.columns = full.clone();
            self.queries.table.set_column_order(full);
            self.queries.rows_changed();
            return;
        }
        let moved = self.grid(home).column_order().to_vec();
        if moved.is_empty() {
            return;
        }
        let mut full: Vec<String> = self
            .table_columns(home)
            .into_iter()
            .map(|choice| choice.id)
            .collect();
        let slots: Vec<usize> = full
            .iter()
            .enumerate()
            .filter(|(_, id)| moved.iter().any(|column| column == *id))
            .map(|(at, _)| at)
            .collect();
        if slots.len() != moved.len() {
            return;
        }
        for (slot, id) in slots.into_iter().zip(moved) {
            full[slot] = id;
        }
        self.table_prefs_mut(home).order = full.clone();
        self.grid_mut(home).set_column_order(full);
        self.keep_settings();
    }

    pub fn table_resized(&mut self, home: Screen, widths: &[(&str, f32)]) {
        let mut changed = false;
        for (id, width) in widths {
            if width.is_finite() {
                self.table_prefs_mut(home)
                    .widths
                    .insert((*id).to_owned(), width.max(0.0));
                changed = true;
            }
        }
        if changed {
            self.keep_settings();
        }
    }

    /// Double-clicking a header divider puts that column back on its declared width and forgets
    /// the saved override, so a restart cannot bring the old width back.
    pub fn table_width_reset(&mut self, home: Screen, column: &str) {
        self.grid_mut(home).reset_column_width(column);
        if self.table_prefs_mut(home).widths.remove(column).is_some() {
            self.keep_settings();
        }
    }

    pub fn set_table_density(&mut self, density: TableDensity) {
        if self.dash.settings.tables.density != density {
            self.dash.settings.tables.density = density;
            self.keep_settings();
        }
    }

    /// Reapply saved widths and order to one table's live state. Called after restore and whenever
    /// Query rebuilds its table.
    pub fn apply_table_prefs(&mut self, home: Screen) {
        let prefs = self.table_prefs(home).clone();
        let order = match home {
            Screen::Query => grid::effective_query_columns(&self.queries.columns),
            _ => prefs.order.clone(),
        };
        let state = self.grid_mut(home);
        state.set_column_order(order);
        for (id, width) in prefs.widths {
            state.set_column_width(id, width);
        }
    }

    /// Starts a list at its top with nothing selected. Its columns and its sort stay.
    pub(super) fn fresh_table(&mut self, home: Screen) {
        let sort = self
            .grid(home)
            .sort()
            .map(|(column, dir)| (column.to_owned(), dir));
        *self.grid_mut(home) = TableState::new();
        self.apply_table_prefs(home);
        if let Some((column, dir)) = sort {
            self.grid_mut(home).set_sort(column, dir);
        }
    }

    pub fn apply_all_table_prefs(&mut self) {
        for home in TableTab::ALL.map(TableTab::home) {
            self.apply_table_prefs(home);
        }
    }
}
