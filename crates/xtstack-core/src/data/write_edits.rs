use std::fmt;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::data::write_dispatch::ReviewReport;
use crate::data::write_errors::PlanError;
use crate::dates::Day;
use crate::html::{can_write, edit_loses, is_blank};
use crate::model::{Hours, ItemForm, MergeStrategy, Person, PrKey, Project, Side, Vote, WorkItem};

pub const FILE_LIMIT: usize = 60 * 1024 * 1024;
pub const PR_TEXT_LIMIT: usize = 4000;
pub(crate) const TITLE_LIMIT: usize = 255;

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

    pub(crate) fn json(&self) -> Result<Option<Value>, PlanError> {
        let Some(value) = &self.value else { return Ok(None) };
        Ok(Some(match value {
            FieldValue::Text(text) => json!(text),
            FieldValue::Number(n) if !n.is_finite() => return Err(PlanError::BadValue(self.field.clone())),
            FieldValue::Number(n) if n.fract() == 0.0 && n.abs() < 1e15 => json!(*n as i64),
            FieldValue::Number(n) => json!(n),
            FieldValue::Flag(flag) => json!(flag),
            FieldValue::Date(text) => {
                json!(format!("{}T00:00:00Z", Day::from_iso(text).ok_or_else(|| PlanError::BadValue(self.field.clone()))?))
            }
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

    pub(crate) fn check(&self) -> Result<(), PlanError> {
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

pub(crate) fn check_title(title: &str) -> Result<(), PlanError> {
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

    pub(crate) fn check_shape(&self) -> Result<(), PlanError> {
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
        LinkEdit::Web { url, .. }
            if !url::Url::parse(url).is_ok_and(|u| ["https", "http"].contains(&u.scheme()) && u.host_str().is_some()) =>
        {
            Err(PlanError::BadLink(url.clone()))
        }
        LinkEdit::File { url, .. } if !url.starts_with("https://dev.azure.com/") => Err(PlanError::BadLink(url.clone())),
        _ => Ok(()),
    }
}

pub(crate) fn check_rich(edit: &FieldEdit, before: &str, markdown: bool) -> Result<(), PlanError> {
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

    pub(crate) fn body_field(&self) -> &'static str {
        if self.kind.eq_ignore_ascii_case("Bug") && !self.edits.iter().any(|e| e.field == field::REPRO) {
            field::REPRO
        } else {
            field::DESCRIPTION
        }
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

pub(crate) fn check_text(html: &str) -> Result<(), PlanError> {
    if is_blank(html) {
        return Err(PlanError::EmptyText);
    }
    if !can_write(html) {
        return Err(PlanError::Lossy("the comment".into()));
    }
    Ok(())
}
