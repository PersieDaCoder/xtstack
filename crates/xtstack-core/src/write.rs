use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::client::{AdoError, ErrorKind, Transport};
use crate::credentials::{Connection, Import};
use crate::dates::Day;
use crate::html::{can_write, edit_loses, is_blank};
use crate::live::{Session, sign_in};
use crate::model::{
    Check, FileRef, Hours, ItemComment, ItemForm, Iteration, MergeStrategy, Person, PrComment, PrKey, PrStatus, PrThread, Project, Side, ThreadStatus, Vote, WorkItem,
};

mod item;
mod pull;

pub const REVIEW_LIFETIME: Duration = Duration::from_secs(15 * 60);
pub const FILE_LIMIT: usize = 60 * 1024 * 1024;
pub const PR_TEXT_LIMIT: usize = 4000;
const TITLE_LIMIT: usize = 255;

pub mod field {
    pub const TITLE: &str = "System.Title";
    pub const STATE: &str = "System.State";
    pub const ASSIGNEE: &str = "System.AssignedTo";
    pub const AREA: &str = "System.AreaPath";
    pub const ITERATION: &str = "System.IterationPath";
    pub const TAGS: &str = "System.Tags";
    pub const DESCRIPTION: &str = "System.Description";
    pub const CRITERIA: &str = "Microsoft.VSTS.Common.AcceptanceCriteria";
    pub const REPRO: &str = "Microsoft.VSTS.TCM.ReproSteps";
    pub const PRIORITY: &str = "Microsoft.VSTS.Common.Priority";
    pub const SEVERITY: &str = "Microsoft.VSTS.Common.Severity";
    pub const ACTIVITY: &str = "Microsoft.VSTS.Common.Activity";
    pub const ESTIMATE: &str = "Microsoft.VSTS.Scheduling.OriginalEstimate";
    pub const REMAINING: &str = "Microsoft.VSTS.Scheduling.RemainingWork";
    pub const COMPLETED: &str = "Microsoft.VSTS.Scheduling.CompletedWork";
    pub const START: &str = "Microsoft.VSTS.Scheduling.StartDate";
    pub const FINISH: &str = "Microsoft.VSTS.Scheduling.FinishDate";
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum FieldValue {
    Text(String),
    Number(f64),
    Flag(bool),
    Date(String),
    Person(Person),
    Html(String),
    Tags(Vec<String>),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FieldEdit {
    pub field: String,
    pub value: Option<FieldValue>,
}

impl FieldEdit {
    pub fn new(field: &str, value: Option<FieldValue>) -> FieldEdit {
        FieldEdit { field: field.to_string(), value }
    }

    pub fn text(field: &str, value: &str) -> FieldEdit {
        FieldEdit::new(field, (!value.is_empty()).then(|| FieldValue::Text(value.to_string())))
    }

    pub fn html(field: &str, value: &str) -> FieldEdit {
        FieldEdit::new(field, (!value.is_empty()).then(|| FieldValue::Html(value.to_string())))
    }

    pub fn hours(field: &str, value: Option<Hours>) -> FieldEdit {
        FieldEdit::new(field, value.map(|h| FieldValue::Number(h.get())))
    }

    pub fn day(field: &str, value: Option<Day>) -> FieldEdit {
        FieldEdit::new(field, value.map(|d| FieldValue::Date(d.to_string())))
    }

    pub fn assignee(person: Option<Person>) -> FieldEdit {
        FieldEdit::new(field::ASSIGNEE, person.map(FieldValue::Person))
    }

    pub fn tags(tags: &[String]) -> FieldEdit {
        FieldEdit::new(field::TAGS, Some(FieldValue::Tags(tags.to_vec())))
    }

    pub fn shown(&self) -> String {
        match &self.value {
            None => String::new(),
            Some(FieldValue::Text(text) | FieldValue::Date(text)) => text.clone(),
            Some(FieldValue::Number(number)) => number.to_string(),
            Some(FieldValue::Flag(flag)) => flag.to_string(),
            Some(FieldValue::Person(person)) => person.name.clone(),
            Some(FieldValue::Html(html)) => crate::html::to_text(html),
            Some(FieldValue::Tags(tags)) => tags.join("; "),
        }
    }

    fn json(&self) -> Result<Option<Value>, PlanError> {
        let Some(value) = &self.value else { return Ok(None) };
        Ok(Some(match value {
            FieldValue::Text(text) => json!(text),
            FieldValue::Number(n) if !n.is_finite() => return Err(PlanError::BadValue(self.field.clone())),
            FieldValue::Number(n) if n.fract() == 0.0 && n.abs() < 1e15 => json!(*n as i64),
            FieldValue::Number(n) => json!(n),
            FieldValue::Flag(flag) => json!(flag),
            FieldValue::Date(text) => json!(format!("{}T00:00:00Z", Day::from_iso(text).ok_or_else(|| PlanError::BadValue(self.field.clone()))?)),
            FieldValue::Person(person) if person.unique.trim().is_empty() => return Err(PlanError::UnknownPerson(person.name.clone())),
            FieldValue::Person(person) => json!(person.unique),
            FieldValue::Html(html) => json!(html),
            FieldValue::Tags(tags) => {
                if tags.iter().any(|t| t.trim().is_empty() || t.contains([';', ','])) {
                    return Err(PlanError::BadValue(self.field.clone()));
                }
                json!(tags.iter().map(|t| t.trim()).collect::<Vec<_>>().join("; "))
            }
        }))
    }

    fn check(&self) -> Result<(), PlanError> {
        let known = !self.field.is_empty() && self.field.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_');
        let fixed = ["System.Id", "System.Rev", "System.TeamProject", "System.WorkItemType", "System.History"];
        if !known || fixed.iter().any(|f| f.eq_ignore_ascii_case(&self.field)) {
            return Err(PlanError::BadField(self.field.clone()));
        }
        if self.field == field::TITLE {
            check_title(&self.shown())?;
        }
        self.json().map(|_| ())
    }
}

fn check_title(title: &str) -> Result<(), PlanError> {
    if title.trim().is_empty() {
        return Err(PlanError::EmptyTitle);
    }
    if title.chars().count() > TITLE_LIMIT {
        return Err(PlanError::LongTitle);
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ItemRel {
    Related,
    Child,
    Predecessor,
    Successor,
    Duplicate,
    DuplicateOf,
}

impl ItemRel {
    pub fn name(self) -> &'static str {
        match self {
            ItemRel::Related => "System.LinkTypes.Related",
            ItemRel::Child => "System.LinkTypes.Hierarchy-Forward",
            ItemRel::Predecessor => "System.LinkTypes.Dependency-Reverse",
            ItemRel::Successor => "System.LinkTypes.Dependency-Forward",
            ItemRel::Duplicate => "System.LinkTypes.Duplicate-Forward",
            ItemRel::DuplicateOf => "System.LinkTypes.Duplicate-Reverse",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LinkEdit {
    Parent(Option<u32>),
    Item { rel: ItemRel, id: u32 },
    Web { url: String, comment: String },
    File { url: String, name: String },
    PullRequest { project_id: String, repo_id: String, id: u32 },
    Remove { rel: String, url: String },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ItemPatch {
    pub place: Project,
    pub id: u32,
    pub rev: u32,
    pub edits: Vec<FieldEdit>,
    pub links: Vec<LinkEdit>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewRow {
    pub name: String,
    pub old: String,
    pub new: String,
}

impl ItemPatch {
    pub fn new(item: &WorkItem, account: &str) -> ItemPatch {
        let place = Project { org: item.org.clone(), project: item.project.clone(), account: account.to_string() };
        ItemPatch { place, id: item.id, rev: item.rev, edits: Vec::new(), links: Vec::new() }
    }

    pub fn state(item: &WorkItem, account: &str, state: &str) -> ItemPatch {
        ItemPatch::new(item, account).with(FieldEdit::text(field::STATE, state))
    }

    pub fn with(mut self, edit: FieldEdit) -> ItemPatch {
        self.edits.retain(|e| !e.field.eq_ignore_ascii_case(&edit.field));
        self.edits.push(edit);
        self
    }

    pub fn link(mut self, link: LinkEdit) -> ItemPatch {
        self.links.push(link);
        self
    }

    pub fn check(&self, form: &ItemForm) -> Result<Vec<ReviewRow>, PlanError> {
        self.check_shape()?;
        for edit in &self.edits {
            check_rich(edit, form.value(&edit.field), form.is_markdown(&edit.field))?;
        }
        let rows = self.edits.iter().map(|e| {
            let old = form.value(&e.field);
            let old = if matches!(e.value, Some(FieldValue::Html(_))) { crate::html::to_text(old) } else { old.to_string() };
            ReviewRow { name: e.field.clone(), old, new: e.shown() }
        });
        Ok(rows.filter(|r| r.old != r.new || self.is_html(&r.name)).collect())
    }

    fn is_html(&self, field: &str) -> bool {
        self.edits.iter().any(|e| e.field == field && matches!(e.value, Some(FieldValue::Html(_))))
    }

    fn check_shape(&self) -> Result<(), PlanError> {
        if self.edits.is_empty() && self.links.is_empty() {
            return Err(PlanError::NoChanges);
        }
        self.edits.iter().try_for_each(FieldEdit::check)?;
        if self.edits.iter().any(|e| [field::TITLE, field::STATE].contains(&e.field.as_str()) && e.value.is_none()) {
            return Err(PlanError::EmptyTitle);
        }
        self.links.iter().try_for_each(check_link)
    }
}

fn check_link(link: &LinkEdit) -> Result<(), PlanError> {
    match link {
        LinkEdit::Web { url, .. } if !url::Url::parse(url).is_ok_and(|u| ["https", "http"].contains(&u.scheme()) && u.host_str().is_some()) => {
            Err(PlanError::BadLink(url.clone()))
        }
        LinkEdit::File { url, .. } if !url.starts_with("https://dev.azure.com/") => Err(PlanError::BadLink(url.clone())),
        _ => Ok(()),
    }
}

fn check_rich(edit: &FieldEdit, before: &str, markdown: bool) -> Result<(), PlanError> {
    let known = [field::DESCRIPTION, field::CRITERIA, field::REPRO].contains(&edit.field.as_str());
    match &edit.value {
        _ if markdown => Err(PlanError::Markdown(edit.field.clone())),
        Some(FieldValue::Html(after)) if edit_loses(before, after) => Err(PlanError::Lossy(edit.field.clone())),
        Some(FieldValue::Text(_)) if known => Err(PlanError::Lossy(edit.field.clone())),
        None if known && !before.is_empty() && edit_loses(before, "") => Err(PlanError::Lossy(edit.field.clone())),
        _ => Ok(()),
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NewItem {
    pub kind: String,
    pub title: String,
    pub description: String,
    pub edits: Vec<FieldEdit>,
    pub parent: Option<u32>,
    pub links: Vec<LinkEdit>,
}

impl NewItem {
    pub fn check(&self) -> Result<(), PlanError> {
        check_title(&self.title)?;
        if is_blank(&self.description) {
            return Err(PlanError::EmptyDescription);
        }
        if self.kind.trim().is_empty() {
            return Err(PlanError::BadField("System.WorkItemType".into()));
        }
        let description = FieldEdit::html(self.body_field(), &self.description);
        for edit in self.edits.iter().chain([&description]) {
            edit.check()?;
            check_rich(edit, "", false)?;
        }
        if self.links.iter().any(|l| matches!(l, LinkEdit::Remove { .. } | LinkEdit::Parent(_))) {
            return Err(PlanError::BadLink("a new item has no links to change".into()));
        }
        self.links.iter().try_for_each(check_link)
    }

    fn body_field(&self) -> &'static str {
        if self.kind.eq_ignore_ascii_case("Bug") && !self.edits.iter().any(|e| e.field == field::REPRO) { field::REPRO } else { field::DESCRIPTION }
    }
}

#[derive(Clone, PartialEq)]
pub struct Upload {
    pub name: String,
    pub bytes: Arc<[u8]>,
    pub url: Option<String>,
}

impl fmt::Debug for Upload {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Upload({}, {} bytes, sent {})", self.name, self.bytes.len(), self.url.is_some())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spot {
    pub place: Project,
    pub id: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum NoteTarget {
    Pr,
    File(String),
    Lines { path: String, side: Side, first: u32, last: u32, last_width: u32 },
    Reply(u32),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub target: NoteTarget,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Review {
    pub pr: PrKey,
    pub seen: u32,
    pub compared_from: Option<u32>,
    pub notes: Vec<Note>,
    pub vote: Option<Vote>,
    pub before: Option<ReviewReport>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewPr {
    pub place: Project,
    pub repo: String,
    pub source: String,
    pub target: String,
    pub title: String,
    pub description: String,
    pub draft: bool,
    pub reviewers: Vec<(Person, bool)>,
    pub items: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Swap {
    pub old: String,
    pub new: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrEdit {
    pub title: Option<Swap>,
    pub description: Option<Swap>,
    pub target: Option<Swap>,
    pub draft: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergeOptions {
    pub strategy: MergeStrategy,
    pub delete_source: bool,
    pub close_items: bool,
    pub message: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Finish {
    Complete { seen: u32, options: MergeOptions },
    AutoComplete { seen: u32, options: MergeOptions },
    CancelAutoComplete,
    Abandon,
    Reactivate,
}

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

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlanError {
    NoChanges,
    EmptyTitle,
    LongTitle,
    EmptyDescription,
    EmptyText,
    LongText(usize),
    UnknownPerson(String),
    BadField(String),
    BadValue(String),
    BadLink(String),
    Lossy(String),
    Markdown(String),
    WrongId,
    NotYours,
    WrongAccount { project: String, account: String },
    TooLarge(String),
    NoFile(String),
    PrClosed,
    PrDraft,
    PrConflict,
    Changed(&'static str),
    Strategy(MergeStrategy),
    Rows,
}

impl fmt::Display for PlanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoChanges => f.write_str("nothing changed"),
            Self::EmptyTitle => f.write_str("the title or state is empty"),
            Self::LongTitle => write!(f, "the title has more than {TITLE_LIMIT} characters"),
            Self::EmptyDescription => f.write_str("the description is empty"),
            Self::EmptyText => f.write_str("the comment is empty"),
            Self::LongText(limit) => write!(f, "the text has more than {limit} characters"),
            Self::UnknownPerson(name) => write!(f, "{name} has no sign-in name; choose the person from the list"),
            Self::BadField(name) => write!(f, "{name} cannot be changed here"),
            Self::BadValue(name) => write!(f, "the value of {name} is not valid"),
            Self::BadLink(link) => write!(f, "this link is not valid: {link}"),
            Self::Lossy(name) => write!(f, "{name} holds formatting that this change would lose; open it in Azure DevOps"),
            Self::Markdown(name) => write!(f, "{name} is stored as Markdown; open it in Azure DevOps"),
            Self::WrongId => f.write_str("the typed ID is not the ID of this item"),
            Self::NotYours => f.write_str("this comment was written by another person"),
            Self::WrongAccount { project, account } => write!(f, "{project} writes as {account}. Change the account in Accounts first"),
            Self::TooLarge(name) => write!(f, "{name} is larger than {} MB", FILE_LIMIT / 1024 / 1024),
            Self::NoFile(path) => write!(f, "{path} is not in the changes that you compared"),
            Self::PrClosed => f.write_str("the pull request is not in the right state for this; read it again"),
            Self::PrDraft => f.write_str("the pull request is a draft; publish it first"),
            Self::PrConflict => f.write_str("the pull request has merge conflicts"),
            Self::Changed(what) => write!(f, "the {what} changed after you opened it; read it again"),
            Self::Strategy(strategy) => write!(f, "the branch policy does not allow the merge type {strategy:?}"),
            Self::Rows => f.write_str("the earlier result does not belong to this batch"),
        }
    }
}

impl std::error::Error for PlanError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerChange {
    pub field: String,
    pub before: Option<String>,
    pub now: String,
    pub mine: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stale {
    pub server: WorkItem,
    pub assignee: Option<Person>,
    pub by: Person,
    pub when: String,
    pub changes: Vec<ServerChange>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewPush {
    pub seen: u32,
    pub latest: u32,
    pub pushed: Vec<Iteration>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum WriteError {
    Plan(PlanError),
    Expired,
    Setup(String),
    Stale(Box<Stale>),
    NewPush(NewPush),
    Policy(Vec<Check>),
    NotAttached { files: Vec<Upload>, cause: Box<WriteError> },
    Ado(Box<AdoError>),
}

impl From<PlanError> for WriteError {
    fn from(error: PlanError) -> Self {
        WriteError::Plan(error)
    }
}

impl From<AdoError> for WriteError {
    fn from(error: AdoError) -> Self {
        WriteError::Ado(Box::new(error))
    }
}

impl WriteError {
    pub fn unsure(&self) -> bool {
        match self {
            WriteError::Ado(error) => error.unsure,
            WriteError::NotAttached { cause, .. } => cause.unsure(),
            _ => false,
        }
    }

    fn stops(&self) -> bool {
        let WriteError::Ado(error) = self else { return false };
        error.unsure
            || matches!(
                error.kind,
                ErrorKind::NotSignedIn | ErrorKind::Unauthorized | ErrorKind::Forbidden | ErrorKind::Throttled | ErrorKind::Network | ErrorKind::NoAccount | ErrorKind::Blocked
            )
    }
}

impl fmt::Display for WriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Plan(error) => write!(f, "Nothing was written: {error}."),
            Self::Expired => f.write_str("Nothing was written: the review is older than 15 minutes. Review the change again."),
            Self::Setup(error) => write!(f, "Nothing was written: {error}"),
            Self::Stale(stale) => write!(f, "Nothing was written: {} saved revision {} of {} after you opened it.", stale.by.name, stale.server.rev, stale.server.id),
            Self::NewPush(push) => write!(f, "Nothing was sent: the author pushed after you read the changes ({} to {}). Your draft is kept.", push.seen, push.latest),
            Self::Policy(checks) => {
                let names: Vec<&str> = checks.iter().map(|c| c.name.as_str()).collect();
                write!(f, "Nothing was written: the branch policy is not satisfied ({}).", names.join(", "))
            }
            Self::NotAttached { cause, .. } => write!(f, "The files were not all attached. {cause}"),
            Self::Ado(error) => write!(f, "{error}."),
        }
    }
}

impl std::error::Error for WriteError {}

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
        Write::Update(patch) => item::update(&desk.pen(&patch.place, false)?, patch),
        Write::UpdateMany { patches, before } => item::update_many(&desk, patches, before),
        Write::Create { place, items, before } => item::create(&desk.pen(place, false)?, place, items, before),
        Write::Delete { spot, rev, typed } => item::delete(&desk.pen(&spot.place, false)?, spot, *rev, *typed),
        Write::Restore(spot) => item::restore(&desk.pen(&spot.place, false)?, spot),
        Write::Comment { spot, html } => item::comment(&desk.pen(&spot.place, false)?, spot, html),
        Write::EditComment { spot, comment, version, html } => item::edit_comment(&desk.pen(&spot.place, false)?, spot, *comment, *version, html),
        Write::DeleteComment { spot, comment } => item::delete_comment(&desk.pen(&spot.place, false)?, spot, *comment),
        Write::UploadFile { place, file } => item::upload(&desk.pen(place, false)?, place, file).map(Receipt::File),
        Write::AttachFiles { spot, rev, files } => item::attach(&desk.pen(&spot.place, false)?, spot, *rev, files),
        Write::Review(review) => pull::review(&desk.pen(&review.pr.place, true)?, review),
        Write::Vote { pr, seen, vote } => pull::vote(&desk.pen(&pr.place, true)?, pr, *seen, *vote),
        Write::Thread { pr, thread, status } => pull::thread(&desk.pen(&pr.place, true)?, pr, *thread, *status),
        Write::UploadPrFile { pr, file } => pull::upload(&desk.pen(&pr.place, true)?, pr, file),
        Write::LinkItems { pr, add, remove, before } => pull::link_items(&desk, pr, add, remove, before),
        Write::CreatePr(new) => pull::create(&desk.pen(&new.place, true)?, new),
        Write::EditPr { pr, edit } => pull::edit(&desk.pen(&pr.place, true)?, pr, edit),
        Write::AddReviewer { pr, person, required } => pull::add_reviewer(&desk.pen(&pr.place, true)?, pr, person, *required),
        Write::RemoveReviewer { pr, person } => pull::remove_reviewer(&desk.pen(&pr.place, true)?, pr, person),
        Write::Finish { pr, how } => pull::finish(&desk.pen(&pr.place, true)?, pr, how),
    }
}

struct Pens<'a> {
    transport: &'a dyn Transport,
    found: &'a Import,
}

impl<'a> Pens<'a> {
    fn allowed(&self, place: &Project, code: bool) -> Result<(), WriteError> {
        if let Some(acting) = self.found.writer(&place.org, &place.project, code).filter(|a| !a.account.eq_ignore_ascii_case(&place.account)) {
            return Err(PlanError::WrongAccount { project: place.project.clone(), account: acting.account }.into());
        }
        Ok(())
    }

    fn pen(&self, place: &Project, code: bool) -> Result<Session<'a>, WriteError> {
        self.allowed(place, code)?;
        self.reader(place)
    }

    fn reader(&self, place: &Project) -> Result<Session<'a>, WriteError> {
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

fn no_account(place: &Project) -> AdoError {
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

fn each<W, T: Clone>(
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

fn check_text(html: &str) -> Result<(), PlanError> {
    if is_blank(html) {
        return Err(PlanError::EmptyText);
    }
    if !can_write(html) {
        return Err(PlanError::Lossy("the comment".into()));
    }
    Ok(())
}
