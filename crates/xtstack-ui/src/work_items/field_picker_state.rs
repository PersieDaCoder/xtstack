use std::collections::BTreeSet;

use rune::{TextEdit, Tx};
use xtstack_core::data::write_edits::field;
use xtstack_core::model::{Account, Person, Project, WorkItem};
use xtstack_core::work_items::search_items::{Link, parse_link};
use xtstack_kit::base::ComboboxState;

use crate::app::{App, key_of};
use crate::data::read_queue_state::{Want, at};
use crate::work_items::item_draft_state::{BODIES, Line, Pick};
use crate::work_items::item_open_state::Pad;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Slot {
    Assignee,
    Sprint,
    Area,
    Tag,
    Priority,
    Parent,
    Extra(usize),
    NewAssignee,
    NewSprint,
    NewArea,
    NewTag,
    NewPriority,
    NewExtra(usize),
    ManyState,
    ManyAssignee,
    ManySprint,
    ManyArea,
    ManyTag,
    ManyPriority,
    Mention(Pad),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub id: String,
    pub name: String,
    pub about: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Extra {
    pub field: String,
    pub name: String,
    pub value: String,
    pub allowed: Vec<String>,
    pub number: bool,
    pub required: bool,
}

const NOBODY: &str = "nobody";
const NONE: &str = "none";

const NUMBERS: [&str; 4] =
    [field::COMPLETED, "Microsoft.VSTS.Scheduling.StoryPoints", "Microsoft.VSTS.Scheduling.Effort", "Microsoft.VSTS.Scheduling.Size"];

const SHOWN: [&str; 10] = [
    field::TITLE,
    field::STATE,
    field::ASSIGNEE,
    field::AREA,
    field::ITERATION,
    field::TAGS,
    field::PRIORITY,
    field::REMAINING,
    field::ESTIMATE,
    field::DESCRIPTION,
];

impl Slot {
    pub fn key(self) -> String {
        match self {
            Slot::Assignee => "pick-assignee".into(),
            Slot::Sprint => "pick-sprint".into(),
            Slot::Area => "pick-area".into(),
            Slot::Tag => "pick-tag".into(),
            Slot::Priority => "pick-priority".into(),
            Slot::Parent => "pick-parent".into(),
            Slot::Extra(at) => format!("pick-extra-{at}"),
            Slot::NewAssignee => "create-assignee".into(),
            Slot::NewSprint => "create-sprint".into(),
            Slot::NewArea => "create-area".into(),
            Slot::NewTag => "create-tag".into(),
            Slot::NewPriority => "create-priority".into(),
            Slot::NewExtra(at) => format!("create-extra-{at}"),
            Slot::ManyState => "many-state".into(),
            Slot::ManyAssignee => "many-assignee".into(),
            Slot::ManySprint => "many-sprint".into(),
            Slot::ManyArea => "many-area".into(),
            Slot::ManyTag => "many-tag".into(),
            Slot::ManyPriority => "many-priority".into(),
            Slot::Mention(pad) => format!("mention-{}", pad.tag()),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Slot::Assignee | Slot::NewAssignee | Slot::ManyAssignee => "Assignee",
            Slot::Sprint | Slot::NewSprint | Slot::ManySprint => "Sprint",
            Slot::Area | Slot::NewArea | Slot::ManyArea => "Area",
            Slot::Tag | Slot::NewTag | Slot::ManyTag => "Tags",
            Slot::Priority | Slot::NewPriority | Slot::ManyPriority => "Priority",
            Slot::Parent => "Parent",
            Slot::ManyState => "State",
            Slot::Extra(_) | Slot::NewExtra(_) => "Field",
            Slot::Mention(_) => "Mention",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Slot::Assignee | Slot::NewAssignee | Slot::ManyAssignee => "Type a name or a sign-in name",
            Slot::Mention(_) => "Type a name",
            Slot::Tag | Slot::NewTag | Slot::ManyTag => "Type a tag, also a new one",
            Slot::Parent => "Type an ID or a title",
            _ => "Type to filter",
        }
    }

    pub fn is_person(self) -> bool {
        matches!(self, Slot::Assignee | Slot::NewAssignee | Slot::ManyAssignee | Slot::Mention(_))
    }
}

fn plain(name: &str) -> Choice {
    Choice { id: name.to_owned(), name: name.to_owned(), about: String::new() }
}

impl App {
    pub fn chooser_words(&self, slot: Slot) -> String {
        self.choosers.get(&slot).map(|c| c.search().text.trim().to_owned()).unwrap_or_default()
    }

    pub fn is_choosing(&self) -> bool {
        self.choosers.values().any(ComboboxState::is_open)
    }

    fn item_place(&self) -> Option<Project> {
        let item = &self.items[self.selected_index()?];
        Some(Project { org: item.org.clone(), project: item.project.clone(), account: item.account.clone() })
    }

    pub fn slot_place(&self, slot: Slot) -> Option<Project> {
        match slot {
            Slot::NewAssignee
            | Slot::NewSprint
            | Slot::NewArea
            | Slot::NewTag
            | Slot::NewPriority
            | Slot::NewExtra(_)
            | Slot::Mention(Pad::NewDescription | Pad::NewCriteria) => self.create.as_ref()?.place.clone(),
            Slot::ManyState | Slot::ManyAssignee | Slot::ManySprint | Slot::ManyArea | Slot::ManyTag | Slot::ManyPriority => {
                self.many.as_ref()?.place.clone()
            }
            _ => self.item_place(),
        }
    }

    pub(crate) fn tick_choosers(&mut self) {
        let open = self.choosers.iter().find(|(_, state)| state.is_open()).map(|(slot, _)| *slot);
        if open != self.choosing {
            self.choosing = open;
            if let Some(slot) = open {
                self.seek_choice(slot);
            }
        }
    }

    pub fn seek_choice(&mut self, slot: Slot) {
        let words = self.chooser_words(slot);
        let Some(place) = self.slot_place(slot) else { return };
        match slot {
            Slot::Sprint | Slot::NewSprint | Slot::ManySprint => self.need_sprints(&place),
            Slot::Area | Slot::NewArea | Slot::ManyArea => self.need_areas(&place),
            Slot::Tag | Slot::NewTag | Slot::ManyTag => self.need_tags(&place),
            Slot::Extra(_) => {
                if let Some(index) = self.selected_index() {
                    self.need_item_choices(index);
                }
            }
            Slot::ManyState => self.need_kinds(&place.org, &place.project, &place.account),
            _ if slot.is_person() => self.seek_people(&place, &words),
            _ => {}
        }
    }

    fn paths_of(&self, place: &Project, of: fn(&WorkItem) -> &str, read: Option<&Vec<String>>) -> Vec<String> {
        let mut out: Vec<String> = read.cloned().unwrap_or_default();
        if out.is_empty() {
            out.push(place.project.clone());
            let seen: BTreeSet<&str> = self
                .items
                .iter()
                .filter(|i| i.org.eq_ignore_ascii_case(&place.org) && i.project.eq_ignore_ascii_case(&place.project))
                .map(of)
                .filter(|p| !p.is_empty() && *p != place.project)
                .collect();
            out.extend(seen.into_iter().map(str::to_owned));
        }
        out
    }

    fn people_for(&self, place: &Project, words: &str, mention: bool) -> Vec<Choice> {
        let mut out = Vec::new();
        let hit = |text: &str| words.is_empty() || text.to_lowercase().contains(&words.to_lowercase());
        if !mention {
            let mut mine: Vec<&Account> = self.accounts.iter().collect();
            let writer = self.writes_as(&place.org, &place.project, false).unwrap_or_default();
            mine.sort_by_key(|a| !a.sign_in_name.eq_ignore_ascii_case(&writer));
            for account in mine.into_iter().filter(|a| hit(&a.sign_in_name) || hit(&a.display_name)) {
                if !out.iter().any(|c: &Choice| c.id.eq_ignore_ascii_case(&account.sign_in_name)) {
                    out.push(Choice {
                        id: account.sign_in_name.clone(),
                        name: account.display_name.clone(),
                        about: format!("You, {}", account.sign_in_name),
                    });
                }
            }
            if hit("Nobody") {
                out.push(Choice { id: NOBODY.into(), name: "Nobody".into(), about: String::new() });
            }
        }
        for person in self.match_people(place, words).into_iter().filter(|p| !mention || !p.id.is_empty()) {
            if !out.iter().any(|c| c.id.eq_ignore_ascii_case(&person.unique)) {
                out.push(Choice {
                    id: if mention { person.id.clone() } else { person.unique.clone() },
                    name: person.name,
                    about: person.unique,
                });
            }
        }
        if mention {
            out.truncate(40);
            return out;
        }
        for person in self.known_people().into_iter().filter(|p| p.unique.is_empty() && hit(&p.name)) {
            if !out.iter().any(|c| c.name == person.name) {
                out.push(Choice { id: format!("name:{}", person.name), name: person.name, about: "Seen in your items".into() });
            }
        }
        if words.contains('@') && !words.contains(char::is_whitespace) && !out.iter().any(|c| c.id.eq_ignore_ascii_case(words)) {
            out.push(Choice {
                id: words.to_owned(),
                name: format!("Use {words}"),
                about: "The service checks this name when you send".into(),
            });
        }
        out.truncate(60);
        out
    }

    fn parents_for(&self, words: &str) -> Vec<Choice> {
        let Some(index) = self.selected_index() else { return Vec::new() };
        let item = &self.items[index];
        let mut out = vec![Choice { id: NONE.into(), name: "No parent".into(), about: String::new() }];
        let typed = match parse_link(words) {
            Some(Link::Bare(id)) => Some(id),
            Some(Link::Item { org, id }) if org.eq_ignore_ascii_case(&item.org) => Some(id),
            _ => None,
        };
        let words = words.to_lowercase();
        let rank = |kind: &str| ["Epic", "Feature", "User Story", "Bug", "Task"].iter().position(|k| *k == kind).unwrap_or(2);
        let fits = |i: &WorkItem| {
            i.org == item.org && i.project == item.project && i.id != item.id && (typed.is_some() || rank(&i.kind) < rank(&item.kind))
        };
        for (n, other) in self.items.iter().enumerate().filter(|(_, i)| fits(i)) {
            let hit = match typed {
                Some(id) => other.id == id,
                None => words.split_whitespace().all(|w| self.haystack[n].contains(w)),
            };
            if hit {
                out.push(Choice { id: other.id.to_string(), name: format!("{} {}", other.id, other.title), about: other.kind.clone() });
            }
            if out.len() > 40 {
                break;
            }
        }
        if let Some(id) = typed.filter(|id| *id != item.id && !out.iter().any(|c| c.id == id.to_string())) {
            out.push(Choice { id: id.to_string(), name: format!("Use {id}"), about: "This item is not loaded".into() });
        }
        out
    }

    pub fn slot_name(&self, slot: Slot) -> String {
        match slot {
            Slot::Extra(at) => self.selected_index().and_then(|i| self.extras(i).into_iter().nth(at)).map(|e| e.name).unwrap_or_default(),
            Slot::NewExtra(at) => self.needed_fields().into_iter().nth(at).map(|r| r.name).unwrap_or_default(),
            _ => slot.name().to_owned(),
        }
    }

    pub fn options_for(&self, slot: Slot) -> Vec<Choice> {
        let words = self.chooser_words(slot);
        let Some(place) = self.slot_place(slot) else { return Vec::new() };
        let here = at(&place.org, &place.project);
        let filter = |all: Vec<String>| -> Vec<Choice> {
            let low = words.to_lowercase();
            all.iter().filter(|name| low.split_whitespace().all(|w| name.to_lowercase().contains(w))).map(|name| plain(name)).collect()
        };
        match slot {
            _ if slot.is_person() => self.people_for(&place, &words, matches!(slot, Slot::Mention(_))),
            Slot::Sprint | Slot::NewSprint | Slot::ManySprint => {
                filter(self.paths_of(&place, |i| &i.iteration, self.library.sprints.get(&here)))
            }
            Slot::Area | Slot::NewArea | Slot::ManyArea => filter(self.paths_of(&place, |i| &i.area, self.library.areas.get(&here))),
            Slot::Priority | Slot::NewPriority | Slot::ManyPriority => {
                let mut out = filter(["1", "2", "3", "4"].map(str::to_owned).into());
                if slot != Slot::ManyPriority && words.is_empty() {
                    out.push(Choice { id: NONE.into(), name: "Not set".into(), about: String::new() });
                }
                out
            }
            Slot::Tag | Slot::NewTag | Slot::ManyTag => {
                let mut all: Vec<String> = self.library.tags.get(&here).cloned().unwrap_or_default();
                let have = self.slot_tags(slot);
                all.retain(|t| !have.iter().any(|h| h.eq_ignore_ascii_case(t)));
                let mut out = filter(all);
                out.truncate(60);
                let fresh = words.trim();
                let known = out.iter().map(|c| &c.name).chain(&have).any(|t| t.eq_ignore_ascii_case(fresh));
                if !fresh.is_empty() && !fresh.contains([';', ',']) && !known {
                    out.push(Choice { id: fresh.to_owned(), name: format!("Add the new tag {fresh}"), about: String::new() });
                }
                out
            }
            Slot::Parent => self.parents_for(&words),
            Slot::Extra(at) => {
                let extras = self.selected_index().map(|i| self.extras(i)).unwrap_or_default();
                let Some(extra) = extras.into_iter().nth(at) else { return Vec::new() };
                let mut out = filter(extra.allowed);
                if !extra.required && words.is_empty() {
                    out.push(Choice { id: NONE.into(), name: "Not set".into(), about: String::new() });
                }
                out
            }
            Slot::NewExtra(at) => filter(self.needed_fields().into_iter().nth(at).map(|r| r.allowed).unwrap_or_default()),
            Slot::ManyState => {
                let Some(many) = &self.many else { return Vec::new() };
                let all = self.shared_states(&many.items);
                filter(all)
            }
            _ => Vec::new(),
        }
    }

    fn slot_tags(&self, slot: Slot) -> Vec<String> {
        match slot {
            Slot::Tag => self.draft.as_ref().map(|d| d.tags.clone()).unwrap_or_default(),
            Slot::NewTag => self.create.as_ref().map(|c| c.tags.clone()).unwrap_or_default(),
            _ => self.many.as_ref().and_then(|m| m.tag.clone()).into_iter().collect(),
        }
    }

    pub fn choice_note(&self, slot: Slot) -> String {
        let Some(place) = self.slot_place(slot) else { return "Choose the project first.".into() };
        if slot.is_person() {
            let words = self.chooser_words(slot);
            return if words.chars().count() < 2 { "Type two letters of the name.".into() } else { self.people_note(&place, &words) };
        }
        let here = at(&place.org, &place.project);
        let want = match slot {
            Slot::Sprint | Slot::NewSprint | Slot::ManySprint => Want::Sprints(here),
            Slot::Area | Slot::NewArea | Slot::ManyArea => Want::Areas(here),
            Slot::Tag | Slot::NewTag | Slot::ManyTag => Want::Tags(here),
            _ => return "Nothing matches.".into(),
        };
        if self.library.is_reading(&want) {
            format!("Reading {}.", self.service())
        } else if let Some(error) = self.library.failed.get(&want) {
            error.clone()
        } else {
            "Nothing matches.".into()
        }
    }

    pub fn person_of(&self, id: &str) -> Option<Person> {
        if id == NOBODY {
            return None;
        }
        if let Some(name) = id.strip_prefix("name:") {
            return Some(Person { id: String::new(), name: name.to_owned(), unique: String::new() });
        }
        if let Some(known) = self.library.people.get(&id.to_lowercase()) {
            return Some(known.clone());
        }
        let name = self
            .accounts
            .iter()
            .find(|a| a.sign_in_name.eq_ignore_ascii_case(id))
            .map_or_else(|| id.to_owned(), |a| a.display_name.clone());
        Some(Person { id: String::new(), name, unique: id.to_owned() })
    }

    pub fn parent_now(&self) -> Option<u32> {
        let key = self.selected.as_ref()?;
        let known = self.details.get(key).and_then(|d| d.parent.as_ref()).map(|p| p.id);
        known.or_else(|| self.forms.get(key)?.relations.iter().find(|r| r.rel.ends_with("Hierarchy-Reverse"))?.item)
    }

    pub fn choose(&mut self, slot: Slot, id: &str, tx: &mut Tx) {
        let person = slot.is_person().then(|| self.person_of(id)).flatten();
        let old_parent = self.parent_now();
        let extra = if let Slot::Extra(at) = slot { self.selected_index().and_then(|i| self.extras(i).into_iter().nth(at)) } else { None };
        let was = self.selected_index().map(|i| self.items[i].assigned_to.clone()).unwrap_or_default();
        if let Slot::Mention(pad) = slot {
            self.mention(pad, id, tx);
            return;
        }
        let needed = if let Slot::NewExtra(at) = slot { self.needed_fields().into_iter().nth(at) } else { None };
        if let Some(form) = &mut self.create {
            match slot {
                Slot::NewExtra(_) => {
                    if let Some(rule) = needed {
                        form.more.insert(rule.field, TextEdit::new(id));
                    }
                }
                Slot::NewAssignee => {
                    form.assignee = Some(
                        person.as_ref().map_or("Nobody".into(), |p| if p.unique.is_empty() { p.name.clone() } else { p.unique.clone() }),
                    );
                    self.library.learn(person);
                    return;
                }
                Slot::NewSprint => form.sprint = Some(id.to_owned()),
                Slot::NewArea => form.area = Some(id.to_owned()),
                Slot::NewPriority => form.priority = id.parse().ok(),
                Slot::NewTag => form.tags.push(id.to_owned()),
                _ => {}
            }
        }
        if let Some(many) = &mut self.many {
            match slot {
                Slot::ManyState => many.state = Some(id.to_owned()),
                Slot::ManyAssignee => many.assignee = Some(person.clone()),
                Slot::ManySprint => many.sprint = Some(id.to_owned()),
                Slot::ManyArea => many.area = Some(id.to_owned()),
                Slot::ManyPriority => many.priority = id.parse().ok(),
                Slot::ManyTag => many.tag = Some(id.to_owned()),
                _ => {}
            }
        }
        let Some(draft) = &mut self.draft else { return };
        match slot {
            Slot::Assignee => {
                let same = person.as_ref().map_or("", |p| p.name.as_str()) == was;
                draft.assignee = (!same).then_some(person);
            }
            Slot::Sprint => draft.sprint = id.to_owned(),
            Slot::Area => draft.area = id.to_owned(),
            Slot::Tag => draft.tags.push(id.to_owned()),
            Slot::Priority => draft.priority = id.parse().ok(),
            Slot::Parent => {
                let new = id.parse().ok();
                draft.parent = (new != old_parent).then_some((old_parent, new));
            }
            Slot::Extra(_) => {
                if let Some(extra) = extra {
                    let new = if id == NONE { String::new() } else { id.to_owned() };
                    if new == extra.value {
                        draft.picks.remove(&extra.field);
                    } else {
                        draft.picks.insert(extra.field, Pick { name: extra.name, old: extra.value, new, number: false });
                    }
                }
            }
            _ => {}
        }
    }

    pub fn drop_tag(&mut self, slot: Slot, tag: &str) {
        match slot {
            Slot::NewTag => {
                if let Some(form) = &mut self.create {
                    form.tags.retain(|t| t != tag);
                }
            }
            _ => {
                if let Some(draft) = &mut self.draft {
                    draft.tags.retain(|t| t != tag);
                }
            }
        }
    }

    pub fn chosen(&self, slot: Slot) -> (String, String) {
        let same = |text: String| (text.clone(), text);
        let priority = |p: Option<u32>| p.map_or((NONE.to_owned(), "Not set".to_owned()), |p| same(p.to_string()));
        let unset = || (String::new(), "Keep".to_owned());
        let person =
            |p: &Option<Person>| p.as_ref().map_or((NOBODY.to_owned(), "Nobody".to_owned()), |p| (p.unique.clone(), p.name.clone()));
        match slot {
            Slot::Assignee => {
                if let Some(new) = self.draft.as_ref().and_then(|d| d.assignee.as_ref()) {
                    return person(new);
                }
                let now = self.selected_index().map(|i| self.items[i].assigned_to.clone()).unwrap_or_default();
                if now.is_empty() { (NOBODY.into(), "Nobody".into()) } else { (String::new(), now) }
            }
            Slot::Sprint => same(self.draft.as_ref().map(|d| d.sprint.clone()).unwrap_or_default()),
            Slot::Area => same(self.draft.as_ref().map(|d| d.area.clone()).unwrap_or_default()),
            Slot::Priority => priority(self.draft.as_ref().and_then(|d| d.priority)),
            Slot::Parent => {
                let now = self.draft.as_ref().and_then(|d| d.parent).map_or_else(|| self.parent_now(), |p| p.1);
                let Some(id) = now else { return (NONE.into(), "No parent".into()) };
                let title = self
                    .selected_index()
                    .and_then(|i| self.index_of(&key_of(&self.items[i].org, id)))
                    .map(|i| self.items[i].title.clone())
                    .unwrap_or_default();
                (id.to_string(), format!("{id} {title}").trim().to_owned())
            }
            Slot::Extra(at) => {
                let Some(extra) = self.selected_index().and_then(|i| self.extras(i).into_iter().nth(at)) else {
                    return same(String::new());
                };
                let now = self.draft.as_ref().and_then(|d| d.picks.get(&extra.field)).map_or(extra.value, |p| p.new.clone());
                if now.is_empty() { (NONE.into(), "Not set".into()) } else { same(now) }
            }
            Slot::Tag | Slot::NewTag => (String::new(), "Add a tag".into()),
            Slot::NewAssignee => {
                let name = self.create_assignee();
                let shown = self.person(&name).map_or(name.clone(), |p| p.name);
                (name, shown)
            }
            Slot::NewSprint => same(self.create_sprint()),
            Slot::NewArea => same(self.create_area()),
            Slot::NewExtra(at) => {
                let field = self.needed_fields().into_iter().nth(at).map(|r| r.field).unwrap_or_default();
                let now = self.create.as_ref().and_then(|c| c.more.get(&field)).map(|e| e.text.clone()).unwrap_or_default();
                if now.is_empty() { (String::new(), "Choose".into()) } else { same(now) }
            }
            Slot::NewPriority => priority(self.create.as_ref().and_then(|c| c.priority)),
            Slot::ManyState => self.many.as_ref().and_then(|m| m.state.clone()).map_or_else(unset, same),
            Slot::ManyAssignee => self.many.as_ref().and_then(|m| m.assignee.as_ref()).map_or_else(unset, person),
            Slot::ManySprint => self.many.as_ref().and_then(|m| m.sprint.clone()).map_or_else(unset, same),
            Slot::ManyArea => self.many.as_ref().and_then(|m| m.area.clone()).map_or_else(unset, same),
            Slot::ManyPriority => self.many.as_ref().and_then(|m| m.priority).map_or_else(unset, |p| same(p.to_string())),
            Slot::ManyTag => self.many.as_ref().and_then(|m| m.tag.clone()).map_or_else(unset, same),
            Slot::Mention(_) => (String::new(), "@".into()),
        }
    }

    pub fn extras(&self, index: usize) -> Vec<Extra> {
        let item = &self.items[index];
        let (Some(info), Some(form)) = (self.kind_rules(&item.org, &item.project, &item.kind), self.form_of(index)) else {
            return Vec::new();
        };
        let mut out: Vec<Extra> = info
            .fields
            .iter()
            .filter(|f| !SHOWN.contains(&f.field.as_str()) && !f.field.starts_with("System.") && !f.field.starts_with("WEF_"))
            .filter_map(|f| {
                let number = NUMBERS.contains(&f.field.as_str());
                let listed = !f.allowed.is_empty();
                let dates = [field::START, field::FINISH].contains(&f.field.as_str());
                let long = BODIES.iter().any(|b| b.field() == f.field);
                (!dates && !long && (listed || number || f.required)).then(|| Extra {
                    field: f.field.clone(),
                    name: f.name.clone(),
                    value: form.value(&f.field).to_owned(),
                    allowed: f.allowed.clone(),
                    number,
                    required: f.required,
                })
            })
            .collect();
        out.sort_by_key(|e| (!e.required, e.name.clone()));
        out
    }

    pub fn extra_edit(&mut self, at: usize) -> Option<&mut TextEdit> {
        let extra = self.extras(self.selected_index()?).into_iter().nth(at)?;
        let line = self.draft.as_mut()?.lines.entry(extra.field).or_insert_with(|| Line {
            name: extra.name,
            edit: TextEdit::new(extra.value.clone()),
            old: extra.value,
            number: extra.number,
        });
        Some(&mut line.edit)
    }
}
