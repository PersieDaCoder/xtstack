use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use rune::{TextEdit, Tx};
use xtstack_core::accounts::account_book::Place;
use xtstack_core::connectors::provider::revision;
use xtstack_core::data::write_dispatch::{Receipt, Row, Write};
use xtstack_core::data::write_edits::{ItemPatch, Spot};
use xtstack_core::data::write_errors::WriteError;
use xtstack_core::model::{Project, WorkItem};

use crate::app::{App, Mode, key_of};
use crate::shell::urls::item_tag;
use crate::work_items::item_draft_state::{Change, Draft, differences};
use crate::work_items::item_save_state::REVIEW_LIMIT;

pub type Writer = Arc<dyn Fn(u32, Write, SystemTime) + Send + Sync>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Job {
    Update(String),
    Create,
    Delete(String),
    Submit(String),
    Plan,
    Upload(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pen {
    Ready(String),
    Confirm(String),
    Missing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snag {
    pub text: String,
    pub unsure: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    Restore(Spot, String),
    Open(String),
    Pr(String),
    Update,
}

impl Act {
    pub fn name(&self) -> String {
        match self {
            Act::Restore(..) => "Restore".into(),
            Act::Open(key) | Act::Pr(key) => format!("Open {}", key.rsplit('/').next().unwrap_or_default()),
            Act::Update => "Restart".into(),
        }
    }
}

#[derive(Default)]
pub struct Outbox {
    pub writer: Option<Writer>,
    pub sending: Option<(u32, Job)>,
    pub snag: Option<Snag>,
    pub unsure: Option<WriteError>,
    pub bin: Vec<(Spot, String)>,
    pub act: Option<(String, Act)>,
    pub queued: Option<(Job, Write, Instant)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Then {
    Nothing,
    Item(String),
    Restored(String),
    Pr(String),
    NewPr,
    Many,
    Split(String),
}

pub struct Plan {
    pub title: &'static str,
    pub about: String,
    pub rows: Vec<(String, String, String)>,
    pub texts: Vec<(String, String)>,
    pub warn: Option<String>,
    pub button: String,
    pub danger: bool,
    pub code: bool,
    pub names: Vec<String>,
    pub write: Write,
    pub then: Then,
    pub opened: Instant,
}

impl Plan {
    pub fn new(title: &'static str, about: String, button: String, write: Write) -> Plan {
        Plan {
            title,
            about,
            rows: Vec::new(),
            texts: Vec::new(),
            warn: None,
            button,
            danger: false,
            code: write.is_code(),
            names: Vec::new(),
            write,
            then: Then::Nothing,
            opened: Instant::now(),
        }
    }

    pub fn row(mut self, name: &str, old: &str, new: &str) -> Plan {
        self.rows.push((name.into(), old.into(), new.into()));
        self
    }

    pub fn text(mut self, name: &str, text: &str) -> Plan {
        self.texts.push((name.into(), text.into()));
        self
    }

    pub fn warn(mut self, text: impl Into<String>) -> Plan {
        self.warn = Some(text.into());
        self
    }

    pub fn danger(mut self) -> Plan {
        self.danger = true;
        self
    }

    pub fn then(mut self, then: Then) -> Plan {
        self.then = then;
        self
    }

    pub fn before(&self) -> Vec<Result<(), &WriteError>> {
        fn state<T>(row: &Row<T>) -> Option<Result<(), &WriteError>> {
            match row {
                Row::Done(_) => Some(Ok(())),
                Row::Failed(e) | Row::Unsure(e) => Some(Err(e)),
                Row::NotSent => None,
            }
        }
        match &self.write {
            Write::UpdateMany { before, .. } | Write::Create { before, .. } => before.iter().map_while(state).collect(),
            Write::LinkItems { before, .. } => before.iter().map_while(state).collect(),
            _ => Vec::new(),
        }
    }
}

pub fn reviewed_at(opened: Instant, skew: Duration) -> SystemTime {
    let now = SystemTime::now();
    now.checked_sub(opened.elapsed() + skew).unwrap_or(now)
}

fn count_done<T>(rows: &[Row<T>]) -> (usize, Option<&WriteError>) {
    let done = rows.iter().filter(|r| r.done().is_some()).count();
    let first = rows.iter().find_map(|r| if let Row::Failed(e) | Row::Unsure(e) = r { Some(e) } else { None });
    (done, first)
}

fn saved_line(item: &WorkItem) -> String {
    let rev = revision(&item.org, item.rev).map(|rev| format!(", revision {rev}")).unwrap_or_default();
    format!("Saved {}{rev}.", item_tag(&item.org, item.id))
}

impl App {
    pub fn sends(&self) -> bool {
        self.out.writer.is_some()
    }

    pub fn is_sending(&self) -> bool {
        self.out.sending.is_some()
    }

    pub fn pen(&self, org: &str, project: &str, code: bool) -> Pen {
        match self.keyring.book.writer(org, project, code) {
            Some(acting) if acting.confirmed => Pen::Ready(acting.account),
            Some(acting) => Pen::Confirm(acting.account),
            None => Pen::Missing,
        }
    }

    pub fn writes_as(&self, org: &str, project: &str, code: bool) -> Option<String> {
        match self.pen(org, project, code) {
            Pen::Ready(account) | Pen::Confirm(account) => Some(account),
            Pen::Missing => None,
        }
    }

    pub fn write_place(&self, org: &str, project: &str, code: bool) -> Option<Project> {
        let account = self.writes_as(org, project, code)?;
        Some(Project { org: org.into(), project: project.into(), account })
    }

    pub fn may_send(&self, org: &str, project: &str, code: bool) -> bool {
        !self.is_sending()
            && (self.sends() && matches!(self.pen(org, project, code), Pen::Ready(_)) || !self.sends() && self.mode == Mode::Demo)
    }

    pub fn confirm_pen(&mut self, org: &str, project: &str, tx: &mut Tx) {
        let place = self.keyring.book.place(org, project).cloned().unwrap_or_else(|| self.keyring.book.suggest(org, project));
        self.route(Place { confirmed: true, ..place }, tx);
    }

    pub fn leave_for_accounts(&mut self, tx: &mut Tx) {
        if self.is_sending() {
            return;
        }
        self.review = None;
        self.plan = None;
        self.delete = None;
        self.submit = None;
        self.close_create();
        self.out.snag = None;
        self.open_accounts(tx);
    }

    pub(crate) fn transmit(&mut self, job: Job, mut write: Write, opened: Instant) {
        let Some(writer) = self.out.writer.clone() else { return };
        self.out.snag = None;
        let (job, write) = match self.first_upload(&mut write) {
            Ok(None) => (job, write),
            Ok(Some((id, upload))) => {
                self.out.queued = Some((job, write, opened));
                (Job::Upload(id), upload)
            }
            Err(text) => {
                self.recall(write);
                self.out.snag = Some(Snag { text, unsure: false });
                return;
            }
        };
        self.ticket += 1;
        self.out.sending = Some((self.ticket, job));
        writer(self.ticket, write, reviewed_at(opened, self.skew));
    }

    pub fn receive_write(&mut self, ticket: u32, result: Result<Receipt, WriteError>, tx: &mut Tx) {
        let Some((_, job)) = self.out.sending.take_if(|s| s.0 == ticket) else { return };
        match job {
            Job::Update(key) => self.updated(&key, result, tx),
            Job::Create => self.created(result, tx),
            Job::Delete(key) => self.gone(&key, result, tx),
            Job::Submit(key) => self.submitted_review(&key, result, tx),
            Job::Plan => self.planned(result, tx),
            Job::Upload(id) => self.uploaded(&id, result),
        }
    }

    fn uploaded(&mut self, id: &str, result: Result<Receipt, WriteError>) {
        let Some((job, write, opened)) = self.out.queued.take() else { return };
        match result {
            Ok(Receipt::File(file)) => {
                self.sent_shot(id, &file.url);
                self.transmit(job, write, opened);
            }
            Ok(_) => {}
            Err(error) => {
                self.recall(write);
                if error == WriteError::Expired {
                    self.snag(error);
                } else {
                    self.out.snag = Some(Snag { text: format!("A picture was not sent, so nothing was saved: {error}"), unsure: false });
                }
            }
        }
    }

    fn recall(&mut self, write: Write) {
        if let Write::UpdateMany { before, .. } = write
            && let Some(Row::Unsure(error)) = before.into_iter().next()
        {
            self.out.unsure = Some(error);
        }
    }

    pub(crate) fn snag(&mut self, error: WriteError) {
        if error == WriteError::Expired {
            self.skew = REVIEW_LIMIT + Duration::from_secs(1);
            return;
        }
        let unsure = error.unsure();
        self.out.snag = Some(Snag { text: error.to_string(), unsure });
        self.out.unsure = unsure.then_some(error);
    }

    pub(crate) fn send_update(&mut self, index: usize) {
        let Some(review) = &self.review else { return };
        let (key, opened) = (review.item.clone(), review.opened);
        let item = &self.items[index];
        let Pen::Ready(account) = self.pen(&item.org, &item.project, false) else { return };
        let Some(patch) = self.draft.as_ref().map(|d| d.patch(item, &account)) else { return };
        let write = match self.out.unsure.take() {
            Some(error) => Write::UpdateMany { patches: vec![patch], before: vec![Row::Unsure(error)] },
            None => Write::Update(patch),
        };
        self.transmit(Job::Update(key), write, opened);
    }

    fn updated(&mut self, key: &str, result: Result<Receipt, WriteError>, tx: &mut Tx) {
        let error = match result {
            Ok(Receipt::Item { item, notes }) => return self.saved(key, *item, &notes, tx),
            Ok(Receipt::Items(rows)) => match rows.into_iter().next() {
                Some(Row::Done(item)) => return self.saved(key, item, &[], tx),
                Some(Row::Failed(error) | Row::Unsure(error)) => error,
                _ => return,
            },
            Ok(_) => return,
            Err(error) => error,
        };
        let WriteError::Stale(stale) = error else { return self.snag(error) };
        let Some(index) = self.index_of(key) else { return };
        let mut server = stale.server.clone();
        server.account.clone_from(&self.items[index].account);
        self.server.insert(key.to_owned(), server);
        self.show_conflict(index);
        let known = [
            "System.Title",
            "System.State",
            "System.AssignedTo",
            "System.AreaPath",
            "System.IterationPath",
            "System.Tags",
            "System.Description",
            "System.Reason",
            "System.BoardColumn",
            "System.BoardColumnDone",
        ];
        if let Some(review) = &mut self.review {
            review.by = Some(format!("{}, {}", stale.by.name, crate::app::short_time(&stale.when)));
            for change in stale.changes.iter().filter(|c| {
                c.mine.is_none()
                    && !c.field.starts_with("Microsoft.VSTS.Scheduling.")
                    && !c.field.starts_with("Microsoft.VSTS.Common.")
                    && !c.field.starts_with("WEF_")
                    && !known.contains(&c.field.as_str())
            }) {
                let field = change.field.rsplit('.').next().unwrap_or_default().to_owned();
                let old = change.before.clone().unwrap_or_default();
                review.changes.push(Change { field, new: old.clone(), old, server: Some(change.now.clone()), mine: false });
            }
        }
    }

    fn saved(&mut self, key: &str, mut item: WorkItem, notes: &[String], tx: &mut Tx) {
        let Some(index) = self.index_of(key) else { return };
        item.account.clone_from(&self.items[index].account);
        let mut line = saved_line(&item);
        for note in notes {
            line.push_str(&format!(" {note}."));
        }
        self.settle_item(index, item, line);
        self.review = None;
        self.reload_open_item(key);
        self.after_send(tx);
    }

    pub(crate) fn reload_open_item(&mut self, key: &str) {
        let Some(index) = self.index_of(key) else { return };
        self.forms.remove(key);
        if self.screen == crate::app::Screen::Item && self.selected.as_deref() == Some(key) {
            self.load_item(index);
        } else {
            self.details.remove(key);
        }
    }

    pub(crate) fn send_delete(&mut self, key: &str) {
        let Some(index) = self.index_of(key) else { return };
        let item = &self.items[index];
        let (id, rev) = (item.id, item.rev);
        let Pen::Ready(account) = self.pen(&item.org, &item.project, false) else { return };
        let place = Project { org: item.org.clone(), project: item.project.clone(), account };
        let Some(typed) = self.delete.as_ref().and_then(|d| d.typed.text.trim().parse().ok()) else { return };
        let opened = self.delete.as_ref().map_or_else(Instant::now, |d| d.opened);
        self.transmit(Job::Delete(key.to_owned()), Write::Delete { spot: Spot { place, id }, rev, typed }, opened);
    }

    fn gone(&mut self, key: &str, result: Result<Receipt, WriteError>, tx: &mut Tx) {
        match result {
            Ok(_) => {
                self.delete = None;
                let Some(index) = self.index_of(key) else { return };
                let item = self.items[index].clone();
                self.hide_item(key);
                if let Some(place) = self.write_place(&item.org, &item.project, false) {
                    let spot = Spot { place, id: item.id };
                    self.out.bin.push((spot.clone(), item.title.clone()));
                    self.focus_screen(tx);
                    self.tell(
                        format!("Deleted {}. It is in the Recycle Bin.", item_tag(&item.org, item.id)),
                        Act::Restore(spot, item.title),
                    );
                }
            }
            Err(WriteError::Stale(stale)) => {
                let (by, rev) = (stale.by.name.clone(), stale.server.rev);
                let mut server = stale.server;
                if let Some(index) = self.index_of(key) {
                    server.account.clone_from(&self.items[index].account);
                }
                self.adopt(server);
                if let Some(dialog) = &mut self.delete {
                    dialog.typed.replace_text("");
                    dialog.opened = Instant::now();
                }
                self.out.snag = Some(Snag {
                    text: format!("Nothing was deleted: {by} saved revision {rev}. Read the item below, then type the ID again."),
                    unsure: false,
                });
            }
            Err(error) => {
                if error == WriteError::Expired {
                    self.out.snag = Some(Snag { text: error.to_string(), unsure: false });
                    if let Some(dialog) = &mut self.delete {
                        dialog.typed.replace_text("");
                        dialog.opened = Instant::now();
                    }
                    return;
                }
                let unsure = error.unsure();
                self.snag(error);
                if unsure {
                    self.out.unsure = None;
                    self.refresh();
                }
            }
        }
    }

    pub(crate) fn tell(&mut self, text: String, act: Act) {
        self.notice = Some(text.clone());
        self.out.act = Some((text, act));
    }

    pub fn notice_act(&self) -> Option<&Act> {
        let (text, act) = self.out.act.as_ref()?;
        (self.notice.as_ref() == Some(text)).then_some(act)
    }

    pub fn run_act(&mut self, tx: &mut Tx) {
        let Some(act) = self.notice_act().cloned() else { return };
        self.notice = None;
        match act {
            Act::Restore(spot, title) => self.plan_restore(spot, title),
            Act::Open(key) => {
                self.open_item_key(&key);
                self.focus_screen(tx);
            }
            Act::Pr(key) => {
                self.open_pr_key(&key);
                self.focus_screen(tx);
            }
            Act::Update => self.restart_update(tx),
        }
    }

    pub fn plan_restore(&mut self, spot: Spot, title: String) {
        let (org, id) = (spot.place.org.clone(), spot.id);
        let plan = Plan::new("Restore work item", format!("{org} {id} \u{00B7} {title}"), format!("Restore {id}"), Write::Restore(spot))
            .row("Place", "Recycle Bin", "Project")
            .then(Then::Restored(key_of(&org, id)));
        self.open_plan(plan);
    }

    pub fn open_plan(&mut self, plan: Plan) {
        self.notice = None;
        self.open_menu = None;
        self.out.snag = None;
        self.out.unsure = None;
        self.skew = Duration::ZERO;
        self.plan = Some(plan);
    }

    pub fn plan_expired(&self) -> bool {
        self.plan.as_ref().is_some_and(|p| p.opened.elapsed() + self.skew > REVIEW_LIMIT)
    }

    pub fn renew_plan(&mut self) {
        self.skew = Duration::ZERO;
        if let Some(plan) = &mut self.plan {
            plan.opened = Instant::now();
        }
    }

    pub fn close_plan(&mut self) {
        if !self.is_sending() {
            self.drop_made();
            self.plan = None;
            self.out.snag = None;
            self.out.unsure = None;
        }
    }

    pub fn plan_ready(&self) -> bool {
        self.plan
            .as_ref()
            .is_some_and(|p| !self.plan_expired() && p.write.places().iter().all(|at| self.may_send(&at.org, &at.project, p.code)))
    }

    pub fn confirm_plan(&mut self) {
        if !self.plan_ready() || self.out.unsure.is_some() {
            return;
        }
        let Some(plan) = &self.plan else { return };
        if self.sends() {
            let (write, opened) = (plan.write.clone(), plan.opened);
            self.transmit(Job::Plan, write, opened);
            return;
        }
        let Some(plan) = self.plan.take() else { return };
        let line = self.pretend(&plan);
        self.notice = Some(format!("DEMO: nothing was sent. {line}"));
    }

    fn pretend(&mut self, plan: &Plan) -> String {
        match &plan.then {
            Then::Restored(key) => {
                self.unhide_item(key);
                "The item is back in this window only.".into()
            }
            _ => match &plan.write {
                Write::UpdateMany { patches, .. } => {
                    for patch in patches {
                        self.pretend_patch(patch);
                    }
                    self.many_done();
                    self.relist();
                    "The items changed in this window only.".into()
                }
                Write::Update(patch) => {
                    self.pretend_patch(patch);
                    self.relist();
                    "The item changed in this window only.".into()
                }
                Write::Comment { .. } | Write::EditComment { .. } | Write::DeleteComment { .. } => {
                    self.pretend_comment(&plan.write);
                    if let Then::Item(key) = &plan.then {
                        self.talk_sent(&plan.write, key);
                    }
                    "The comment changed in this window only.".into()
                }
                Write::Thread { thread, status, .. } => {
                    if let Some(thread) = self.threads.iter_mut().find(|t| t.id == *thread) {
                        thread.status = *status;
                    }
                    self.annotate();
                    "The thread changed in this window only.".into()
                }
                _ => "The text is kept.".into(),
            },
        }
    }

    fn pretend_patch(&mut self, patch: &ItemPatch) {
        let Some(index) = self.index_of(&key_of(&patch.place.org, patch.id)) else { return };
        crate::work_items::item_draft_state::put(&mut self.items[index], patch);
        self.items[index].rev += 1;
    }

    fn planned(&mut self, result: Result<Receipt, WriteError>, tx: &mut Tx) {
        let error = match result {
            Ok(Receipt::Items(rows)) => return self.batch_done(rows, tx),
            Ok(Receipt::Links(rows)) => return self.links_done(rows, tx),
            Ok(receipt) => return self.plan_done(&receipt, tx),
            Err(error) => error,
        };
        if let WriteError::NewPush(_) = &error {
            let Some(plan) = self.plan.take() else { return };
            self.pulls.merge = None;
            self.follow_up(&plan.then, tx);
            self.notice = Some(format!("{error} Read the new push, then start again."));
            return;
        }
        if error.unsure() {
            let Some(plan) = self.plan.take() else { return };
            self.follow_up(&plan.then, tx);
            self.notice = Some(format!("{error} The data is read again: look if it is there before you send it again."));
            return;
        }
        if let (WriteError::NotAttached { files, .. }, Some(Plan { write: Write::AttachFiles { files: kept, .. }, .. })) =
            (&error, &mut self.plan)
        {
            kept.clone_from(files);
        }
        self.snag(error);
    }

    fn links_done(&mut self, rows: Vec<Row<u32>>, tx: &mut Tx) {
        let (done, first) = count_done(&rows);
        let (all, first) = (rows.len(), first.map(ToString::to_string));
        if done == all {
            let Some(plan) = self.plan.take() else { return };
            self.follow_up(&plan.then, tx);
            self.notice = Some("The links are saved.".into());
            return;
        }
        self.out.snag = Some(Snag { text: format!("{done} of {all} are saved. {}", first.unwrap_or_default()), unsure: false });
        if let Some(plan) = &mut self.plan {
            plan.opened = Instant::now();
            plan.button = format!("Send the other {}", all - done);
            if let Write::LinkItems { before, .. } = &mut plan.write {
                *before = rows;
            }
        }
    }

    fn batch_done(&mut self, rows: Vec<Row<WorkItem>>, tx: &mut Tx) {
        let (done, first) = count_done(&rows);
        let (all, first) = (rows.len(), first.map(ToString::to_string));
        for item in rows.iter().filter_map(Row::done) {
            let key = self.force_item(item.clone());
            self.forms.remove(&key);
            self.details.remove(&key);
        }
        self.relist();
        if done == all {
            let made = matches!(self.plan.as_ref().map(|p| &p.write), Some(Write::Create { .. }));
            let Some(plan) = self.plan.take() else { return };
            match plan.then {
                Then::Many => self.many_done(),
                Then::Split(_) => self.split = None,
                _ => {}
            }
            self.follow_up(&plan.then, tx);
            self.notice = Some(format!("{} {all} {}.", if made { "Created" } else { "Saved" }, if all == 1 { "item" } else { "items" }));
            return;
        }
        self.out.snag = Some(Snag { text: format!("{done} of {all} are saved. {}", first.unwrap_or_default()), unsure: false });
        if let Some(plan) = &mut self.plan {
            plan.opened = Instant::now();
            plan.button = format!("Send the other {}", all - done);
            if let Write::UpdateMany { before, .. } | Write::Create { before, .. } = &mut plan.write {
                *before = rows;
            }
        }
    }

    fn plan_done(&mut self, receipt: &Receipt, tx: &mut Tx) {
        let Some(plan) = self.plan.take() else { return };
        self.out.snag = None;
        if let Receipt::Item { item, .. } = receipt {
            self.force_item((**item).clone());
            self.relist();
        }
        if let Receipt::Pr(state) = receipt {
            if let Write::CreatePr(new) = plan.write {
                self.pull_created(state, new.title, new.source, new.target);
                return;
            }
            self.pr_changed(state);
        }
        if let (Receipt::Thread(status), Write::Thread { thread, .. }) = (receipt, &plan.write)
            && let Some(thread) = self.threads.iter_mut().find(|t| t.id == *thread)
        {
            thread.status = *status;
        }
        if let Then::Item(key) = &plan.then {
            self.talk_sent(&plan.write, key);
        }
        if let Then::Restored(key) = &plan.then {
            self.out.bin.retain(|(spot, _)| key_of(&spot.place.org, spot.id) != *key);
            self.unhide_item(key);
        }
        self.follow_up(&plan.then, tx);
        self.notice = Some(match receipt {
            Receipt::Restored(id) => format!("Restored {id}."),
            Receipt::Item { item, notes } if notes.is_empty() => saved_line(item),
            Receipt::Item { notes, .. } => format!("{}.", notes.join(". ")),
            _ => "Saved.".into(),
        });
    }

    fn follow_up(&mut self, then: &Then, _tx: &mut Tx) {
        match then {
            Then::Item(key) | Then::Restored(key) | Then::Split(key) => self.reload_open_item(key),
            Then::Pr(key) => {
                self.pulls.person = TextEdit::new("");
                self.pulls.link = TextEdit::new("");
                if self.open_key().as_ref() == Some(key) {
                    self.need_overview();
                }
            }
            Then::Nothing | Then::NewPr | Then::Many => {}
        }
    }

    pub(crate) fn force_item(&mut self, mut item: WorkItem) -> String {
        let key = key_of(&item.org, item.id);
        self.parked.remove(&key);
        self.server.remove(&key);
        if let Some(index) = self.index_of(&key) {
            item.account.clone_from(&self.items[index].account);
            if self.selected.as_ref() == Some(&key) {
                self.draft = Some(Draft::new(&item));
            }
            self.haystack[index] = crate::work_items::work_list_state::haystack(&item);
            self.items[index] = item;
            key
        } else {
            self.adopt(item)
        }
    }

    pub(crate) fn relist(&mut self) {
        self.refilter();
        self.rebuild_board();
        self.rebuild_results();
    }

    pub(crate) fn show_conflict(&mut self, index: usize) -> bool {
        let Some(review) = &mut self.review else { return false };
        let item = &self.items[index];
        let Some(server) = self.server.get(&review.item).filter(|s| s.rev != item.rev) else { return false };
        if server.rev > item.rev && differences(item, server).is_empty() && review.by.is_none() {
            self.items[index].rev = server.rev;
            self.items[index].changed.clone_from(&server.changed);
            self.server.remove(&self.review.as_ref().map(|r| r.item.clone()).unwrap_or_default());
            return false;
        }
        for change in differences(item, server) {
            match review.changes.iter_mut().find(|c| c.field == change.field) {
                Some(mine) => mine.server = Some(change.new.clone()),
                None => review.changes.push(Change { new: change.old.clone(), server: Some(change.new.clone()), mine: false, ..change }),
            }
        }
        review.conflict = Some(server.rev);
        true
    }
}
