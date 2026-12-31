use rune::{Key, KeyEvent, TextEdit, Tx};
use xtstack_core::connectors::provider::item_name;
use xtstack_core::model::{Hours, ItemDetail, ItemRef, WorkItem};

use crate::app::{App, Mode, Screen, key_of};
use crate::demo;
use crate::shell::urls::{item_url, pr_url};
use crate::work_items::item_draft_state::{Body, Field, plain_hours};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Pad {
    Body(Body, usize),
    NewDescription,
    NewCriteria,
    Comment,
    OldComment,
}

impl Pad {
    pub fn tag(self) -> String {
        match self {
            Pad::Body(body, piece) => format!("{}-{piece}", body.key()),
            Pad::NewDescription => "create-description".into(),
            Pad::NewCriteria => "create-criteria".into(),
            Pad::Comment => "comment-new".into(),
            Pad::OldComment => "comment-edit".into(),
        }
    }
}

pub(crate) fn stub(target: &ItemRef) -> WorkItem {
    WorkItem {
        org: target.org.clone(),
        project: target.project.clone(),
        account: target.account.clone(),
        id: target.id,
        rev: 0,
        kind: target.kind.clone(),
        title: target.title.clone(),
        state: target.state.clone(),
        assigned_to: target.assigned_to.clone(),
        iteration: String::new(),
        area: String::new(),
        tags: String::new(),
        priority: None,
        created: String::new(),
        changed: String::new(),
        description_html: String::new(),
        acceptance_html: String::new(),
        remaining_work: target.remaining,
        original_estimate: None,
        start_date: None,
        finish_date: None,
    }
}

impl App {
    pub(crate) fn park(&mut self) {
        let today = self.today;
        if let (Some(index), Some(mut draft)) = (self.selected_index(), self.draft.take()) {
            draft.settle_dates(today);
            if !draft.changes(&self.items[index]).is_empty() {
                self.parked.insert(self.item_key(index), draft);
            }
        }
    }

    pub fn open_item(&mut self, index: usize) {
        self.select_item(index);
        self.open_menu = None;
        self.trail.clear();
        self.origin = Some((self.item_key(index), self.listed_position(index).unwrap_or(0)));
        self.screen = Screen::Item;
        self.item_open = true;
        self.from_home = false;
        self.load_item(index);
        self.saw_item(index);
    }

    pub fn open_item_key(&mut self, key: &str) {
        if let Some(index) = self.index_of(key) {
            self.open_item(index);
        }
    }

    pub fn item_position(&self) -> Option<usize> {
        let (key, at) = self.origin.as_ref()?;
        let index = self.index_of(key)?;
        if self.listed_at(*at) == Some(index) { Some(*at) } else { self.listed_position(index) }
    }

    fn neighbour(&self, forward: bool) -> Option<usize> {
        let last = self.origin.as_ref()?.1;
        let at = match (self.item_position(), forward) {
            (Some(at), true) => at + 1,
            (Some(at), false) => at.checked_sub(1)?,
            (None, true) => last,
            (None, false) => last.checked_sub(1)?,
        };
        self.listed_at(at)
    }

    pub fn step_item(&mut self, forward: bool) {
        if let Some(index) = self.neighbour(forward) {
            self.open_item(index);
        }
    }

    pub fn follow(&mut self, target: &ItemRef) {
        let key = key_of(&target.org, target.id);
        if self.deleted.contains(&key) || self.selected.as_ref() == Some(&key) {
            return;
        }
        if self.index_of(&key).is_none() {
            self.adopt(stub(target));
        }
        let Some(index) = self.index_of(&key) else {
            return;
        };
        self.trail.extend(self.selected.clone());
        self.select_item(index);
        self.load_item(index);
    }

    pub fn follow_back(&mut self) {
        if let Some(index) = self.trail.pop().and_then(|key| self.index_of(&key)) {
            self.select_item(index);
            self.load_item(index);
        }
    }

    pub fn load_item(&mut self, index: usize) {
        let key = self.item_key(index);
        self.item_errors.remove(&key);
        match (&self.item_loader, self.mode) {
            (Some(load), _) => {
                if self.item_loading.insert(key) {
                    load(self.items[index].reference());
                }
                self.need_form(index);
                self.need_item_choices(index);
            }
            (None, Mode::Demo) => {
                let detail = demo::item_detail(&self.items[..self.listed], &self.items[index]);
                self.details.insert(key, detail);
                self.need_form(index);
                self.need_item_choices(index);
            }
            (None, Mode::Live) => {
                self.item_errors.insert(key, "No loader for work items.".into());
            }
        }
    }

    pub fn receive_item(&mut self, org: &str, id: u32, result: Result<ItemDetail, String>) {
        let key = key_of(org, id);
        self.item_loading.remove(&key);
        if self.index_of(&key).is_none() {
            return;
        }
        match result {
            Ok(detail) => {
                // Read before a change that already shows: read it once more.
                let old = self.index_of(&key).is_some_and(|at| detail.item.rev < self.items[at].rev);
                if old && self.live.again.insert(key.clone()) {
                    return self.reload_open_item(&key);
                }
                self.live.again.remove(&key);
                self.adopt(detail.item.clone());
                self.details.insert(key.clone(), detail);
                self.need_detail_pictures(&key);
                self.need_avatars();
            }
            Err(error) => {
                self.item_errors.insert(key, error);
            }
        }
    }

    pub fn child_count(&self, index: usize) -> Option<usize> {
        match (self.details.get(&self.item_key(index)), self.mode) {
            (Some(detail), _) => Some(detail.children.len()),
            (None, Mode::Demo) => Some(demo::child_count(&self.items[index])),
            (None, Mode::Live) => None,
        }
    }

    pub fn select_key(&mut self, key: &str) {
        if let Some(index) = self.index_of(key) {
            self.select_item(index);
        }
    }

    pub fn copy_link(&mut self, tx: &mut Tx) {
        let link = match (self.screen, &self.open_pr) {
            (Screen::Home, _) => self.chosen_row().map(|r| r.url.clone()),
            (Screen::PrReview, Some(pr)) => Some(pr_url(pr)),
            (Screen::PrReview, None) => None,
            (Screen::PrList, _) => {
                let key = self.pr_table.selected().next().map(str::to_owned);
                key.and_then(|key| (0..self.prs.len()).find(|&i| self.pr_key(i) == key)).map(|i| pr_url(&self.prs[i]))
            }
            _ => self.selected_index().map(|i| item_url(&self.items[i])),
        };
        if let Some(link) = link {
            tx.copy(link.clone());
            self.notice = Some(format!("Copied {link}"));
        }
    }

    pub fn copy_id(&mut self, tx: &mut Tx) {
        if let Some(index) = self.selected_index() {
            let id = item_name(&self.items[index].org, self.items[index].id);
            tx.copy(id.clone());
            self.notice = Some(format!("Copied {id}"));
        }
    }

    pub fn suggested_remaining(&self) -> Option<String> {
        let draft = self.draft.as_ref()?;
        if !draft.remaining.text.trim().is_empty() {
            return None;
        }
        Hours::parse(&draft.estimate.text).map(|h| h.to_string())
    }

    pub fn take_estimate(&mut self) {
        if let (Some(hours), Some(draft)) = (self.suggested_remaining(), &mut self.draft) {
            draft.remaining.replace_text_recorded(hours);
        }
    }

    pub fn settle_field(&mut self, field: Field) {
        let today = self.today;
        let Some(draft) = &mut self.draft else { return };
        if let Field::Remaining | Field::Estimate = field {
            let edit = draft.field_mut(field);
            let plain = plain_hours(&edit.text);
            if plain != edit.text {
                edit.replace_text_recorded(plain);
            }
        } else {
            draft.settle_dates(today);
        }
    }

    pub fn pad_mut(&mut self, pad: Pad) -> Option<&mut TextEdit> {
        match pad {
            Pad::Body(body, piece) => self.draft.as_mut()?.body_mut(body)?.edit(piece),
            Pad::NewDescription => self.create.as_mut().map(|c| &mut c.description),
            Pad::NewCriteria => self.create.as_mut().map(|c| &mut c.criteria),
            Pad::Comment => self.talk_mut().map(|t| &mut t.text),
            Pad::OldComment => self.talk_mut()?.edit.as_mut().map(|e| &mut e.2),
        }
    }

    pub fn pad_key(&self, pad: Pad) -> String {
        let Pad::Body(body, piece) = pad else {
            return pad.tag();
        };
        let first = self.draft.as_ref().and_then(|d| d.body(body)).and_then(|r| r.pieces.iter().position(|p| p.edit.is_some()));
        if first == Some(piece) { format!("{}-edit", body.key()) } else { format!("{}-edit-{piece}", body.key()) }
    }

    pub fn set_link(&mut self, focus: &str, tx: &mut Tx) {
        let Some((pad, url)) = self.linking.take() else {
            return;
        };
        let mut address = url.text.trim().to_owned();
        if address.is_empty() {
            if let Some(edit) = self.pad_mut(pad) {
                edit.set_link(None);
            }
            tx.focus(focus.to_owned(), false);
            return;
        }
        if !address.contains("://") && !address.starts_with("mailto:") {
            address = format!("https://{address}");
        }
        if let Some(edit) = self.pad_mut(pad) {
            if edit.selected().is_empty() {
                edit.insert_user(&address);
                let end = edit.focus;
                edit.set_selection(end.saturating_sub(address.len()), end);
            }
            edit.set_link(Some(&address));
        }
        tx.focus(focus.to_owned(), false);
    }

    pub(crate) fn on_item_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if ev.is_command('[') {
            self.follow_back();
            return true;
        }
        if ev.mods.cmd || ev.mods.alt || ev.mods.ctrl {
            return false;
        }
        let main = format!("item-main-{}", self.selected.as_deref().unwrap_or_default());
        match &ev.key {
            Key::Escape if !self.trail.is_empty() => self.follow_back(),
            Key::Escape => self.go_back(tx),
            Key::Text(t) if t == "j" => self.step_item(true),
            Key::Text(t) if t == "k" => self.step_item(false),
            Key::PageDown => tx.scroll_page(main, 1),
            Key::PageUp => tx.scroll_page(main, -1),
            _ => return false,
        }
        true
    }
}
