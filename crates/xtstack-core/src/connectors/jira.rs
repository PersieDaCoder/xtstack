//! The connector of Jira Cloud. The work is in the modules by feature; this only names it.
//!
//! An account signs in with its email and an API token. Jira has no code, so there are no pull requests.

use std::time::SystemTime;

use crate::accounts::account_book::{Access, Finding, Reach};
use crate::accounts::account_desk::Trouble;
use crate::accounts::check_access::Verdict;
use crate::accounts::credentials::{Connection, Import};
use crate::ado_http::client::{AdoError, ErrorKind, Transport, segment};
use crate::connectors::connector::{Asked, Connector, Early};
use crate::connectors::jira_client::{Site, first};
use crate::connectors::provider::{Provider, host_and_path};
use crate::connectors::{jira_form, jira_home, jira_pulse, jira_read, jira_sprint, jira_write};
use crate::data::live_pulse::{Pulse, PulseAsk};
use crate::data::read_dispatch::{Data, Read, Reply, Request};
use crate::data::write_dispatch::{Receipt, Write};
use crate::data::write_errors::WriteError;
use crate::home::read_home::{HomeAsk, HomeLoad};
use crate::model::{ItemDetail, ItemRef, Project, Snapshot};
use crate::work_items::read_item_lists::ItemLists;

pub struct Jira;

impl Connector for Jira {
    fn provider(&self) -> Provider {
        Provider::Jira
    }

    fn verify(&self, web: &dyn Transport, asked: &Asked) -> Result<Verdict, Trouble> {
        let (host, key) = host_and_path(asked.org);
        let Some(account) = asked.account.map(str::trim).filter(|a| !a.is_empty()) else {
            return Err(Trouble::new("Jira signs in with an email and an API token.", "Enter the email of your Atlassian account."));
        };
        let connection = Connection {
            key: asked.org.to_owned(),
            org: asked.org.to_owned(),
            project: key.to_owned(),
            token: asked.token.clone(),
            account: Some(account.to_owned()),
        };
        let site = Site::open(web, &connection).map_err(|error| no_identity(&error, host))?;
        let project = site.client.get(&format!("/rest/api/3/project/{}", segment(key)), "read the project");
        let work = project.and_then(|_| site.search(&site.in_project(), &["summary"], 1, "read issues"));
        Ok(Verdict {
            id: site.me.id.clone(),
            org: asked.org.to_owned(),
            account: account.to_owned(),
            display_name: site.me.name.clone(),
            listing: Finding::reads(),
            projects: vec![key.to_owned()],
            access: vec![Access {
                project: key.to_owned(),
                work: finding(work.err()),
                code: Finding::untested(&self.has_no("code")),
                build: Finding::untested(&self.has_no("builds")),
            }],
        })
    }

    fn snapshot(&self, web: &dyn Transport, found: Import, _early: Early) -> Snapshot {
        jira_read::snapshot(web, &found)
    }

    fn items(&self, web: &dyn Transport, found: &Import, skip: &[String]) -> ItemLists {
        jira_read::items(web, found, skip)
    }

    fn home(&self, web: &dyn Transport, found: Import, ask: &HomeAsk) -> HomeLoad {
        jira_home::home(web, &found, ask)
    }

    fn pulse(&self, web: &dyn Transport, found: Import, ask: &PulseAsk) -> Pulse {
        jira_pulse::pulse(web, &found, ask)
    }

    fn item_detail(&self, web: &dyn Transport, found: Import, wanted: &ItemRef) -> Result<ItemDetail, String> {
        let place = Project { org: wanted.org.clone(), project: wanted.project.clone(), account: wanted.account.clone() };
        let (mut detail, reader) = first(web, &found, &place, |site| jira_form::detail(site, wanted.id))?;
        if !reader.eq_ignore_ascii_case(&wanted.account) {
            detail.errors.push(format!("read with {reader}; {} could not read it", wanted.account));
        }
        Ok(detail)
    }

    fn answer(&self, web: &dyn Transport, found: Import, request: &Request) -> Result<Reply, String> {
        match request {
            Request::Sprints { place, team } => {
                first(web, &found, place, |site| jira_sprint::plan(site, team.as_deref())).map(|r| Reply::Sprints(r.0))
            }
            Request::SprintItems { place, sprint, .. } => {
                first(web, &found, place, |site| jira_sprint::sprint_items(site, sprint)).map(|r| Reply::Items(r.0))
            }
            Request::FilterTasks { places, filter } => jira_read::filter_tasks(web, &found, places, filter).map(Reply::Items),
            Request::Queries { .. } | Request::Run { .. } => Err(self.has_no("queries")),
        }
    }

    fn read(&self, web: &dyn Transport, found: Import, read: &Read) -> Result<Data, String> {
        jira_read::read(web, &found, read)
    }

    fn write(&self, web: &dyn Transport, found: &Import, write: &Write, reviewed: SystemTime) -> Result<Receipt, WriteError> {
        jira_write::write(web, found, write, reviewed)
    }
}

fn finding(error: Option<AdoError>) -> Finding {
    let Some(error) = error else { return Finding::reads() };
    let (reach, note) = match error.kind {
        ErrorKind::Unauthorized | ErrorKind::Forbidden => {
            (Reach::NoAccess, "The account may not read this project. Ask a project administrator for access.".to_owned())
        }
        ErrorKind::NotFound => {
            (Reach::NotFound, "The project does not exist, or it is hidden from this account. Check the key, or ask for access.".to_owned())
        }
        _ => (Reach::Failed, format!("{}. Check again later.", error.hint)),
    };
    Finding { reach, note }
}

fn no_identity(error: &AdoError, host: &str) -> Trouble {
    match (error.status, error.kind) {
        (Some(401 | 403), _) => Trouble::new(
            format!("{host} refused the email with this API token."),
            "Check the email. Use an API token without scopes from your Atlassian account, and copy it again.",
        ),
        (Some(300..=399 | 404), _) => {
            Trouble::new(format!("{host} is not a site of Jira Cloud."), "Use the address of the site, such as example.atlassian.net.")
        }
        (_, ErrorKind::Network) => Trouble::new(format!("{}.", error.hint), "Check the network connection, then verify again."),
        _ => Trouble::new(format!("{}.", error.hint), "Try again later."),
    }
}
