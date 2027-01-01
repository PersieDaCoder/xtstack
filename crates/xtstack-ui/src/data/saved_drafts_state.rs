use std::collections::BTreeMap;
use std::time::Duration;

use rune::{TextEdit, Tx};
use xtstack_core::connectors::provider::Provider;
use xtstack_core::data::write_edits::{FieldValue, ItemPatch, LinkEdit, Note, NoteTarget, field};
use xtstack_core::model::{PrKey, Project, Side as OldNew, Vote};
use xtstack_core::storage::store::Draft as Kept;
use xtstack_kit::base::diff::{LineRange, LineRef, Side};

use crate::app::{App, key_of};
use crate::data::pictures_state::{drop_local, drop_local_marks, html_of};
use crate::home::home_state::Keep;
use crate::pull_requests::pr_page_state::NewPull;
use crate::pull_requests::pr_review_state::{DraftComment, ParkedReview, Target};
use crate::shell::urls::item_tag;
use crate::work_items::bulk_edit_state::{Split, SplitRow};
use crate::work_items::item_draft_state::{Draft, Pick};
use xtstack_kit::rich_text::{export, read};

const EVERY: f64 = 3.0;

#[derive(Default)]
pub struct Shelved {
    waiting: Vec<Kept>,
    kept: BTreeMap<String, Kept>,
    last: f64,
}

fn note_draft(id: u32, note: &Note) -> Option<DraftComment> {
    let (target, path, line) = match &note.target {
        NoteTarget::Pr => (Target::Pr, String::new(), None),
        NoteTarget::File(_) => return None,
        NoteTarget::Reply(thread) => (Target::Reply(*thread), String::new(), None),
        NoteTarget::Lines { path, side, first, last, .. } => {
            let side = if *side == OldNew::Old { Side::Old } else { Side::New };
            (
                Target::Lines(LineRange { file: 0, start: LineRef::new(side, *first), end: LineRef::new(side, *last) }),
                path.clone(),
                Some(*last),
            )
        }
    };
    Some(DraftComment { id, target, path, line, body: note.text.clone(), quote: String::new(), lost: false })
}

const SPLIT: &str = "split:";

fn lose_shots(draft: &mut Kept) -> usize {
    let mut lost = 0;
    let mut clean = |text: &mut String| {
        let (html, gone) = drop_local(text);
        let (html, marks) = drop_local_marks(&html);
        if gone + marks > 0 {
            *text = html;
            lost += gone + marks;
        }
    };
    match draft {
        Kept::Item(patch) => html_of(&mut patch.edits).for_each(clean),
        Kept::Comment { html, .. } => clean(html),
        Kept::Review { notes, .. } => notes.iter_mut().for_each(|n| clean(&mut n.text)),
        Kept::NewPr(new) => clean(&mut new.description),
        Kept::New { items, .. } => {
            for item in items {
                html_of(&mut item.edits).for_each(&mut clean);
                clean(&mut item.description);
            }
        }
    }
    lost
}

impl Draft {
    pub fn apply(&mut self, patch: &ItemPatch) {
        for edit in &patch.edits {
            let text = match &edit.value {
                Some(FieldValue::Text(t) | FieldValue::Date(t) | FieldValue::Html(t)) => t.clone(),
                Some(FieldValue::Number(n)) => n.to_string(),
                _ => String::new(),
            };
            match edit.field.as_str() {
                field::STATE => self.state = text,
                field::TITLE => self.title = TextEdit::new(text),
                field::ITERATION => self.sprint = text,
                field::AREA => self.area = text,
                field::REMAINING => self.remaining = TextEdit::new(text),
                field::ESTIMATE => self.estimate = TextEdit::new(text),
                field::START => self.start = TextEdit::new(text.get(..10).unwrap_or(&text).to_owned()),
                field::FINISH => self.finish = TextEdit::new(text.get(..10).unwrap_or(&text).to_owned()),
                field::PRIORITY => self.priority = text.parse().ok(),
                field::DESCRIPTION => self.description.set_whole(&text),
                field::CRITERIA => self.criteria.set_whole(&text),
                field::REPRO => {
                    if let Some(repro) = &mut self.repro {
                        repro.set_whole(&text);
                    }
                }
                field::ASSIGNEE => {
                    self.assignee = Some(match &edit.value {
                        Some(FieldValue::Person(person)) => Some(person.clone()),
                        _ => None,
                    });
                }
                field::TAGS => {
                    self.tags = match &edit.value {
                        Some(FieldValue::Tags(tags)) => tags.clone(),
                        _ => Vec::new(),
                    };
                }
                name => {
                    let number = matches!(edit.value, Some(FieldValue::Number(_)));
                    self.picks.insert(
                        name.to_owned(),
                        Pick { name: name.rsplit('.').next().unwrap_or(name).to_owned(), old: String::new(), new: text, number },
                    );
                }
            }
        }
        for link in &patch.links {
            match link {
                LinkEdit::Parent(new) => self.parent = Some((None, *new)),
                link => self.links.push(link.clone()),
            }
        }
    }
}

impl App {
    fn kept_split(&self, split: &Split) -> Option<(Project, Vec<xtstack_core::data::write_edits::NewItem>)> {
        let parent = &self.items[self.index_of(&split.parent)?];
        let place = Project { org: parent.org.clone(), project: parent.project.clone(), account: parent.account.clone() };
        let items = split.rows.iter().filter(|r| !r.is_empty()).map(|r| xtstack_core::data::write_edits::NewItem {
            kind: "Task".into(),
            title: r.title.text.clone(),
            description: format!("{SPLIT}{}", r.done.text),
            edits: vec![xtstack_core::data::write_edits::FieldEdit::text(field::ESTIMATE, &r.hours.text)],
            parent: Some(parent.id),
            links: Vec::new(),
        });
        Some((place, items.collect()))
    }

    fn restore_split(&mut self, place: &Project, new: &xtstack_core::data::write_edits::NewItem, done: &str) {
        let Some(parent) = new.parent.map(|id| key_of(&place.org, id)) else { return };
        let row = SplitRow {
            title: TextEdit::new(new.title.clone()),
            hours: TextEdit::new(new.edits.first().map(|e| e.shown()).unwrap_or_default()),
            done: TextEdit::new(done.to_owned()),
        };
        self.splits.entry(parent.clone()).or_insert_with(|| Split { parent, rows: Vec::new() }).rows.push(row);
    }

    pub(crate) fn take_drafts(&mut self, drafts: Vec<Kept>) {
        for draft in &drafts {
            self.shelved.kept.insert(draft.key(), draft.clone());
        }
        self.shelved.waiting = drafts;
        self.place_kept();
    }

    pub(crate) fn place_kept(&mut self) {
        let mut lost = 0;
        for mut draft in std::mem::take(&mut self.shelved.waiting) {
            lost += lose_shots(&mut draft);
            if !self.place_one(&draft) {
                self.shelved.waiting.push(draft);
            }
        }
        if lost > 0 {
            self.notice = Some("A saved draft had a pasted picture that was not sent. The text is back; paste the picture again.".into());
        }
    }

    fn place_one(&mut self, draft: &Kept) -> bool {
        match draft {
            Kept::Item(patch) => {
                let key = key_of(&patch.place.org, patch.id);
                let Some(index) = self.index_of(&key).filter(|&i| self.items[i].rev > 0) else { return false };
                let mut next = Draft::new(&self.items[index]);
                next.apply(patch);
                if patch.rev != self.items[index].rev {
                    self.notice = Some(format!(
                        "{} changed in {} after you wrote your draft. Compare before you send it.",
                        item_tag(&patch.place.org, patch.id),
                        Provider::of(&patch.place.org).name()
                    ));
                }
                if self.selected.as_ref() == Some(&key) {
                    self.draft = Some(next);
                } else {
                    self.parked.insert(key, next);
                }
            }
            Kept::Comment { place, id, html } => {
                self.comments.entry(key_of(&place.org, *id)).or_default().text = read(html);
            }
            Kept::Review { pr, notes, vote, .. } => {
                let key = format!("{}/{}/{}", pr.place.org, pr.repo, pr.id);
                let drafts: Vec<DraftComment> = notes
                    .iter()
                    .filter_map(|n| {
                        self.next_draft += 1;
                        note_draft(self.next_draft, n)
                    })
                    .collect();
                if self.open_key().as_ref() != Some(&key) {
                    self.reviews.insert(key, ParkedReview { drafts, vote: *vote, ..ParkedReview::default() });
                }
            }
            Kept::New { place, items } => {
                if self.projects.is_empty() {
                    return false;
                }
                for new in items {
                    match new.description.strip_prefix(SPLIT) {
                        Some(done) => self.restore_split(place, new, done),
                        None => self.restore_new(place, new),
                    }
                }
            }
            Kept::NewPr(new) => {
                self.pulls.new = Some(NewPull {
                    place: new.place.clone(),
                    repo: new.repo.clone(),
                    source: new.source.clone(),
                    target: new.target.clone(),
                    title: TextEdit::new(new.title.clone()),
                    description: TextEdit::new(new.description.clone()),
                    items: TextEdit::new(new.items.iter().map(u32::to_string).collect::<Vec<_>>().join(", ")),
                    draft: new.draft,
                    reviewers: new.reviewers.clone(),
                    person: TextEdit::new(""),
                    branch: TextEdit::new(""),
                    onto: TextEdit::new(""),
                });
            }
        }
        true
    }

    fn drafts_now(&self) -> BTreeMap<String, Kept> {
        let mut out: Vec<Kept> = Vec::new();
        let open = self.selected.as_ref().zip(self.draft.as_ref());
        for (key, draft) in self.parked.iter().chain(open) {
            let Some(index) = self.index_of(key) else { continue };
            let item = &self.items[index];
            let patch = draft.patch(item, &item.account);
            if !patch.edits.is_empty() || !patch.links.is_empty() {
                out.push(Kept::Item(patch));
            }
        }
        for (key, talk) in &self.comments {
            if let (Some(index), false) = (self.index_of(key), talk.text.text.trim().is_empty()) {
                let item = &self.items[index];
                out.push(Kept::Comment {
                    place: Project { org: item.org.clone(), project: item.project.clone(), account: item.account.clone() },
                    id: item.id,
                    html: export(&talk.text),
                });
            }
        }
        let mut review = |pr: PrKey, drafts: &[DraftComment], vote: Option<Vote>, seen: u32, from: u32| {
            if !drafts.is_empty() || vote.is_some() {
                out.push(Kept::Review {
                    pr,
                    seen,
                    compared_from: (from > 0).then_some(from),
                    notes: drafts.iter().map(|d| self.note_for(d)).collect(),
                    vote,
                });
            }
        };
        if let Some(pr) = &self.open_pr {
            let vote = (self.vote != self.old_vote()).then_some(self.vote);
            let (seen, from) = self.detail.as_ref().map_or((0, 0), |d| (d.seen, d.from));
            review(pr.key(), &self.drafts, vote, seen, from);
        }
        for (key, parked) in &self.reviews {
            if let Some(pr) = self.prs.iter().find(|p| format!("{}/{}/{}", p.org, p.repo, p.id) == *key) {
                review(pr.key(), &parked.drafts, parked.vote, 0, 0);
            }
        }
        let mut fresh: BTreeMap<String, Kept> = BTreeMap::new();
        for form in self.creations.values().chain(self.create.as_ref()) {
            let (Some(place), true) = (&form.place, form.touched()) else { continue };
            let entry = fresh
                .entry(key_of(&place.org, 0) + &place.project.to_lowercase())
                .or_insert_with(|| Kept::New { place: place.clone(), items: Vec::new() });
            if let Kept::New { items, .. } = entry {
                items.push(self.kept_new(form));
            }
        }
        for (place, items) in
            self.splits.values().chain(&self.split).filter_map(|s| self.kept_split(s)).filter(|(_, items)| !items.is_empty())
        {
            let entry = fresh
                .entry(key_of(&place.org, 0) + &place.project.to_lowercase())
                .or_insert_with(|| Kept::New { place, items: Vec::new() });
            if let Kept::New { items: all, .. } = entry {
                all.extend(items);
            }
        }
        out.extend(fresh.into_values());
        if let Some(new) = self.kept_pull() {
            out.push(Kept::NewPr(new));
        }
        out.extend(self.shelved.waiting.iter().cloned());
        out.into_iter().map(|d| (d.key(), d)).collect()
    }

    pub fn save_drafts(&mut self) {
        if self.dash.keeper.is_none() {
            return;
        }
        let now = self.drafts_now();
        for (key, draft) in &now {
            if self.shelved.kept.get(key) != Some(draft) {
                self.keep(Keep::Draft(draft.clone()));
            }
        }
        for key in self.shelved.kept.keys().filter(|k| !now.contains_key(*k)) {
            self.keep(Keep::Drop(key.clone()));
        }
        self.shelved.kept = now;
    }

    pub(crate) fn tick_drafts(&mut self, now: f64, tx: &mut Tx) {
        if self.dash.keeper.is_none() {
            return;
        }
        if now - self.shelved.last >= EVERY {
            self.shelved.last = now;
            self.save_drafts();
        }
        if !self.shelved.kept.is_empty() || self.draft.is_some() || self.create.is_some() || self.open_pr.is_some() {
            tx.wake_after(Duration::from_secs_f64(EVERY));
        }
    }
}
