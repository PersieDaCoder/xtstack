//! What a service must do to work in XTStack. One type for each service implements this.
//!
//! `found` holds only the connections of that service. An answer uses the types of `model.rs`, so no
//! screen knows which service it shows. What a service does not have answers with a plain reason.
//! `docs/connectors.md` says how to add a service.

use std::time::SystemTime;

use crate::accounts::account_desk::Trouble;
use crate::accounts::check_access::Verdict;
use crate::accounts::credentials::{Import, Secret};
use crate::ado_http::client::Transport;
use crate::ado_http::read_helpers::Limits;
use crate::connectors::provider::Provider;
use crate::data::live_pulse::{Pulse, PulseAsk};
use crate::data::read_dispatch::{Data, Read, Reply, Request};
use crate::data::write_dispatch::{Receipt, Write};
use crate::data::write_errors::WriteError;
use crate::home::read_home::{HomeAsk, HomeLoad};
use crate::model::{ItemDetail, ItemRef, PrDetail, PullRequest, Snapshot};
use crate::work_items::read_item_lists::ItemLists;

/// Gets the lists before the slow part of a snapshot is read.
pub type Early<'a> = Option<&'a dyn Fn(Snapshot)>;

pub struct Asked<'a> {
    pub org: &'a str,
    pub token: &'a Secret,
    /// The account that the user typed or that is saved. Jira cannot sign in without it.
    pub account: Option<&'a str>,
    pub projects: &'a [String],
}

pub trait Connector: Sync {
    fn provider(&self) -> Provider;

    /// Who the token belongs to, and what it may read. Only reads.
    fn verify(&self, web: &dyn Transport, asked: &Asked) -> Result<Verdict, Trouble>;

    /// Everything on the lists: your items, and the pull requests.
    fn snapshot(&self, web: &dyn Transport, found: Import, early: Early) -> Snapshot;

    /// Only the items. The readers in `skip` are left alone.
    fn items(&self, web: &dyn Transport, found: &Import, skip: &[String]) -> ItemLists;

    fn home(&self, web: &dyn Transport, found: Import, ask: &HomeAsk) -> HomeLoad;

    /// What changed. It is called every few seconds, so a connector keeps its own pace and answers
    /// with an empty pulse when it is too early for the limits of its service.
    fn pulse(&self, web: &dyn Transport, found: Import, ask: &PulseAsk) -> Pulse;

    fn pr_detail(&self, _web: &dyn Transport, _found: Import, _pr: &PullRequest, _limits: Limits) -> Result<PrDetail, String> {
        Err(self.has_no("pull requests"))
    }

    fn item_detail(&self, web: &dyn Transport, found: Import, wanted: &ItemRef) -> Result<ItemDetail, String>;

    fn answer(&self, web: &dyn Transport, found: Import, request: &Request) -> Result<Reply, String>;

    fn read(&self, web: &dyn Transport, found: Import, read: &Read) -> Result<Data, String>;

    fn write(&self, web: &dyn Transport, found: &Import, write: &Write, reviewed: SystemTime) -> Result<Receipt, WriteError>;

    fn has_no(&self, what: &str) -> String {
        format!("{} has no {what} in XTStack.", self.provider().name())
    }
}
