use std::collections::{BTreeMap, BTreeSet};

use rune::TextEdit;
use xtstack_core::data::read_dispatch::{Reply, Request};
use xtstack_core::model::Project;
use xtstack_core::work_items::read_item_lists::TaskFilter;
use xtstack_kit::base::ComboboxState;

use crate::app::{App, Screen};
use crate::data::read_queue_state::{Want, at};

pub struct WorkFilter {
    pub open: bool,
    pub assignees: Vec<String>,
    pub tags: Vec<String>,
    pub states: Vec<String>,
    pub kinds: Vec<String>,
    pub text: TextEdit,
    pub running: bool,
    pub error: Option<String>,
    pub active: Option<String>,
    pub keys: Option<BTreeSet<String>>,
    pub wait: Option<u32>,
    pending: Option<String>,
    pub assignee_pick: ComboboxState,
    pub tag_pick: ComboboxState,
    pub people_open: bool,
    pub people_query: String,
}

impl Default for WorkFilter {
    fn default() -> Self {
        WorkFilter {
            open: false,
            assignees: Vec::new(),
            tags: Vec::new(),
            states: Vec::new(),
            kinds: Vec::new(),
            text: TextEdit::new(""),
            running: false,
            error: None,
            active: None,
            keys: None,
            wait: None,
            pending: None,
            assignee_pick: ComboboxState::default(),
            tag_pick: ComboboxState::default(),
            people_open: false,
            people_query: String::new(),
        }
    }
}

impl WorkFilter {
    pub fn reset_results(&mut self) {
        self.running = false;
        self.error = None;
        self.active = None;
        self.keys = None;
        self.wait = None;
        self.pending = None;
        self.assignee_pick.close();
        self.tag_pick.close();
        self.people_open = false;
        self.people_query.clear();
    }
}

fn toggle_value(values: &mut Vec<String>, value: &str) {
    let value = value.trim();
    if value.is_empty() {
        return;
    }
    if let Some(at) = values.iter().position(|entry| entry.trim() == value) {
        values.remove(at);
    } else {
        values.push(value.to_owned());
    }
}

impl App {
    /// Toggles one person or tag in a multi-select picker; blank entries are ignored.
    pub fn toggle_work_assignee(&mut self, name: &str) {
        toggle_value(&mut self.work_filter.assignees, name);
    }

    pub fn toggle_work_tag(&mut self, tag: &str) {
        toggle_value(&mut self.work_filter.tags, tag);
    }

    pub fn open_work_filter(&mut self) {
        self.work_filter.open = true;
        self.work_filter.error = None;
        self.open_menu = None;
    }

    pub fn toggle_work_filter(&mut self) {
        self.work_filter.open = !self.work_filter.open;
        self.work_filter.error = None;
        self.open_menu = None;
        if !self.work_filter.open {
            self.work_filter.assignee_pick.close();
            self.work_filter.tag_pick.close();
            self.work_filter.people_open = false;
            self.work_filter.people_query.clear();
        }
    }

    pub fn close_work_filter(&mut self) {
        self.work_filter.open = false;
        self.work_filter.error = None;
        self.work_filter.assignee_pick.close();
        self.work_filter.tag_pick.close();
        self.work_filter.people_open = false;
        self.work_filter.people_query.clear();
    }

    pub fn clear_work_filter_inputs(&mut self) {
        self.work_filter.assignees.clear();
        self.work_filter.tags.clear();
        self.work_filter.states.clear();
        self.work_filter.kinds.clear();
        self.work_filter.text = TextEdit::new("");
        self.work_filter.error = None;
        self.work_filter.assignee_pick = ComboboxState::default();
        self.work_filter.tag_pick = ComboboxState::default();
        self.work_filter.people_open = false;
        self.work_filter.people_query.clear();
    }

    /// Places searched by the Assigned to picker. With one project it searches that project's
    /// teams then the directory; with All projects it searches each organization's directory.
    fn people_places(&self) -> Vec<Project> {
        if let Some(place) = self.place() {
            return vec![place];
        }
        let mut out: Vec<Project> = Vec::new();
        for at in 0..self.projects.len() {
            if let Some(place) = self.place_at(at)
                && !out.iter().any(|p| p.org.eq_ignore_ascii_case(&place.org))
            {
                out.push(Project { org: place.org, project: String::new(), account: place.account });
            }
        }
        out
    }

    fn need_filter_people(&mut self, query: &str) {
        let words = query.trim().to_lowercase();
        if words.chars().count() < 2 {
            return;
        }
        for place in self.people_places() {
            self.need_people(&place, &words);
        }
    }

    pub fn work_filter_people_changed(&mut self, query: &str) {
        let query = query.trim().to_lowercase();
        self.work_filter.people_open = self.work_filter.assignee_pick.is_open();
        self.work_filter.people_query = query.clone();
        if self.work_filter.people_open {
            self.need_filter_people(&query);
        }
    }

    pub(crate) fn tick_work_people(&mut self) {
        let open = self.work_filter.assignee_pick.is_open();
        let query = self.work_filter.assignee_pick.search().text.trim().to_lowercase();
        if open != self.work_filter.people_open || open && query != self.work_filter.people_query {
            self.work_filter.people_open = open;
            self.work_filter.people_query = query.clone();
            if open {
                self.need_filter_people(&query);
            }
        }
    }

    /// Assigned to options: loaded accounts/items plus live project or directory search matches.
    pub fn work_filter_people(&self, query: &str) -> Vec<(String, String)> {
        let words = query.trim();
        let low = words.to_lowercase();
        let hit = |name: &str, detail: &str| low.is_empty() || name.to_lowercase().contains(&low) || detail.to_lowercase().contains(&low);
        let mut found: BTreeMap<String, (String, String)> = BTreeMap::new();
        let mut add = |name: String, detail: String| {
            let name = name.trim();
            if name.is_empty() || matches!(name.to_lowercase().as_str(), "nobody" | "unassigned") || !hit(name, &detail) {
                return;
            }
            found.entry(name.to_lowercase()).or_insert((name.to_owned(), detail));
        };
        for place in self.people_places() {
            for person in self.match_people(&place, words) {
                add(person.name, person.unique);
            }
        }
        for item in &self.items[..self.listed.min(self.items.len())] {
            if !item.assigned_to.is_empty() {
                add(item.assigned_to.clone(), String::new());
            }
        }
        for account in &self.accounts {
            add(account.display_name.clone(), format!("You, {}", account.sign_in_name));
        }
        let mut out: Vec<(String, String)> = found.into_values().collect();
        out.truncate(60);
        out
    }

    pub fn work_filter_people_note(&self, query: &str) -> String {
        let words = query.trim().to_lowercase();
        if words.chars().count() < 2 {
            return "Type two letters of a name.".into();
        }
        let places = self.people_places();
        if places.is_empty() {
            return "No project is configured to search people.".into();
        }
        if places.iter().any(|p| self.library.is_reading(&Want::People(at(&p.org, &p.project), words.clone()))) {
            return "Looking for people.".into();
        }
        if places.iter().all(|p| self.library.failed.contains_key(&Want::People(at(&p.org, &p.project), words.clone()))) {
            return "The people search is not allowed for this account. Type a full sign-in name, or choose a person that the app has seen."
                .into();
        }
        "Nobody matches.".into()
    }

    fn filter_places(&self) -> Vec<Project> {
        let mut places: Vec<Project> = Vec::new();
        let mut add = |place: Project| {
            if !place.project.is_empty()
                && !places.iter().any(|p| p.org.eq_ignore_ascii_case(&place.org) && p.project.eq_ignore_ascii_case(&place.project))
            {
                places.push(place);
            }
        };
        if let Some(place) = self.place() {
            add(place);
        } else {
            for at in 0..self.projects.len() {
                if let Some(place) = self.place_at(at) {
                    add(place);
                }
            }
        }
        places
    }

    pub fn apply_work_filter(&mut self) {
        let clean = |values: &[String]| -> Vec<String> {
            values.iter().map(|value| value.trim().to_owned()).filter(|value| !value.is_empty()).collect()
        };
        let filter = TaskFilter {
            assignees: clean(&self.work_filter.assignees),
            tags: clean(&self.work_filter.tags),
            states: clean(&self.work_filter.states),
            kinds: clean(&self.work_filter.kinds),
            text: self.work_filter.text.text.trim().to_owned(),
        };
        if filter.is_empty() {
            if self.work_filter.active.is_some() || self.work_filter.keys.is_some() {
                self.work_filter.reset_results();
                self.refilter();
            }
            self.close_work_filter();
            return;
        }
        let places = self.filter_places();
        if places.is_empty() {
            self.work_filter.error = Some("Choose a project first, or configure a project in Accounts.".into());
            return;
        }
        let mut parts = Vec::new();
        for (name, values) in
            [("Assigned to", &filter.assignees), ("Tags", &filter.tags), ("State", &filter.states), ("Work item type", &filter.kinds)]
        {
            if !values.is_empty() {
                parts.push(format!("{name} {}", values.join(", ")));
            }
        }
        if !filter.text.is_empty() {
            parts.push(format!("Title {}", filter.text));
        }
        self.work_filter.pending = Some(parts.join(" \u{00B7} "));
        self.work_filter.error = None;
        self.work_filter.running = true;
        let (ticket, ready) = self.send(Request::FilterTasks { places, filter });
        self.work_filter.wait = Some(ticket);
        if let Some(reply) = ready {
            self.receive_work_filter(reply);
        }
    }

    pub(crate) fn receive_work_filter(&mut self, reply: Result<Reply, String>) {
        self.work_filter.wait = None;
        self.work_filter.running = false;
        match reply {
            Ok(Reply::Items(set)) => {
                let keys: BTreeSet<String> = set.items.iter().map(|item| crate::app::key_of(&item.org, item.id)).collect();
                for item in set.items {
                    self.adopt(item);
                }
                self.work_filter.keys = Some(keys);
                self.work_filter.active = self.work_filter.pending.take();
                self.work_filter.open = false;
                self.work_filter.assignee_pick.close();
                self.work_filter.tag_pick.close();
                self.work_filter.people_open = false;
                self.work_filter.people_query.clear();
                self.work_filter.error = None;
                if !set.notes.is_empty() {
                    self.notice = Some(set.notes.join(" "));
                }
                self.refilter();
                self.need_avatars();
                if self.home == Screen::Work
                    && self.selected_index().is_none_or(|index| !self.visible.contains(&index))
                    && let Some(first) = self.visible.first().copied()
                {
                    self.select_item(first);
                }
            }
            Ok(_) => {}
            Err(error) => {
                self.work_filter.running = false;
                self.work_filter.wait = None;
                self.work_filter.error = Some(error);
            }
        }
    }
}
