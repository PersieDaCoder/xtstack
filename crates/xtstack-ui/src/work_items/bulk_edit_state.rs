use rune::{TextEdit, Tx};
use xtstack_core::data::write_dispatch::{Row, Write};
use xtstack_core::data::write_edits::{FieldEdit, FieldValue, NewItem as Fresh, field};
use xtstack_core::model::{Hours, Person, Project};

use crate::app::App;
use crate::data::write_queue_state::{Plan, Then};
use crate::widgets::rich_text::export;
use crate::work_items::item_draft_state::{Draft, person_edit, plain_hours};

#[derive(Default)]
pub struct Many {
    pub place: Option<Project>,
    pub items: Vec<String>,
    pub state: Option<String>,
    pub assignee: Option<Option<Person>>,
    pub sprint: Option<String>,
    pub area: Option<String>,
    pub priority: Option<u32>,
    pub tag: Option<String>,
    pub remaining: TextEdit,
    pub estimate: TextEdit,
}

impl Many {
    pub fn problem(&self) -> Option<&'static str> {
        let bad = |edit: &TextEdit| !edit.text.trim().is_empty() && Hours::parse(&edit.text).is_none();
        if bad(&self.remaining) || bad(&self.estimate) {
            return Some("Enter hours, for example 6 or 1.5.");
        }
        self.is_empty().then_some("Choose at least one change.")
    }

    pub fn is_empty(&self) -> bool {
        self.state.is_none()
            && self.assignee.is_none()
            && self.sprint.is_none()
            && self.area.is_none()
            && self.priority.is_none()
            && self.tag.is_none()
            && self.remaining.text.trim().is_empty()
            && self.estimate.text.trim().is_empty()
    }
}

#[derive(Default)]
pub struct SplitRow {
    pub title: TextEdit,
    pub hours: TextEdit,
    pub done: TextEdit,
}

impl SplitRow {
    pub fn is_empty(&self) -> bool {
        self.title.text.trim().is_empty() && self.hours.text.trim().is_empty() && self.done.text.trim().is_empty()
    }
}

pub struct Split {
    pub parent: String,
    pub rows: Vec<SplitRow>,
}

impl Split {
    pub fn problem(&self) -> Option<String> {
        if self.rows.iter().all(SplitRow::is_empty) {
            return Some("Enter the first task.".into());
        }
        self.rows.iter().enumerate().filter(|(_, r)| !r.is_empty()).find_map(|(i, row)| {
            if row.title.text.trim().is_empty() {
                Some(format!("Task {} has no title.", i + 1))
            } else if row.title.text.trim().chars().count() > 255 {
                Some(format!("The title of task {} has more than 255 characters.", i + 1))
            } else if Hours::parse(&row.hours.text).is_none() {
                Some(format!("Task {} needs an estimate in hours.", i + 1))
            } else {
                None
            }
        })
    }

    pub fn total(&self) -> f64 {
        self.rows.iter().filter_map(|r| Hours::parse(&r.hours.text)).map(|h| h.get()).sum()
    }
}

pub fn side_tag(title: &str) -> Option<&'static str> {
    let head = title.trim_start().trim_start_matches('[').to_uppercase();
    ["FE", "BE", "AI"].into_iter().find(|tag| head.strip_prefix(tag).is_some_and(|rest| rest.starts_with([']', ':', ' ', '-'])))
}

impl App {
    pub fn flip_mark(&mut self, key: &str) {
        if !self.marked.remove(key) {
            self.marked.insert(key.to_owned());
        }
    }

    pub fn mark_all(&mut self) {
        let keys: Vec<String> = (0..self.listed_len().min(200)).filter_map(|at| self.listed_at(at)).map(|i| self.item_key(i)).collect();
        self.marked.extend(keys);
    }

    pub fn shared_states(&self, items: &[String]) -> Vec<String> {
        let mut out: Option<Vec<String>> = None;
        for index in items.iter().filter_map(|k| self.index_of(k)) {
            let next = self.next_states(index);
            out = Some(match out {
                Some(have) => have.into_iter().filter(|s| next.contains(s)).collect(),
                None => next,
            });
        }
        out.unwrap_or_default()
    }

    pub fn open_many(&mut self) {
        let items: Vec<String> = self.marked.iter().filter(|k| self.index_of(k).is_some()).cloned().collect();
        let Some(first) = items.first().and_then(|k| self.index_of(k)) else { return };
        let one = &self.items[first];
        let place = Project { org: one.org.clone(), project: one.project.clone(), account: one.account.clone() };
        let same =
            items.iter().filter_map(|k| self.index_of(k)).all(|i| self.items[i].org == place.org && self.items[i].project == place.project);
        if !same {
            self.notice = Some("The marked items are in different projects. Mark items of one project.".into());
            return;
        }
        if let Some(edited) = items.iter().find(|k| self.is_edited(k)) {
            self.notice = Some(format!("{edited} has unsent changes. Send or undo them first."));
            return;
        }
        self.need_kinds(&place.org, &place.project, &place.account);
        self.many = Some(Many { place: Some(place), items, ..Many::default() });
        self.open_menu = None;
    }

    pub fn plan_many(&mut self) {
        let Some(many) = self.many.as_ref().filter(|m| m.problem().is_none()) else { return };
        let Some(at) = &many.place else { return };
        let place = self.write_place(&at.org, &at.project, false).unwrap_or_else(|| at.clone());
        let mut patches = Vec::new();
        let mut names = Vec::new();
        for index in many.items.iter().filter_map(|k| self.index_of(k)) {
            let item = &self.items[index];
            let mut draft = Draft::new(item);
            if let Some(state) = &many.state {
                draft.state.clone_from(state);
            }
            if let Some(person) = &many.assignee {
                draft.assignee = Some(person.clone());
            }
            if let Some(path) = &many.sprint {
                draft.sprint.clone_from(path);
            }
            if let Some(path) = &many.area {
                draft.area.clone_from(path);
            }
            if many.priority.is_some() {
                draft.priority = many.priority;
            }
            if let Some(tag) = many.tag.as_ref().filter(|t| !draft.tags.iter().any(|h| h.eq_ignore_ascii_case(t))) {
                draft.tags.push(tag.clone());
            }
            for (from, to) in [(&many.remaining, &mut draft.remaining), (&many.estimate, &mut draft.estimate)] {
                if !from.text.trim().is_empty() {
                    *to = from.clone();
                }
            }
            let patch = draft.patch(item, &place.account);
            if patch.edits.is_empty() {
                continue;
            }
            let changes: Vec<String> = draft
                .changes(item)
                .iter()
                .map(|c| {
                    format!(
                        "{}: {} \u{2192} {}",
                        c.field,
                        if c.old.is_empty() { "Empty" } else { &c.old },
                        if c.new.is_empty() { "Empty" } else { &c.new }
                    )
                })
                .collect();
            names.push(format!("{} {}\n{}", item.id, item.title, changes.join(", ")));
            patches.push(patch);
        }
        if patches.is_empty() {
            self.notice = Some("The marked items already have these values.".into());
            return;
        }
        let count = patches.len();
        let mut plan = Plan::new(
            "CHANGE ITEMS",
            format!("{} / {}", place.org, place.project),
            format!("Update {count} {}", if count == 1 { "item" } else { "items" }),
            Write::UpdateMany { patches, before: Vec::new() },
        )
        .then(Then::Many);
        plan.names = names;
        self.open_plan(plan);
    }

    pub(crate) fn many_done(&mut self) {
        self.many = None;
        self.marked.clear();
    }

    pub fn open_split(&mut self, tx: &mut Tx) {
        let Some(index) = self.selected_index().filter(|&i| self.items[i].kind != "Task") else { return };
        let parent = self.item_key(index);
        let kept = self.splits.remove(&parent);
        self.split = Some(kept.unwrap_or_else(|| Split { parent, rows: (0..3).map(|_| SplitRow::default()).collect() }));
        self.open_menu = None;
        self.notice = None;
        tx.focus_when_shown("split-title-0", true);
    }

    pub fn close_split(&mut self) {
        let Some(split) = self.split.take() else { return };
        if split.rows.iter().any(|r| !r.is_empty()) {
            self.notice = Some("No task was created. The list is kept: use Break down on the same item.".into());
            self.splits.insert(split.parent.clone(), split);
        }
    }

    pub fn grow_split(&mut self) {
        if let Some(split) = &mut self.split
            && split.rows.last().is_none_or(|r| !r.is_empty())
            && split.rows.len() < 30
        {
            split.rows.push(SplitRow::default());
        }
    }

    pub fn drop_split_row(&mut self, at: usize) {
        if let Some(split) = &mut self.split
            && at < split.rows.len()
        {
            split.rows.remove(at);
        }
        self.grow_split();
    }

    pub fn plan_split(&mut self) {
        let Some(split) = self.split.as_ref().filter(|s| s.problem().is_none()) else { return };
        let Some(index) = self.index_of(&split.parent) else { return };
        let parent = &self.items[index];
        let place = self.write_place(&parent.org, &parent.project, false).unwrap_or_else(|| Project {
            org: parent.org.clone(),
            project: parent.project.clone(),
            account: parent.account.clone(),
        });
        let me = self.person_of(&place.account);
        let mut items = Vec::new();
        let mut names = Vec::new();
        for row in split.rows.iter().filter(|r| !r.is_empty()) {
            let title = row.title.text.trim().to_owned();
            let hours = Hours::parse(&row.hours.text);
            let mut edits = vec![
                FieldEdit::text(field::ITERATION, &parent.iteration),
                FieldEdit::text(field::AREA, &parent.area),
                person_edit(me.clone()),
                FieldEdit::hours(field::ESTIMATE, hours),
                FieldEdit::hours(field::REMAINING, hours),
            ];
            if let Some(tag) = side_tag(&title) {
                edits.push(FieldEdit::new(field::TAGS, Some(FieldValue::Tags(vec![tag.to_owned()]))));
            }
            edits.retain(|e| e.value.is_some());
            let done = row.done.text.trim();
            let mut text = format!("Goal:\n{title}\n\nStory: {} {}", parent.id, parent.title);
            if !done.is_empty() {
                text.push_str(&format!("\n\nDone when:\n{done}"));
            }
            names.push(format!("{title}, {} h", plain_hours(&row.hours.text)));
            items.push(Fresh {
                kind: "Task".into(),
                title,
                description: export(&TextEdit::new(text).rich()),
                edits,
                parent: Some(parent.id),
                links: Vec::new(),
            });
        }
        let count = items.len();
        let about = format!("{} {} \u{00B7} {}", parent.org, parent.id, parent.title);
        let mut plan = Plan::new(
            "BREAK DOWN",
            about,
            format!("Create {count} {}", if count == 1 { "task" } else { "tasks" }),
            Write::Create { place, items, before: Vec::new() },
        )
        .row("Sprint", "", &parent.iteration)
        .row("Area", "", &parent.area)
        .row("Assignee", "", &me.map(|p| p.name).unwrap_or_default())
        .then(Then::Split(split.parent.clone()));
        plan.names = names;
        self.open_plan(plan);
    }

    pub(crate) fn drop_made(&mut self) {
        let (Some(Plan { write: Write::Create { before, .. }, then: Then::Split(key), .. }), Some(split)) = (&self.plan, &mut self.split)
        else {
            return;
        };
        let mut at = 0;
        split.rows.retain(|row| {
            if row.is_empty() {
                return true;
            }
            at += 1;
            !matches!(before.get(at - 1), Some(Row::Done(_)))
        });
        if before.iter().any(|r| matches!(r, Row::Unsure(_))) {
            self.notice =
                Some("Azure DevOps did not answer for one task. Look at the children of this item before you send the list again.".into());
        }
        let key = key.clone();
        self.reload_open_item(&key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_prefix_gives_the_tag() {
        assert_eq!(
            [side_tag("FE: list"), side_tag("[BE] api"), side_tag("AI - agent"), side_tag("Fetch it"), side_tag("Beta")],
            [Some("FE"), Some("BE"), Some("AI"), None, None]
        );
    }
}
