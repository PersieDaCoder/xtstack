//! The connector of Azure DevOps. The work is in the modules by feature; this only names it.
//! Read `docs/live-updates.md` before you change how it reads.

use std::time::SystemTime;

use crate::accounts::account_desk::Trouble;
use crate::accounts::check_access::{Verdict, verify_with};
use crate::accounts::credentials::Import;
use crate::ado_http::client::Transport;
use crate::ado_http::read_helpers::Limits;
use crate::connectors::connector::{Asked, Connector, Early};
use crate::connectors::provider::Provider;
use crate::data::live_pulse::{Pulse, PulseAsk, load_pulse_with};
use crate::data::read_dispatch::{Data, Read, Reply, Request, answer_with, read_with};
use crate::data::read_snapshot::load_snapshot_early;
use crate::data::write_dispatch::{Receipt, Write, write_with};
use crate::data::write_errors::WriteError;
use crate::home::read_home::{HomeAsk, HomeLoad, load_home_with};
use crate::model::{ItemDetail, ItemRef, PrDetail, PullRequest, Snapshot};
use crate::pull_requests::read_pr_files::load_pr_detail_with;
use crate::work_items::read_item::load_item_detail_with;
use crate::work_items::read_item_lists::{ItemLists, load_items_with};

pub struct AzureDevOps;

impl Connector for AzureDevOps {
    fn provider(&self) -> Provider {
        Provider::AzureDevOps
    }

    fn verify(&self, web: &dyn Transport, asked: &Asked) -> Result<Verdict, Trouble> {
        verify_with(web, asked.org, asked.token, asked.projects)
    }

    fn snapshot(&self, web: &dyn Transport, found: Import, early: Early) -> Snapshot {
        load_snapshot_early(web, found, early).0
    }

    fn items(&self, web: &dyn Transport, found: &Import, skip: &[String]) -> ItemLists {
        load_items_with(web, found, skip)
    }

    fn home(&self, web: &dyn Transport, found: Import, ask: &HomeAsk) -> HomeLoad {
        load_home_with(web, found, ask)
    }

    fn pulse(&self, web: &dyn Transport, found: Import, ask: &PulseAsk) -> Pulse {
        load_pulse_with(web, found, ask)
    }

    fn pr_detail(&self, web: &dyn Transport, found: Import, pr: &PullRequest, limits: Limits) -> Result<PrDetail, String> {
        load_pr_detail_with(web, found, pr, limits)
    }

    fn item_detail(&self, web: &dyn Transport, found: Import, wanted: &ItemRef) -> Result<ItemDetail, String> {
        load_item_detail_with(web, found, wanted)
    }

    fn answer(&self, web: &dyn Transport, found: Import, request: &Request) -> Result<Reply, String> {
        answer_with(web, found, request)
    }

    fn read(&self, web: &dyn Transport, found: Import, read: &Read) -> Result<Data, String> {
        read_with(web, found, read)
    }

    fn write(&self, web: &dyn Transport, found: &Import, write: &Write, reviewed: SystemTime) -> Result<Receipt, WriteError> {
        write_with(web, found, write, reviewed)
    }
}
