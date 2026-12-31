use rune::{TextEdit, Tx};
use xtstack_core::data::write_dispatch::Write;
use xtstack_core::data::write_edits::Spot;
use xtstack_core::html::is_blank;
use xtstack_core::model::{ItemComment, Project};

use crate::app::App;
use crate::data::write_queue_state::{Plan, Then};
use crate::demo::demo_reads;
use crate::shell::urls::item_tag;
use crate::widgets::rich_text::{can_edit, export, read};
use crate::work_items::item_open_state::Pad;

#[derive(Default)]
pub struct Talk {
    pub text: TextEdit,
    pub edit: Option<(u32, u32, TextEdit)>,
}

impl Talk {
    pub fn new() -> Talk {
        Talk { text: TextEdit::new("").rich(), edit: None }
    }
}

impl App {
    pub fn talk_mut(&mut self) -> Option<&mut Talk> {
        let key = self.selected.clone()?;
        Some(self.comments.entry(key).or_default())
    }

    pub fn talk(&self) -> Option<&Talk> {
        self.comments.get(self.selected.as_ref()?)
    }

    fn spot(&self) -> Option<Spot> {
        let item = &self.items[self.selected_index()?];
        let place = self.write_place(&item.org, &item.project, false).unwrap_or_else(|| Project {
            org: item.org.clone(),
            project: item.project.clone(),
            account: item.account.clone(),
        });
        Some(Spot { place, id: item.id })
    }

    fn item_line(&self) -> String {
        self.selected_index()
            .map(|i| format!("{} \u{00B7} {}", item_tag(&self.items[i].org, self.items[i].id), self.items[i].title))
            .unwrap_or_default()
    }

    pub fn may_comment(&self) -> bool {
        self.can_write() && self.talk().is_some_and(|t| !is_blank(&export(&t.text)))
    }

    pub fn plan_comment(&mut self) {
        let (Some(spot), Some(key), true) = (self.spot(), self.selected.clone(), self.may_comment()) else { return };
        let Some(text) = self.talk().map(|t| t.text.clone()) else { return };
        let plan = Plan::new("Add comment", self.item_line(), "Add comment".into(), Write::Comment { spot, html: export(&text) })
            .text("Comment", &text.text)
            .then(Then::Item(key));
        self.open_plan(plan);
    }

    pub fn edit_comment(&mut self, comment: &ItemComment, tx: &mut Tx) {
        let Some(html) = comment.source.clone().filter(|h| can_edit(h)) else {
            self.notice = Some("This comment has formatting that the app cannot keep. Edit it in the browser.".into());
            return;
        };
        let (id, version) = (comment.id, comment.version);
        if let Some(talk) = self.talk_mut() {
            talk.edit = Some((id, version, read(&html)));
        }
        tx.focus_when_shown("comment-edit", true);
    }

    pub fn plan_edit_comment(&mut self) {
        let (Some(spot), Some(key)) = (self.spot(), self.selected.clone()) else { return };
        let Some((comment, version, text)) = self.talk().and_then(|t| t.edit.as_ref()).map(|(c, v, t)| (*c, *v, t.clone())) else { return };
        let html = export(&text);
        if is_blank(&html) {
            self.notice = Some("Write a comment before saving.".into());
            return;
        }
        let old = self.comment(comment).map(|c| xtstack_core::html::to_text(&c.html)).unwrap_or_default();
        let plan =
            Plan::new("Change comment", self.item_line(), "Save comment".into(), Write::EditComment { spot, comment, version, html })
                .text("Before", &old)
                .text("After", &text.text)
                .then(Then::Item(key));
        self.open_plan(plan);
    }

    pub fn plan_delete_comment(&mut self, comment: u32) {
        let (Some(spot), Some(key)) = (self.spot(), self.selected.clone()) else { return };
        let old = self.comment(comment).map(|c| xtstack_core::html::to_text(&c.html)).unwrap_or_default();
        let plan = Plan::new("Delete comment", self.item_line(), "Delete comment".into(), Write::DeleteComment { spot, comment })
            .text("Comment", &old)
            .warn("A deleted comment does not come back.")
            .danger()
            .then(Then::Item(key));
        self.open_plan(plan);
    }

    pub fn comment(&self, id: u32) -> Option<&ItemComment> {
        self.form_of(self.selected_index()?)?.comments.iter().find(|c| c.id == id)
    }

    pub(crate) fn talk_sent(&mut self, write: &Write, key: &str) {
        let Some(talk) = self.comments.get_mut(key) else { return };
        match write {
            Write::Comment { .. } => talk.text = TextEdit::new("").rich(),
            Write::EditComment { .. } => talk.edit = None,
            _ => {}
        }
        if talk.text.text.trim().is_empty() && talk.edit.is_none() {
            self.comments.remove(key);
        }
    }

    pub fn mention(&mut self, pad: Pad, id: &str, tx: &mut Tx) {
        let Some(person) = self.library.people.values().find(|p| p.id == id).cloned() else { return };
        if let Some(edit) = self.pad_mut(pad) {
            edit.insert_pill(format!("mention:{}", person.id), &format!("@{}", person.name));
            edit.insert_user(" ");
        }
        tx.focus(self.pad_key(pad), false);
    }

    pub(crate) fn pretend_comment(&mut self, write: &Write) {
        let Some(key) = self.selected.clone() else { return };
        let author = demo_reads::person("Sam Sample");
        let when = xtstack_core::dates::iso(self.now());
        let Some(form) = self.forms.get_mut(&key) else { return };
        match write {
            Write::Comment { html, .. } => {
                let id = form.comments.iter().map(|c| c.id).max().unwrap_or(900) + 1;
                form.comments
                    .insert(0, ItemComment { id, version: 1, author, html: html.clone(), source: Some(html.clone()), mine: true, when });
            }
            Write::EditComment { comment, html, .. } => {
                if let Some(old) = form.comments.iter_mut().find(|c| c.id == *comment) {
                    old.html.clone_from(html);
                    old.source = Some(html.clone());
                    old.version += 1;
                }
            }
            Write::DeleteComment { comment, .. } => form.comments.retain(|c| c.id != *comment),
            _ => {}
        }
    }
}
