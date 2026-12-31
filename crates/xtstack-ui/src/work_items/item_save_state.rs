use std::time::{Duration, Instant};

use rune::{TextEdit, Tx};
use xtstack_core::model::WorkItem;

use crate::app::{App, Screen};
use crate::data::write_queue_state::Snag;
use crate::shell::urls::item_tag;
use crate::work_items::item_draft_state::{Change, Draft, put};
use crate::work_items::work_list_state::haystack;

pub const REVIEW_LIMIT: Duration = Duration::from_secs(15 * 60);
pub const DELETE_KEY: &str = "delete-typed";

pub struct WriteReview {
    pub item: String,
    pub changes: Vec<Change>,
    pub opened: Instant,
    pub conflict: Option<u32>,
    pub by: Option<String>,
}

pub struct DeleteDialog {
    pub item: String,
    pub typed: TextEdit,
    pub opened: Instant,
}

impl App {
    pub fn pending(&self) -> Vec<Change> {
        match (self.selected_index(), &self.draft) {
            (Some(i), Some(draft)) => draft.changes(&self.items[i]),
            _ => Vec::new(),
        }
    }

    pub fn can_review(&self) -> bool {
        self.can_write()
            && !self.current_item_unready()
            && self.draft.as_ref().is_some_and(|d| d.problem(self.today).is_none())
            && !self.pending().is_empty()
    }

    pub fn open_review(&mut self) {
        if let (true, Some(item)) = (self.can_review(), self.selected.clone()) {
            if let Some(draft) = &mut self.draft {
                draft.settle_dates(self.today);
            }
            if self.pending().is_empty() {
                return;
            }
            self.notice = None;
            self.review = Some(WriteReview { item, changes: self.pending(), opened: Instant::now(), conflict: None, by: None });
            self.out.snag = None;
            self.out.unsure = None;
            self.skew = Duration::ZERO;
        }
    }

    pub fn review_expired(&self) -> bool {
        self.review.as_ref().is_some_and(|r| r.opened.elapsed() + self.skew > REVIEW_LIMIT)
    }

    pub fn confirm_review(&mut self) {
        if !self.can_write() || self.review_expired() || self.is_sending() {
            return;
        }
        let Some(index) = self.review.as_ref().filter(|r| r.conflict.is_none()).and_then(|r| self.index_of(&r.item)) else {
            return;
        };
        if self.show_conflict(index) {
            return;
        }
        if self.sends() {
            self.send_update(index);
            return;
        }
        let Some(draft) = &self.draft else { return };
        let mut item = self.items[index].clone();
        let patch = draft.patch(&item, "");
        put(&mut item, &patch);
        item.rev += 1;
        self.review = None;
        let line = format!("DEMO: nothing was sent. {} changed in this window only.", item_tag(&item.org, item.id));
        self.settle_item(index, item, line);
    }

    pub(crate) fn settle_item(&mut self, index: usize, item: WorkItem, line: String) {
        let next = self.after_write(index);
        let key = self.item_key(index);
        self.parked.remove(&key);
        self.server.remove(&key);
        if self.selected.as_ref() == Some(&key) {
            self.draft = Some(Draft::new(&item));
        }
        self.haystack[index] = haystack(&item);
        self.items[index] = item;
        self.relist();
        if let Some(next) = next.and_then(|key| self.index_of(&key)).filter(|&i| self.listed_position(i).is_some()) {
            self.select_item(next);
        }
        self.notice = Some(line);
    }

    fn after_write(&self, index: usize) -> Option<String> {
        let table = self.screen == self.home && !(self.screen == Screen::Sprint && self.board.taskboard);
        let at = self.listed_position(index).filter(|_| table)?;
        self.listed_at(at + 1).map(|next| self.item_key(next))
    }

    pub fn send_review(&mut self, tx: &mut Tx) {
        self.confirm_review();
        if self.review.is_none() {
            self.after_send(tx);
        }
    }

    pub(crate) fn after_send(&mut self, tx: &mut Tx) {
        match self.writing_in.take() {
            Some(key) => tx.focus(key, true),
            None => self.focus_screen(tx),
        }
    }

    pub fn close_review(&mut self) {
        if !self.is_sending() {
            self.review = None;
            self.out.snag = None;
            self.out.unsure = None;
        }
    }

    pub fn drop_change(&mut self, field: &str) {
        let Some(index) = self.selected_index() else {
            return;
        };
        if self.is_sending() {
            return;
        }
        let Some(draft) = &mut self.draft else { return };
        draft.reset(field, &self.items[index]);
        self.out.unsure = None;
        self.out.snag = None;
        let left = self.pending();
        match &mut self.review {
            Some(review) if !left.is_empty() => review.changes = left,
            _ => self.review = None,
        }
    }

    pub fn rebase_review(&mut self) {
        let Some(key) = self.review.as_ref().map(|r| r.item.clone()) else {
            return;
        };
        let (Some(server), Some(index), Some(draft)) = (self.server.get(&key).cloned(), self.index_of(&key), &self.draft) else {
            return;
        };
        match draft.rebase(&self.items[index], &server) {
            Ok(next) => {
                self.server.remove(&key);
                self.review = None;
                self.items[index] = server;
                self.draft = Some(next);
                self.open_review();
                if self.review.is_none() {
                    self.notice = Some("The server already has your changes, so there is nothing to send.".into());
                }
            }
            Err(error) => self.out.snag = Some(Snag { text: error, unsure: false }),
        }
    }

    pub fn open_delete(&mut self) {
        if let (true, Some(item)) = (self.can_write() && !self.current_item_unready(), self.selected.clone()) {
            self.out.snag = None;
            self.delete = Some(DeleteDialog { item, typed: TextEdit::new(""), opened: Instant::now() });
        }
    }

    pub fn can_delete(&self) -> bool {
        self.can_write() && self.delete.as_ref().is_some_and(|d| d.item.rsplit('/').next() == Some(d.typed.text.trim()))
    }

    pub fn confirm_delete(&mut self) {
        if !self.can_delete() || self.is_sending() {
            return;
        }
        let Some(key) = self.delete.as_ref().map(|d| d.item.clone()) else {
            return;
        };
        if self.sends() {
            self.send_delete(&key);
            return;
        }
        self.delete = None;
        self.hide_item(&key);
        self.notice = Some(format!("DEMO: nothing was sent. {} hidden in this window only.", key.replace('/', " ")));
    }

    pub fn close_delete(&mut self) {
        if !self.is_sending() {
            self.delete = None;
            self.out.snag = None;
        }
    }

    pub(crate) fn hide_item(&mut self, key: &str) {
        self.deleted.insert(key.to_owned());
        self.parked.remove(key);
        if self.selected.as_deref() == Some(key) {
            self.draft = None;
            self.deselect();
        }
        self.relist();
    }

    pub(crate) fn unhide_item(&mut self, key: &str) {
        self.deleted.remove(key);
        self.relist();
    }
}
