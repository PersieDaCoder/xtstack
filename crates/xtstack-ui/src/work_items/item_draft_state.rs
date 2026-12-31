use std::collections::BTreeMap;

use rune::TextEdit;
use xtstack_core::data::write_edits::{FieldEdit, FieldValue, ItemPatch, ItemRel, LinkEdit, field};
use xtstack_core::dates::{Day, typed};
use xtstack_core::html::to_text;
use xtstack_core::model::{Hours, ItemForm, Person, WorkItem};

use crate::widgets::rich_text::Rich;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Title,
    Remaining,
    Estimate,
    Start,
    Finish,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Body {
    Description,
    Criteria,
    Repro,
}

impl Body {
    pub fn name(self) -> &'static str {
        match self {
            Body::Description => "Description",
            Body::Criteria => "Acceptance criteria",
            Body::Repro => "Repro steps",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Body::Description => "description",
            Body::Criteria => "criteria",
            Body::Repro => "repro",
        }
    }

    pub fn field(self) -> &'static str {
        match self {
            Body::Description => field::DESCRIPTION,
            Body::Criteria => field::CRITERIA,
            Body::Repro => field::REPRO,
        }
    }
}

pub const BODIES: [Body; 3] = [Body::Repro, Body::Description, Body::Criteria];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pick {
    pub name: String,
    pub old: String,
    pub new: String,
    pub number: bool,
}

#[derive(Clone)]
pub struct Line {
    pub name: String,
    pub old: String,
    pub edit: TextEdit,
    pub number: bool,
}

pub fn link_name(link: &LinkEdit) -> String {
    match link {
        LinkEdit::Parent(id) => format!("Link: parent {}", or_none(*id)),
        LinkEdit::Item { rel, id } => format!("Link: {} {id}", rel_name(*rel)),
        LinkEdit::Web { url, .. } => format!("Link: {url}"),
        LinkEdit::File { name, .. } => format!("File: {name}"),
        LinkEdit::PullRequest { id, .. } => format!("Link: pull request {id}"),
        LinkEdit::Remove { rel, url } if rel == "AttachedFile" => format!("File: {}", url.rsplit("fileName=").next().unwrap_or(url)),
        LinkEdit::Remove { url, .. } => format!("Link: {url}"),
    }
}

pub const RELS: [ItemRel; 6] =
    [ItemRel::Related, ItemRel::Child, ItemRel::Predecessor, ItemRel::Successor, ItemRel::Duplicate, ItemRel::DuplicateOf];

pub fn rel_name(rel: ItemRel) -> &'static str {
    match rel {
        ItemRel::Related => "Related",
        ItemRel::Child => "Child",
        ItemRel::Predecessor => "Predecessor",
        ItemRel::Successor => "Successor",
        ItemRel::Duplicate => "Duplicate",
        ItemRel::DuplicateOf => "Duplicate of",
    }
}

#[derive(Clone)]
pub struct Draft {
    pub state: String,
    pub title: TextEdit,
    pub remaining: TextEdit,
    pub estimate: TextEdit,
    pub start: TextEdit,
    pub finish: TextEdit,
    pub description: Rich,
    pub criteria: Rich,
    pub repro: Option<Rich>,
    pub assignee: Option<Option<Person>>,
    pub sprint: String,
    pub area: String,
    pub tags: Vec<String>,
    pub priority: Option<u32>,
    pub parent: Option<(Option<u32>, Option<u32>)>,
    pub picks: BTreeMap<String, Pick>,
    pub lines: BTreeMap<String, Line>,
    pub links: Vec<LinkEdit>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub field: String,
    pub old: String,
    pub new: String,
    pub server: Option<String>,
    pub mine: bool,
}

pub fn is_long(name: &str) -> bool {
    BODIES.iter().any(|b| b.name() == name)
}

fn number(value: Option<Hours>) -> String {
    value.map(|v| v.to_string()).unwrap_or_default()
}

fn day_part(value: &Option<String>) -> String {
    value.as_deref().map(|v| v.get(..10).unwrap_or(v).to_owned()).unwrap_or_default()
}

pub fn plain_hours(text: &str) -> String {
    Hours::parse(text).map_or_else(|| text.trim().to_owned(), |h| h.to_string())
}

pub fn tags_of(item: &WorkItem) -> Vec<String> {
    item.tags.split(';').map(str::trim).filter(|t| !t.is_empty()).map(str::to_owned).collect()
}

fn or_nobody(name: &str) -> String {
    if name.is_empty() { "Nobody".into() } else { name.into() }
}

fn or_none(id: Option<u32>) -> String {
    id.map_or("None".into(), |id| id.to_string())
}

fn rank(value: Option<u32>) -> String {
    value.map(|v| v.to_string()).unwrap_or_default()
}

fn facts(item: &WorkItem) -> Vec<(&'static str, String)> {
    vec![
        ("State", item.state.clone()),
        ("Title", item.title.clone()),
        ("Assignee", or_nobody(&item.assigned_to)),
        ("Sprint", item.iteration.clone()),
        ("Area", item.area.clone()),
        ("Tags", tags_of(item).join("; ")),
        ("Priority", rank(item.priority)),
        ("Remaining", number(item.remaining_work)),
        ("Estimate", number(item.original_estimate)),
        ("Start date", day_part(&item.start_date)),
        ("Finish date", day_part(&item.finish_date)),
    ]
}

pub fn differences(old: &WorkItem, new: &WorkItem) -> Vec<Change> {
    let mut out: Vec<Change> = facts(old)
        .into_iter()
        .zip(facts(new))
        .filter(|(a, b)| a.1 != b.1)
        .map(|(a, b)| Change { field: a.0.into(), old: a.1, new: b.1, server: None, mine: true })
        .collect();
    for (body, a, b) in
        [(Body::Description, &old.description_html, &new.description_html), (Body::Criteria, &old.acceptance_html, &new.acceptance_html)]
    {
        if a != b {
            out.push(Change { field: body.name().into(), old: to_text(a), new: to_text(b), server: None, mine: true });
        }
    }
    out
}

impl Draft {
    pub fn new(item: &WorkItem) -> Draft {
        Draft {
            state: item.state.clone(),
            title: TextEdit::new(item.title.clone()),
            remaining: TextEdit::new(number(item.remaining_work)),
            estimate: TextEdit::new(number(item.original_estimate)),
            start: TextEdit::new(day_part(&item.start_date)),
            finish: TextEdit::new(day_part(&item.finish_date)),
            description: Rich::new(&item.description_html),
            criteria: Rich::new(&item.acceptance_html),
            repro: None,
            assignee: None,
            sprint: item.iteration.clone(),
            area: item.area.clone(),
            tags: tags_of(item),
            priority: item.priority,
            parent: None,
            picks: BTreeMap::new(),
            lines: BTreeMap::new(),
            links: Vec::new(),
        }
    }

    pub fn field(&self, field: Field) -> &TextEdit {
        match field {
            Field::Title => &self.title,
            Field::Remaining => &self.remaining,
            Field::Estimate => &self.estimate,
            Field::Start => &self.start,
            Field::Finish => &self.finish,
        }
    }

    pub fn field_mut(&mut self, field: Field) -> &mut TextEdit {
        match field {
            Field::Title => &mut self.title,
            Field::Remaining => &mut self.remaining,
            Field::Estimate => &mut self.estimate,
            Field::Start => &mut self.start,
            Field::Finish => &mut self.finish,
        }
    }

    pub fn body(&self, body: Body) -> Option<&Rich> {
        match body {
            Body::Description => Some(&self.description),
            Body::Criteria => Some(&self.criteria),
            Body::Repro => self.repro.as_ref(),
        }
    }

    pub fn body_mut(&mut self, body: Body) -> Option<&mut Rich> {
        match body {
            Body::Description => Some(&mut self.description),
            Body::Criteria => Some(&mut self.criteria),
            Body::Repro => self.repro.as_mut(),
        }
    }

    pub fn take_form(&mut self, form: &ItemForm) {
        let html = form.value(field::REPRO);
        if (form.item.kind == "Bug" || !html.is_empty()) && self.repro.as_ref().is_none_or(|r| !r.changed()) {
            self.repro = Some(Rich::new(html));
        }
    }

    pub fn changes(&self, item: &WorkItem) -> Vec<Change> {
        let mut out = Vec::new();
        let mut add = |field: &str, old: &str, new: &str| {
            if old != new {
                out.push(Change { field: field.into(), old: old.into(), new: new.into(), server: None, mine: true });
            }
        };
        add("State", &item.state, &self.state);
        add("Title", &item.title, &self.title.text);
        if let Some(person) = &self.assignee {
            add("Assignee", &or_nobody(&item.assigned_to), person.as_ref().map_or("Nobody", |p| p.name.as_str()));
        }
        add("Sprint", &item.iteration, &self.sprint);
        add("Area", &item.area, &self.area);
        add("Tags", &tags_of(item).join("; "), &self.tags.join("; "));
        add("Priority", &rank(item.priority), &rank(self.priority));
        if let Some((old, new)) = self.parent {
            add("Parent", &or_none(old), &or_none(new));
        }
        add("Remaining", &number(item.remaining_work), &plain_hours(&self.remaining.text));
        add("Estimate", &number(item.original_estimate), &plain_hours(&self.estimate.text));
        add("Start date", &day_part(&item.start_date), &self.start.text);
        add("Finish date", &day_part(&item.finish_date), &self.finish.text);
        for pick in self.picks.values() {
            add(&pick.name, &pick.old, &pick.new);
        }
        for line in self.lines.values() {
            let new = if line.number { plain_hours(&line.edit.text) } else { line.edit.text.trim().to_owned() };
            add(&line.name, &line.old, &new);
        }
        for link in &self.links {
            let gone = matches!(link, LinkEdit::Remove { .. });
            add(&link_name(link), if gone { "Linked" } else { "" }, if gone { "" } else { "Linked" });
        }
        for body in BODIES {
            if let Some(rich) = self.body(body).filter(|r| r.changed()) {
                out.push(Change { field: body.name().into(), old: rich.old_text(), new: rich.text(), server: None, mine: true });
            }
        }
        out
    }

    pub fn reset(&mut self, name: &str, item: &WorkItem) {
        let mut base = Draft::new(item);
        base.repro = self.repro.as_ref().map(|r| Rich::new(r.source()));
        self.copy(name, &base);
        if name == "Assignee" {
            self.assignee = None;
        }
        if name == "Parent" {
            self.parent = None;
        }
        self.picks.retain(|_, pick| pick.name != name);
        self.lines.retain(|_, line| line.name != name);
        self.links.retain(|link| link_name(link) != name);
    }

    fn copy(&mut self, name: &str, from: &Draft) {
        match name {
            "State" => self.state.clone_from(&from.state),
            "Title" => self.title = from.title.clone(),
            "Assignee" => self.assignee.clone_from(&from.assignee),
            "Sprint" => self.sprint.clone_from(&from.sprint),
            "Area" => self.area.clone_from(&from.area),
            "Tags" => self.tags.clone_from(&from.tags),
            "Priority" => self.priority = from.priority,
            "Parent" => self.parent = from.parent,
            "Remaining" => self.remaining = from.remaining.clone(),
            "Estimate" => self.estimate = from.estimate.clone(),
            "Start date" => self.start = from.start.clone(),
            "Finish date" => self.finish = from.finish.clone(),
            "Description" => self.description = from.description.clone(),
            "Acceptance criteria" => self.criteria = from.criteria.clone(),
            "Repro steps" => self.repro.clone_from(&from.repro),
            _ => {
                self.picks.extend(from.picks.iter().filter(|(_, p)| p.name == name).map(|(k, p)| (k.clone(), p.clone())));
                self.lines.extend(from.lines.iter().filter(|(_, l)| l.name == name).map(|(k, l)| (k.clone(), l.clone())));
                self.links.extend(from.links.iter().filter(|l| link_name(l) == name).cloned());
            }
        }
    }

    pub fn rebase(&self, item: &WorkItem, server: &WorkItem) -> Result<Draft, String> {
        let mut next = Draft::new(server);
        next.repro.clone_from(&self.repro);
        for change in self.changes(item) {
            let html = match change.field.as_str() {
                "Description" => Some((&self.description, &server.description_html)),
                "Acceptance criteria" => Some((&self.criteria, &server.acceptance_html)),
                _ => None,
            };
            let Some((mine, theirs)) = html else {
                next.copy(&change.field, self);
                continue;
            };
            let Some(joined) = mine.over(theirs) else {
                return Err(format!(
                    "{} has a new layout on the server, so your text cannot be put into it. Copy your text, take this change out and write it again.",
                    change.field
                ));
            };
            if change.field == "Description" {
                next.description = joined;
            } else {
                next.criteria = joined;
            }
        }
        Ok(next)
    }

    pub fn patch(&self, item: &WorkItem, account: &str) -> ItemPatch {
        let mut patch = ItemPatch::new(item, account);
        for change in self.changes(item) {
            let edit = match change.field.as_str() {
                "State" => FieldEdit::text(field::STATE, &self.state),
                "Title" => FieldEdit::text(field::TITLE, self.title.text.trim()),
                "Assignee" => person_edit(self.assignee.clone().flatten()),
                "Sprint" => FieldEdit::text(field::ITERATION, &self.sprint),
                "Area" => FieldEdit::text(field::AREA, &self.area),
                "Tags" => FieldEdit::tags(&self.tags),
                "Priority" => FieldEdit::new(field::PRIORITY, self.priority.map(|p| FieldValue::Number(f64::from(p)))),
                "Remaining" => FieldEdit::hours(field::REMAINING, Hours::parse(&self.remaining.text)),
                "Estimate" => FieldEdit::hours(field::ESTIMATE, Hours::parse(&self.estimate.text)),
                "Start date" => FieldEdit::day(field::START, Day::from_iso(&self.start.text)),
                "Finish date" => FieldEdit::day(field::FINISH, Day::from_iso(&self.finish.text)),
                "Parent" => {
                    patch = patch.link(LinkEdit::Parent(self.parent.and_then(|p| p.1)));
                    continue;
                }
                name => match BODIES.into_iter().find(|b| b.name() == name) {
                    Some(body) => FieldEdit::html(body.field(), &self.body(body).map(Rich::html).unwrap_or_default()),
                    None => {
                        for (field, pick) in self.picks.iter().filter(|(_, p)| p.name == name) {
                            let value = if pick.number {
                                pick.new.parse().ok().map(FieldValue::Number)
                            } else {
                                (!pick.new.is_empty()).then(|| FieldValue::Text(pick.new.clone()))
                            };
                            patch = patch.with(FieldEdit::new(field, value));
                        }
                        for (field, line) in self.lines.iter().filter(|(_, l)| l.name == name) {
                            let text = line.edit.text.trim();
                            let value = if line.number {
                                Hours::parse(text).map(|h| FieldValue::Number(h.get()))
                            } else {
                                (!text.is_empty()).then(|| FieldValue::Text(text.to_owned()))
                            };
                            patch = patch.with(FieldEdit::new(field, value));
                        }
                        for link in self.links.iter().filter(|l| link_name(l) == name) {
                            patch = patch.link(link.clone());
                        }
                        continue;
                    }
                },
            };
            patch = patch.with(edit);
        }
        patch
    }

    pub fn problem_in(&self, field: Field, today: Day) -> Option<&'static str> {
        let text = self.field(field).text.trim();
        match field {
            Field::Title if text.is_empty() => Some("Enter a title."),
            Field::Title if text.chars().count() > 255 => Some("The title has more than 255 characters."),
            Field::Remaining | Field::Estimate if !text.is_empty() && Hours::parse(text).is_none() => {
                Some("Enter hours, for example 6 or 1.5.")
            }
            Field::Start | Field::Finish if !text.is_empty() && typed(text, today).is_none() => {
                Some("Enter a date: 2026-12-28, 28/12, 28, today or +3.")
            }
            _ => None,
        }
    }

    pub fn problem(&self, today: Day) -> Option<&'static str> {
        let field = [Field::Title, Field::Remaining, Field::Estimate, Field::Start, Field::Finish]
            .into_iter()
            .find_map(|f| self.problem_in(f, today));
        let lossy = || {
            BODIES.into_iter().filter_map(|b| self.body(b)).any(Rich::loses).then_some(
                "This text has formatting that the app cannot send without a loss. Undo the last change, or edit it in Azure DevOps.",
            )
        };
        let number = || {
            self.lines
                .values()
                .any(|l| l.number && !l.edit.text.trim().is_empty() && Hours::parse(&l.edit.text).is_none())
                .then_some("Enter a number, for example 3 or 1.5.")
        };
        field.or_else(number).or_else(lossy)
    }

    pub fn settle_dates(&mut self, today: Day) {
        for field in [Field::Start, Field::Finish] {
            let edit = self.field_mut(field);
            if let Some(day) = typed(&edit.text, today).map(|d| d.to_string()).filter(|d| *d != edit.text) {
                edit.replace_text_recorded(day);
            }
        }
    }
}

pub fn person_edit(person: Option<Person>) -> FieldEdit {
    match person {
        Some(person) if person.unique.is_empty() => FieldEdit::text(field::ASSIGNEE, &person.name),
        person => FieldEdit::assignee(person),
    }
}

pub fn put(item: &mut WorkItem, patch: &ItemPatch) {
    for edit in &patch.edits {
        let shown = edit.shown();
        let html = || if let Some(FieldValue::Html(html)) = &edit.value { html.clone() } else { shown.clone() };
        let day = || (!shown.is_empty()).then(|| shown.clone());
        match edit.field.as_str() {
            field::STATE => item.state = shown,
            field::TITLE => item.title = shown,
            field::ASSIGNEE => item.assigned_to = shown,
            field::ITERATION => item.iteration = shown,
            field::AREA => item.area = shown,
            field::TAGS => item.tags = shown,
            field::PRIORITY => item.priority = shown.parse().ok(),
            field::REMAINING => item.remaining_work = Hours::parse(&shown),
            field::ESTIMATE => item.original_estimate = Hours::parse(&shown),
            field::START => item.start_date = day(),
            field::FINISH => item.finish_date = day(),
            field::DESCRIPTION => item.description_html = html(),
            field::CRITERIA => item.acceptance_html = html(),
            _ => {}
        }
    }
}
