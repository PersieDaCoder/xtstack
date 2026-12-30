use std::time::{Duration, Instant};

use xtstack_core::model::{FieldRule, Hours, Person, Project, WorkItem};
use xtstack_core::write::{FieldEdit, NewItem as Fresh, Receipt, Row, Write, WriteError, field};
use rune::{TextEdit, Tx};

use super::{Act, App, Job, REVIEW_LIMIT, Screen, person_edit};
use crate::rich::{export, read};

pub const KINDS: [&str; 5] = ["User Story", "Task", "Bug", "Feature", "Epic"];
pub const CREATE_TITLE: &str = "create-title";

pub fn template(kind: &str) -> (&'static str, &'static str) {
    match kind {
        "Task" => ("Goal:\n\nSteps:\n1. \n\nDone when:\n\nOpen:\n", ""),
        "User Story" => ("As a \nI want \nso that \n", "Scenario: \nGiven \nWhen \nThen \n"),
        "Bug" => ("Steps to see it:\n1. \n\nExpected:\n\nActual:\n", ""),
        _ => ("Goal:\n\nDone when:\n", ""),
    }
}

pub struct NewItem {
    pub kind: &'static str,
    pub place: Option<Project>,
    pub parent: Option<String>,
    pub title: TextEdit,
    pub description: TextEdit,
    pub criteria: TextEdit,
    pub estimate: TextEdit,
    pub sprint: Option<String>,
    pub area: Option<String>,
    pub assignee: Option<String>,
    pub tags: Vec<String>,
    pub priority: Option<u32>,
    pub more: std::collections::BTreeMap<String, TextEdit>,
    pub review: Option<Instant>,
    pub before: Vec<Row<WorkItem>>,
}

impl NewItem {
    fn new(kind: &'static str, place: Option<Project>) -> NewItem {
        let (description, criteria) = template(kind);
        NewItem {
            kind,
            place,
            parent: None,
            title: TextEdit::new(""),
            description: TextEdit::new(description).rich(),
            criteria: TextEdit::new(criteria).rich(),
            estimate: TextEdit::new(""),
            sprint: None,
            area: None,
            assignee: None,
            tags: Vec::new(),
            priority: None,
            more: std::collections::BTreeMap::new(),
            review: None,
            before: Vec::new(),
        }
    }

    pub(super) fn touched(&self) -> bool {
        let (description, criteria) = template(self.kind);
        !self.title.text.trim().is_empty() || self.description.text != description || self.criteria.text != criteria || !self.estimate.text.trim().is_empty() || !self.tags.is_empty() || self.priority.is_some()
    }

    fn more_edits(&self) -> impl Iterator<Item = FieldEdit> + '_ {
        self.more.iter().filter(|(_, e)| !e.text.trim().is_empty()).map(|(name, e)| FieldEdit::text(name, e.text.trim()))
    }

    pub fn has_criteria(&self) -> bool {
        self.kind == "User Story"
    }

    pub fn problem(&self) -> Option<&'static str> {
        self.problems().into_iter().next()
    }

    /// Every problem of the base fields at once, so the dialog can name all of them.
    pub fn problems(&self) -> Vec<&'static str> {
        let blank = |edit: &TextEdit, start: &str| edit.text.trim().is_empty() || edit.text.trim() == start.trim();
        let mut out = Vec::new();
        if self.place.is_none() {
            out.push("Choose a project.");
        } else {
            if self.title.text.trim().is_empty() {
                out.push("Enter a title.");
            }
            if blank(&self.description, template(self.kind).0) {
                out.push("Write the description.");
            }
            if !self.estimate.text.trim().is_empty() && Hours::parse(&self.estimate.text).is_none() {
                out.push("Enter the estimate in hours, for example 6 or 1.5.");
            }
        }
        out
    }
}

impl App {
    pub(super) fn kept_new(&self, form: &NewItem) -> Fresh {
        let mut edits = Vec::new();
        for (name, text) in [(field::ITERATION, &form.sprint), (field::AREA, &form.area)] {
            edits.extend(text.as_ref().map(|t| FieldEdit::text(name, t)));
        }
        if let Some(name) = &form.assignee {
            edits.push(FieldEdit::text(field::ASSIGNEE, name));
        }
        if !form.estimate.text.trim().is_empty() {
            edits.push(FieldEdit::text(field::ESTIMATE, form.estimate.text.trim()));
        }
        if form.has_criteria() {
            edits.push(FieldEdit::html(field::CRITERIA, &export(&form.criteria)));
        }
        edits.extend(form.priority.map(|p| FieldEdit::new(field::PRIORITY, Some(xtstack_core::write::FieldValue::Number(f64::from(p))))));
        if !form.tags.is_empty() {
            edits.push(FieldEdit::tags(&form.tags));
        }
        edits.extend(form.more_edits());
        let parent = form.parent.as_ref().and_then(|key| key.rsplit('/').next()).and_then(|id| id.parse().ok());
        Fresh { kind: form.kind.into(), title: form.title.text.clone(), description: export(&form.description), edits, parent, links: Vec::new() }
    }

    pub(super) fn restore_new(&mut self, place: &Project, kept: &Fresh) {
        let Some(kind) = KINDS.into_iter().find(|k| *k == kept.kind) else { return };
        let mut form = NewItem::new(kind, Some(place.clone()));
        form.parent = kept.parent.map(|id| super::key_of(&place.org, id));
        form.title = TextEdit::new(kept.title.clone());
        form.description = read(&kept.description);
        for edit in &kept.edits {
            let text = edit.shown();
            match edit.field.as_str() {
                field::ITERATION => form.sprint = Some(text),
                field::AREA => form.area = Some(text),
                field::ASSIGNEE => form.assignee = Some(text),
                field::ESTIMATE => form.estimate = TextEdit::new(text),
                field::PRIORITY => form.priority = text.parse().ok(),
                field::TAGS => form.tags = text.split(';').map(|t| t.trim().to_owned()).filter(|t| !t.is_empty()).collect(),
                field::CRITERIA => {
                    if let Some(xtstack_core::write::FieldValue::Html(html)) = &edit.value {
                        form.criteria = read(html);
                    }
                }
                other if !other.starts_with("System.") => {
                    form.more.insert(other.to_owned(), TextEdit::new(text));
                }
                _ => {}
            }
        }
        self.creations.insert(form.parent.clone().unwrap_or_default(), form);
    }

    fn start_create(&mut self, kind: &'static str, place: Option<Project>, parent: Option<String>) {
        self.open_menu = None;
        self.notice = None;
        let slot = parent.clone().unwrap_or_default();
        let mut form = self.creations.remove(&slot).unwrap_or_else(|| NewItem::new(kind, place.clone()));
        if form.place.is_none() || parent.is_none() && place.is_some() {
            form.place = place;
        }
        form.parent = parent;
        form.review = None;
        self.create = Some(form);
        self.need_new_rules();
    }

    fn need_new_rules(&mut self) {
        let Some((place, kind)) = self.create.as_ref().and_then(|c| Some((c.place.clone()?, c.kind))) else { return };
        self.need_rules(place, kind.to_owned());
    }

    pub fn needed_fields(&self) -> Vec<FieldRule> {
        let Some((place, kind)) = self.create.as_ref().and_then(|c| Some((c.place.as_ref()?, c.kind))) else { return Vec::new() };
        let Some(info) = self.kind_rules(&place.org, &place.project, kind) else { return Vec::new() };
        let asked = [field::PRIORITY, field::ESTIMATE, field::REMAINING, field::CRITERIA];
        info.required().filter(|r| r.default.is_none() && !r.field.starts_with("System.") && !asked.contains(&r.field.as_str())).cloned().collect()
    }

    pub fn create_problem(&self) -> Option<String> {
        let form = self.create.as_ref()?;
        let mut problems: Vec<String> = form.problems().into_iter().map(str::to_owned).collect();
        let text = |name: &str| form.more.get(name).map(|e| e.text.trim()).unwrap_or_default();
        // Each of these has its own message under the field, so the footer only counts them.
        match self.needed_fields().iter().filter(|rule| text(&rule.field).is_empty()).count() {
            0 => {}
            1 => problems.push("1 required field needs a value.".into()),
            count => problems.push(format!("{count} required fields need a value.")),
        }
        (!problems.is_empty()).then(|| problems.join(" "))
    }

    pub fn open_new_item(&mut self) {
        let place = self.place();
        self.start_create("Task", place, None);
        self.open_board();
    }

    pub fn task_parent(&self) -> Option<usize> {
        let index = self.selected_index()?;
        let item = &self.items[index];
        if item.kind != "Task" {
            return Some(index);
        }
        self.card_parent(index)
    }

    pub fn open_add_task(&mut self) {
        let Some(index) = self.task_parent() else { return };
        let item = &self.items[index];
        let account = self.writes_as(&item.org, &item.project, false).unwrap_or_else(|| item.account.clone());
        let place = Project { org: item.org.clone(), project: item.project.clone(), account };
        let key = self.item_key(index);
        self.start_create("Task", Some(place), Some(key));
    }

    pub fn create_parent(&self) -> Option<usize> {
        self.index_of(self.create.as_ref()?.parent.as_ref()?)
    }

    pub fn set_create_kind(&mut self, kind: &'static str) {
        self.open_menu = None;
        let Some(form) = &mut self.create else { return };
        let (old, new) = (template(form.kind), template(kind));
        if form.description.text == old.0 {
            form.description = TextEdit::new(new.0).rich();
        }
        if form.criteria.text == old.1 {
            form.criteria = TextEdit::new(new.1).rich();
        }
        form.kind = kind;
        self.need_new_rules();
    }

    pub fn set_create_place(&mut self, at: usize) {
        self.open_menu = None;
        let place = self.place_at(at);
        if let Some(form) = &mut self.create {
            form.place = place;
            form.sprint = None;
            form.area = None;
            form.assignee = None;
        }
        self.need_new_rules();
    }

    fn known(&self, of: impl Fn(&xtstack_core::model::WorkItem) -> &str) -> Vec<(String, usize)> {
        let Some(place) = self.create.as_ref().and_then(|c| c.place.as_ref()) else { return Vec::new() };
        let mut found: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
        for item in self.items.iter().filter(|i| i.org.eq_ignore_ascii_case(&place.org) && i.project.eq_ignore_ascii_case(&place.project)) {
            if !of(item).is_empty() {
                *found.entry(of(item).to_owned()).or_default() += 1;
            }
        }
        found.into_iter().collect()
    }

    fn board_fits(&self) -> bool {
        let place = self.create.as_ref().and_then(|c| c.place.as_ref());
        matches!((place, &self.board.place), (Some(a), Some(b)) if a.org == b.org && a.project == b.project)
    }

    pub fn sprint_choices(&self) -> Vec<String> {
        let Some(place) = self.create.as_ref().and_then(|c| c.place.as_ref()) else { return Vec::new() };
        let mut out = vec![place.project.clone()];
        let planned = self.board.plan.sprints.iter().filter(|_| self.board_fits()).map(|s| s.path.clone());
        for path in planned.chain(self.known(|i| &i.iteration).into_iter().map(|k| k.0)) {
            if !out.contains(&path) {
                out.push(path);
            }
        }
        out
    }

    pub fn create_sprint(&self) -> String {
        let Some(form) = &self.create else { return String::new() };
        if let Some(path) = &form.sprint {
            return path.clone();
        }
        if let Some(parent) = self.create_parent().filter(|&i| !self.items[i].iteration.is_empty()) {
            return self.items[parent].iteration.clone();
        }
        let planned = if self.board_fits() { self.board.current().map(|s| s.path.clone()) } else { None };
        planned.or_else(|| form.place.as_ref().map(|p| p.project.clone())).unwrap_or_default()
    }

    pub fn area_choices(&self) -> Vec<String> {
        let Some(place) = self.create.as_ref().and_then(|c| c.place.as_ref()) else { return Vec::new() };
        let mut out = vec![place.project.clone()];
        out.extend(self.known(|i| &i.area).into_iter().map(|k| k.0).filter(|a| *a != place.project));
        out
    }

    pub fn create_area(&self) -> String {
        let Some(form) = &self.create else { return String::new() };
        if let Some(path) = &form.area {
            return path.clone();
        }
        if let Some(parent) = self.create_parent().filter(|&i| !self.items[i].area.is_empty()) {
            return self.items[parent].area.clone();
        }
        let common = self.known(|i| &i.area).into_iter().max_by_key(|k| k.1).map(|k| k.0);
        common.or_else(|| form.place.as_ref().map(|p| p.project.clone())).unwrap_or_default()
    }

    fn me(&self) -> String {
        let account = self.create.as_ref().and_then(|c| c.place.as_ref()).map(|p| p.account.as_str()).unwrap_or_default();
        self.accounts.iter().find(|a| a.sign_in_name.eq_ignore_ascii_case(account) || a.display_name == account).map_or_else(|| account.to_owned(), |a| a.display_name.clone())
    }

    pub fn people_choices(&self) -> Vec<String> {
        let me = self.me();
        let mut out = vec![me.clone(), "Nobody".to_owned()];
        out.extend(self.known(|i| &i.assigned_to).into_iter().map(|k| k.0).filter(|p| *p != me));
        out
    }

    pub fn create_assignee(&self) -> String {
        self.create.as_ref().and_then(|c| c.assignee.clone()).unwrap_or_else(|| self.me())
    }

    pub fn review_create(&mut self) {
        if self.create_problem().is_some() {
            return;
        }
        if let Some(form) = &mut self.create {
            form.review = Some(Instant::now());
            self.open_menu = None;
            self.skew = Duration::ZERO;
            self.out.snag = None;
        }
    }

    pub fn create_expired(&self) -> bool {
        self.create.as_ref().and_then(|c| c.review).is_some_and(|at| at.elapsed() + self.skew > REVIEW_LIMIT)
    }

    pub fn close_create(&mut self) {
        if self.is_sending() {
            return;
        }
        let Some(form) = self.create.take() else { return };
        if form.touched() {
            self.notice = Some(match &form.parent {
                Some(_) => "The new task is not created. Its text is kept: use Add task on the same story.".into(),
                None => "The new item is not created. Its text is kept until you close the app.".into(),
            });
            self.creations.insert(form.parent.clone().unwrap_or_default(), form);
        }
    }

    pub fn back_to_create(&mut self) {
        if self.is_sending() {
            return;
        }
        self.out.snag = None;
        if let Some(form) = &mut self.create {
            form.review = None;
        }
    }

    pub fn discard_create(&mut self) {
        self.create = None;
    }

    pub fn confirm_create(&mut self) {
        let Some(opened) = self.create.as_ref().and_then(|c| c.review) else { return };
        if !self.can_write() || self.create_expired() || self.is_sending() {
            return;
        }
        if self.sends() {
            let Some((place, item, before)) = self.fresh_item() else { return };
            if self.may_send(&place.org, &place.project, false) {
                self.transmit(Job::Create, Write::Create { place, items: vec![item], before }, opened);
            }
            return;
        }
        let Some(mut form) = self.create.take() else { return };
        form.review = None;
        self.notice = Some(format!("DEMO: nothing was sent and no {} was created. The text is kept.", form.kind));
        self.creations.insert(form.parent.clone().unwrap_or_default(), form);
    }

    pub fn person(&self, name: &str) -> Option<Person> {
        if name.is_empty() || name == "Nobody" {
            return None;
        }
        let known = self.library.people.values().find(|p| p.name == name || p.unique.eq_ignore_ascii_case(name)).cloned();
        Some(known.unwrap_or_else(|| Person { id: String::new(), name: name.into(), unique: if name.contains('@') { name.into() } else { String::new() } }))
    }

    fn fresh_item(&self) -> Option<(Project, Fresh, Vec<Row<WorkItem>>)> {
        let form = self.create.as_ref()?;
        let at = form.place.as_ref()?;
        let place = self.write_place(&at.org, &at.project, false)?;
        let hours = Hours::parse(&form.estimate.text);
        let mut edits = vec![FieldEdit::text(field::ITERATION, &self.create_sprint()), FieldEdit::text(field::AREA, &self.create_area()), person_edit(self.person(&self.create_assignee()))];
        if hours.is_some() {
            edits.push(FieldEdit::hours(field::ESTIMATE, hours));
            edits.push(FieldEdit::hours(field::REMAINING, hours));
        }
        if form.has_criteria() && !form.criteria.text.trim().is_empty() {
            edits.push(FieldEdit::html(field::CRITERIA, &export(&form.criteria)));
        }
        edits.extend(form.priority.map(|p| FieldEdit::new(field::PRIORITY, Some(xtstack_core::write::FieldValue::Number(f64::from(p))))));
        if !form.tags.is_empty() {
            edits.push(FieldEdit::tags(&form.tags));
        }
        let needed = self.needed_fields();
        edits.extend(form.more_edits().filter(|e| needed.iter().any(|r| r.field == e.field)));
        edits.retain(|e| e.value.is_some());
        let parent = self.create_parent().map(|i| self.items[i].id);
        let item = Fresh { kind: form.kind.into(), title: form.title.text.trim().into(), description: export(&form.description), edits, parent, links: Vec::new() };
        Some((place, item, form.before.clone()))
    }

    pub(super) fn created(&mut self, result: Result<Receipt, WriteError>, tx: &mut Tx) {
        let rows = match result {
            Ok(Receipt::Items(rows)) => rows,
            Ok(_) => return,
            Err(error) => return self.snag(error),
        };
        match rows.first() {
            Some(Row::Done(item)) => {
                let Some(form) = self.create.take() else { return };
                let line = format!("Created {} {}.", form.kind, item.id);
                let key = self.force_item(item.clone());
                if let Some(parent) = &form.parent {
                    self.details.remove(parent);
                }
                self.relist();
                self.read_lists();
                self.focus_screen(tx);
                self.tell(line, Act::Open(key));
            }
            Some(Row::Failed(error) | Row::Unsure(error)) => {
                let error = error.clone();
                self.snag(error);
                self.out.unsure = None;
                if let Some(form) = &mut self.create {
                    form.before = rows;
                }
            }
            _ => {}
        }
    }

    pub(super) fn read_lists(&mut self) {
        if self.refresher.is_some() {
            self.refresh();
        }
    }

    pub fn start_new_item(&mut self, tx: &mut Tx) {
        if self.screen == Screen::Sprint {
            self.open_add_task();
        } else {
            self.open_new_item();
        }
        if self.create.is_some() {
            tx.focus(CREATE_TITLE, true);
        }
    }
}
