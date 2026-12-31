use std::time::{Duration, SystemTime};

use crate::accounts::credentials::{Connection, Import};
use crate::accounts::session::{Session, sign_in};
use crate::ado_http::client::{AdoError, ErrorKind, Transport};
use crate::data::write_edits::{Finish, ItemPatch, NewItem, NewPr, PrEdit, Review, Spot, Upload};
use crate::data::write_errors::{PlanError, WriteError};
use crate::model::{FileRef, ItemComment, Person, PrKey, PrStatus, Project, ThreadStatus, Vote, WorkItem};
use crate::pull_requests::write_pr;
use crate::work_items::write_item;

pub const REVIEW_LIFETIME: Duration = Duration::from_secs(15 * 60);

#[derive(Clone, Debug, PartialEq)]
pub enum Write {
    Update(ItemPatch),
    UpdateMany { patches: Vec<ItemPatch>, before: Vec<Row<WorkItem>> },
    Create { place: Project, items: Vec<NewItem>, before: Vec<Row<WorkItem>> },
    Delete { spot: Spot, rev: u32, typed: u32 },
    Restore(Spot),
    Comment { spot: Spot, html: String },
    EditComment { spot: Spot, comment: u32, version: u32, html: String },
    DeleteComment { spot: Spot, comment: u32 },
    UploadFile { place: Project, file: Upload },
    AttachFiles { spot: Spot, rev: u32, files: Vec<Upload> },
    Review(Review),
    Vote { pr: PrKey, seen: u32, vote: Vote },
    Thread { pr: PrKey, thread: u32, status: ThreadStatus },
    UploadPrFile { pr: PrKey, file: Upload },
    LinkItems { pr: PrKey, add: Vec<Spot>, remove: Vec<Spot>, before: Vec<Row<u32>> },
    CreatePr(NewPr),
    EditPr { pr: PrKey, edit: PrEdit },
    AddReviewer { pr: PrKey, person: Person, required: bool },
    RemoveReviewer { pr: PrKey, person: Person },
    Finish { pr: PrKey, how: Finish },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Row<T> {
    Done(T),
    Failed(WriteError),
    Unsure(WriteError),
    NotSent,
}

impl<T> Row<T> {
    pub fn done(&self) -> Option<&T> {
        if let Row::Done(value) = self { Some(value) } else { None }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReviewReport {
    pub notes: Vec<Row<u32>>,
    pub vote: Option<Row<Vote>>,
}

impl ReviewReport {
    pub fn complete(&self) -> bool {
        self.notes.iter().all(|n| n.done().is_some()) && self.vote.as_ref().is_none_or(|v| v.done().is_some())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrState {
    pub place: Project,
    pub repo: String,
    pub id: u32,
    pub status: PrStatus,
    pub draft: bool,
    pub auto_complete: Option<Person>,
    pub merge: String,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Receipt {
    Item { item: Box<WorkItem>, notes: Vec<String> },
    Items(Vec<Row<WorkItem>>),
    Comment(ItemComment),
    Gone(u32),
    Restored(u32),
    File(FileRef),
    Review(ReviewReport),
    Vote(Vote),
    Thread(ThreadStatus),
    Links(Vec<Row<u32>>),
    Pr(PrState),
}

impl Write {
    pub fn places(&self) -> Vec<&Project> {
        match self {
            Write::Update(patch) => vec![&patch.place],
            Write::UpdateMany { patches, .. } => patches.iter().map(|p| &p.place).collect(),
            Write::Create { place, .. } | Write::UploadFile { place, .. } => vec![place],
            Write::Delete { spot, .. }
            | Write::Restore(spot)
            | Write::Comment { spot, .. }
            | Write::EditComment { spot, .. }
            | Write::DeleteComment { spot, .. }
            | Write::AttachFiles { spot, .. } => vec![&spot.place],
            Write::Review(review) => vec![&review.pr.place],
            Write::LinkItems { add, remove, .. } => add.iter().chain(remove).map(|s| &s.place).collect(),
            Write::CreatePr(new) => vec![&new.place],
            Write::Vote { pr, .. }
            | Write::Thread { pr, .. }
            | Write::UploadPrFile { pr, .. }
            | Write::EditPr { pr, .. }
            | Write::AddReviewer { pr, .. }
            | Write::RemoveReviewer { pr, .. }
            | Write::Finish { pr, .. } => vec![&pr.place],
        }
    }

    pub fn writing_as(&self) -> String {
        let mut lines: Vec<String> = Vec::new();
        for place in self.places() {
            let line = format!("{} to {}", place.account, place.org);
            if !lines.contains(&line) {
                lines.push(line);
            }
        }
        format!("Writing as {}", lines.join(", "))
    }

    pub fn is_code(&self) -> bool {
        !matches!(
            self,
            Write::Update(_)
                | Write::UpdateMany { .. }
                | Write::Create { .. }
                | Write::Delete { .. }
                | Write::Restore(_)
                | Write::Comment { .. }
                | Write::EditComment { .. }
                | Write::DeleteComment { .. }
                | Write::UploadFile { .. }
                | Write::AttachFiles { .. }
                | Write::LinkItems { .. }
        )
    }

    pub fn about(&self) -> (String, Vec<String>) {
        let fields = |patch: &ItemPatch| -> Vec<String> {
            patch.edits.iter().map(|e| e.field.clone()).chain((!patch.links.is_empty()).then(|| "links".to_string())).collect()
        };
        let item = |spot: &Spot| format!("item {}", spot.id);
        let pr = |key: &PrKey| format!("pull request {}", key.id);
        let one = |target: String, what: &str| (target, vec![what.to_string()]);
        match self {
            Write::Update(patch) => (format!("item {}", patch.id), fields(patch)),
            Write::UpdateMany { patches, .. } => {
                let ids: Vec<String> = patches.iter().map(|p| p.id.to_string()).collect();
                let mut names: Vec<String> = patches.iter().flat_map(fields).collect();
                names.sort();
                names.dedup();
                (format!("items {}", ids.join(", ")), names)
            }
            Write::Create { items, .. } => one(format!("{} new items", items.len()), "create"),
            Write::Delete { spot, .. } => one(item(spot), "delete to the Recycle Bin"),
            Write::Restore(spot) => one(item(spot), "restore"),
            Write::Comment { spot, .. } => one(item(spot), "comment"),
            Write::EditComment { spot, comment, .. } => one(item(spot), &format!("edit comment {comment}")),
            Write::DeleteComment { spot, comment } => one(item(spot), &format!("delete comment {comment}")),
            Write::UploadFile { .. } => one("attachment".into(), "upload"),
            Write::AttachFiles { spot, files, .. } => one(item(spot), &format!("attach {} files", files.len())),
            Write::Review(review) => one(pr(&review.pr), &format!("{} comments, vote {}", review.notes.len(), review.vote.is_some())),
            Write::Vote { pr: key, vote, .. } => one(pr(key), &format!("vote {vote:?}")),
            Write::Thread { pr: key, thread, status } => one(pr(key), &format!("thread {thread} {status:?}")),
            Write::UploadPrFile { pr: key, .. } => one(pr(key), "upload"),
            Write::LinkItems { pr: key, add, remove, .. } => one(pr(key), &format!("link {} and unlink {} items", add.len(), remove.len())),
            Write::CreatePr(_) => one("new pull request".into(), "create"),
            Write::EditPr { pr: key, .. } => one(pr(key), "edit"),
            Write::AddReviewer { pr: key, .. } => one(pr(key), "add reviewer"),
            Write::RemoveReviewer { pr: key, .. } => one(pr(key), "remove reviewer"),
            Write::Finish { pr: key, how } => {
                let what = match how {
                    Finish::Complete { .. } => "complete",
                    Finish::AutoComplete { .. } => "set auto-complete",
                    Finish::CancelAutoComplete => "cancel auto-complete",
                    Finish::Abandon => "abandon",
                    Finish::Reactivate => "reactivate",
                };
                one(pr(key), what)
            }
        }
    }
}

pub fn write_with(transport: &dyn Transport, found: &Import, write: &Write, reviewed: SystemTime) -> Result<Receipt, WriteError> {
    if SystemTime::now().duration_since(reviewed).is_ok_and(|age| age > REVIEW_LIFETIME) {
        return Err(WriteError::Expired);
    }
    let desk = Pens { transport, found };
    match write {
        Write::Update(patch) => write_item::update(&desk.pen(&patch.place, false)?, patch),
        Write::UpdateMany { patches, before } => write_item::update_many(&desk, patches, before),
        Write::Create { place, items, before } => write_item::create(&desk.pen(place, false)?, place, items, before),
        Write::Delete { spot, rev, typed } => write_item::delete(&desk.pen(&spot.place, false)?, spot, *rev, *typed),
        Write::Restore(spot) => write_item::restore(&desk.pen(&spot.place, false)?, spot),
        Write::Comment { spot, html } => write_item::comment(&desk.pen(&spot.place, false)?, spot, html),
        Write::EditComment { spot, comment, version, html } => {
            write_item::edit_comment(&desk.pen(&spot.place, false)?, spot, *comment, *version, html)
        }
        Write::DeleteComment { spot, comment } => write_item::delete_comment(&desk.pen(&spot.place, false)?, spot, *comment),
        Write::UploadFile { place, file } => write_item::upload(&desk.pen(place, false)?, place, file).map(Receipt::File),
        Write::AttachFiles { spot, rev, files } => write_item::attach(&desk.pen(&spot.place, false)?, spot, *rev, files),
        Write::Review(review) => write_pr::review(&desk.pen(&review.pr.place, true)?, review),
        Write::Vote { pr, seen, vote } => write_pr::vote(&desk.pen(&pr.place, true)?, pr, *seen, *vote),
        Write::Thread { pr, thread, status } => write_pr::thread(&desk.pen(&pr.place, true)?, pr, *thread, *status),
        Write::UploadPrFile { pr, file } => write_pr::upload(&desk.pen(&pr.place, true)?, pr, file),
        Write::LinkItems { pr, add, remove, before } => write_pr::link_items(&desk, pr, add, remove, before),
        Write::CreatePr(new) => write_pr::create(&desk.pen(&new.place, true)?, new),
        Write::EditPr { pr, edit } => write_pr::edit(&desk.pen(&pr.place, true)?, pr, edit),
        Write::AddReviewer { pr, person, required } => write_pr::add_reviewer(&desk.pen(&pr.place, true)?, pr, person, *required),
        Write::RemoveReviewer { pr, person } => write_pr::remove_reviewer(&desk.pen(&pr.place, true)?, pr, person),
        Write::Finish { pr, how } => write_pr::finish(&desk.pen(&pr.place, true)?, pr, how),
    }
}

pub(crate) struct Pens<'a> {
    transport: &'a dyn Transport,
    found: &'a Import,
}

impl<'a> Pens<'a> {
    pub(crate) fn allowed(&self, place: &Project, code: bool) -> Result<(), WriteError> {
        if let Some(acting) =
            self.found.writer(&place.org, &place.project, code).filter(|a| !a.account.eq_ignore_ascii_case(&place.account))
        {
            return Err(PlanError::WrongAccount { project: place.project.clone(), account: acting.account }.into());
        }
        Ok(())
    }

    pub(crate) fn pen(&self, place: &Project, code: bool) -> Result<Session<'a>, WriteError> {
        self.allowed(place, code)?;
        self.reader(place)
    }

    pub(crate) fn reader(&self, place: &Project) -> Result<Session<'a>, WriteError> {
        let in_org = |c: &&Connection| c.org.eq_ignore_ascii_case(&place.org);
        let named = |c: &&Connection| c.account.as_deref().is_none_or(|a| a.eq_ignore_ascii_case(&place.account));
        let mut options: Vec<&'a Connection> = self.found.connections.iter().filter(in_org).filter(named).collect();
        options.sort_by_key(|c| !c.project.eq_ignore_ascii_case(&place.project));
        let mut tried: Vec<&Connection> = Vec::new();
        let mut failed = None;
        for connection in options {
            if tried.iter().any(|c| c.token == connection.token) {
                continue;
            }
            tried.push(connection);
            match sign_in(self.transport, connection) {
                Ok(session) if session.identity.sign_in_name.eq_ignore_ascii_case(&place.account) => return Ok(session),
                Ok(_) => {}
                Err(error) if connection.account.is_some() => return Err(error.into()),
                Err(error) => failed = Some(error),
            }
        }
        Err(failed.unwrap_or_else(|| no_account(place)).into())
    }
}

pub(crate) fn no_account(place: &Project) -> AdoError {
    AdoError {
        kind: ErrorKind::NoAccount,
        status: None,
        account: place.account.as_str().into(),
        org: place.org.as_str().into(),
        key: "".into(),
        operation: "find the PAT",
        target: place.project.as_str().into(),
        hint: "this account has no PAT for this organization. Add it in Accounts. Nothing was written".into(),
        retry_after: None,
        unsure: false,
    }
}

pub(crate) fn each<W, T: Clone>(
    work: &[W],
    before: &[Row<T>],
    mut lost: impl FnMut(&W) -> Result<Option<T>, WriteError>,
    mut send: impl FnMut(&W) -> Result<T, WriteError>,
) -> Result<Vec<Row<T>>, WriteError> {
    if !before.is_empty() && before.len() != work.len() {
        return Err(PlanError::Rows.into());
    }
    let mut rows = Vec::with_capacity(work.len());
    let mut stopped = false;
    for (at, job) in work.iter().enumerate() {
        let old = before.get(at).cloned().unwrap_or(Row::NotSent);
        if stopped || matches!(old, Row::Done(_)) {
            rows.push(old);
            continue;
        }
        let was_lost = matches!(old, Row::Unsure(_));
        let result = if was_lost {
            match lost(job) {
                Ok(Some(value)) => Ok(value),
                Ok(None) => send(job),
                Err(error) => {
                    stopped = error.stops();
                    rows.push(Row::Unsure(error));
                    continue;
                }
            }
        } else {
            send(job)
        };
        rows.push(match result {
            Ok(value) => Row::Done(value),
            Err(error) => {
                stopped = error.stops();
                if error.unsure() { Row::Unsure(error) } else { Row::Failed(error) }
            }
        });
    }
    Ok(rows)
}
