use std::fmt;

use crate::ado_http::client::{AdoError, ErrorKind};
use crate::data::write_edits::{FILE_LIMIT, TITLE_LIMIT, Upload};
use crate::model::{Check, Iteration, MergeStrategy, Person, WorkItem};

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

    pub(crate) fn stops(&self) -> bool {
        let WriteError::Ado(error) = self else { return false };
        error.unsure
            || matches!(
                error.kind,
                ErrorKind::NotSignedIn
                    | ErrorKind::Unauthorized
                    | ErrorKind::Forbidden
                    | ErrorKind::Throttled
                    | ErrorKind::Network
                    | ErrorKind::NoAccount
                    | ErrorKind::Blocked
            )
    }
}

impl fmt::Display for WriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Plan(error) => write!(f, "Nothing was written: {error}."),
            Self::Expired => f.write_str("Nothing was written: the review is older than 15 minutes. Review the change again."),
            Self::Setup(error) => write!(f, "Nothing was written: {error}"),
            Self::Stale(stale) => write!(
                f,
                "Nothing was written: {} saved revision {} of {} after you opened it.",
                stale.by.name, stale.server.rev, stale.server.id
            ),
            Self::NewPush(push) => write!(
                f,
                "Nothing was sent: the author pushed after you read the changes ({} to {}). Your draft is kept.",
                push.seen, push.latest
            ),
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
