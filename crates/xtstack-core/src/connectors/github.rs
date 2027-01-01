//! The connector of GitHub: github.com with a fine-grained or a classic token.
//!
//! | In XTStack | On GitHub |
//! |---|---|
//! | Work item | Issue |
//! | Sprint | Milestone |
//! | Tag | Label |
//! | Vote | Review |
//! | Push (iteration) | Commit |
//! | Linked item of a pull request | "Closes #12" in its description |

use std::collections::HashSet;
use std::time::SystemTime;

use crate::accounts::account_book::{Access, Finding, Reach};
use crate::accounts::account_desk::Trouble;
use crate::accounts::check_access::Verdict;
use crate::accounts::credentials::{Connection, Import};
use crate::ado_http::client::{AdoError, ErrorKind, Transport};
use crate::ado_http::read_helpers::{Limits, is_expected, is_refused, par_map};
use crate::connectors::connector::{Asked, Connector, Early};
use crate::connectors::github_client::{Hub, client, first, is_chosen, readers, sign_in, sign_in_all, wait};
use crate::connectors::github_forms::{
    branches, builds, iteration_tree, kind, kinds, load_form, load_plan, load_sprint_items, people, repos, tags,
};
use crate::connectors::github_home::load_home;
use crate::connectors::github_items::{load_detail, load_items, my_items};
use crate::connectors::github_pull_detail::load_overview;
use crate::connectors::github_pull_files::load_files;
use crate::connectors::github_pulls::{With, contributors, find, my_done, my_open};
use crate::connectors::github_pulse::load_pulse;
use crate::connectors::github_search::{load_any, load_changed, load_filtered, load_mentions, load_words};
use crate::connectors::provider::{Provider, org_name};
use crate::connectors::{github_item_writes as item_writes, github_pull_writes as pull_writes};
use crate::data::live_pulse::{Pulse, PulseAsk};
use crate::data::read_dispatch::{Data, Read, Reply, Request};
use crate::data::write_dispatch::{REVIEW_LIFETIME, Receipt, Write};
use crate::data::write_errors::WriteError;
use crate::home::read_home::{HomeAsk, HomeLoad};
use crate::model::{Account, Area, Fault, ItemDetail, ItemRef, PrDetail, Project, PullRequest, Snapshot};
use crate::work_items::read_item_lists::ItemLists;

pub struct GitHub;

fn finding<T>(result: &Result<T, AdoError>, permission: &str) -> Finding {
    let Err(error) = result else { return Finding::reads() };
    let (reach, note) = match error.status {
        Some(401 | 403) => (Reach::NoAccess, format!("The token may not read this. A fine-grained token needs {permission}: read.")),
        Some(404) => (Reach::NotFound, format!("Not found. The token needs access to this repository, with {permission}: read.")),
        Some(410) => (Reach::NoAccess, "The repository has this switched off.".to_owned()),
        _ => (Reach::Failed, format!("{}.", error.hint)),
    };
    Finding { reach, note }
}

fn no_sign_in(error: &AdoError) -> Trouble {
    let fix = match error.kind {
        ErrorKind::Unauthorized => {
            "Copy the token again, or make a new one on GitHub: Settings, Developer settings, Personal access tokens."
        }
        ErrorKind::Network => "Check the network connection, then verify again.",
        ErrorKind::Throttled => "Wait some minutes, then verify again.",
        _ => "Try again later.",
    };
    Trouble::new(format!("{error}."), fix)
}

fn load_snapshot(web: &dyn Transport, found: &Import, early: Early) -> Snapshot {
    let connections: Vec<&Connection> = found.connections.iter().collect();
    let (hubs, refused) = sign_in_all(web, &connections);
    let mut out = Snapshot { errors: found.problems.clone(), ..Snapshot::default() };
    let fault = |out: &mut Snapshot, connection: &Connection, account: &str, area: Area, error: &AdoError| {
        out.errors.push(error.to_string());
        out.faults.push(Fault {
            org: connection.org.clone(),
            account: account.to_owned(),
            area,
            refused: is_refused(error),
            text: error.to_string(),
        });
    };
    for (connection, error) in &refused {
        fault(&mut out, connection, connection.account.as_deref().unwrap_or_default(), Area::SignIn, error);
    }
    for hub in &hubs {
        if !out.accounts.iter().any(|a| hub.is_me(&a.sign_in_name)) {
            // GitHub names people by their login in every list, so the app must know you by it.
            out.accounts.push(Account { sign_in_name: hub.login.clone(), display_name: hub.login.clone() });
        }
        out.projects.push(hub.place());
    }
    let with = With { threads: true, commits: true };
    let read = par_map(&hubs, |hub| {
        std::thread::scope(|scope| {
            let items = scope.spawn(|| my_items(hub));
            // The Completed tab needs only the rows, so this read is a light one.
            let done = scope.spawn(|| find(hub, &my_done(hub, true, ""), With::default(), "list merged pull requests"));
            let open = find(hub, &my_open(hub), with, "list pull requests");
            (wait(items), [open, wait(done)])
        })
    });
    let (mut items, mut pulls) = (HashSet::new(), HashSet::new());
    for (hub, (issues, prs)) in hubs.iter().zip(read) {
        let org = hub.connection.org.to_lowercase();
        match issues {
            Ok(issues) => out.work_items.extend(issues.into_iter().filter(|i| items.insert((org.clone(), i.id)))),
            // The account is not the one for this place, so that it sees nothing is no news.
            Err(error) if is_expected(&error) && !is_chosen(found, hub, false) => {}
            Err(error) => fault(&mut out, hub.connection, &hub.login, Area::Items, &error),
        }
        let mut told = false;
        for part in prs {
            match part {
                Ok(prs) => out.pull_requests.extend(prs.into_iter().map(|p| p.0).filter(|p| pulls.insert((org.clone(), p.id)))),
                Err(error) if is_expected(&error) && !is_chosen(found, hub, true) => {}
                Err(_) if told => {}
                Err(error) => {
                    told = true;
                    fault(&mut out, hub.connection, &hub.login, Area::Code, &error);
                }
            }
        }
    }
    out.errors.dedup();
    out.work_items.sort_by(|a, b| b.changed.cmp(&a.changed));
    out.pull_requests.sort_by(|a, b| b.required.cmp(&a.required).then_with(|| b.created.cmp(&a.created)));
    if let Some(early) = early {
        early(out.clone());
    }
    out
}

/// One read of a place, with the first account that can do it.
fn one<T>(web: &dyn Transport, found: &Import, place: &Project, read: impl Fn(&Hub) -> Result<T, AdoError>) -> Result<T, String> {
    let hubs = readers(web, found, place)?;
    first(&hubs, read).map(|answer| answer.0)
}

impl Connector for GitHub {
    fn provider(&self) -> Provider {
        Provider::GitHub
    }

    fn verify(&self, web: &dyn Transport, asked: &Asked) -> Result<Verdict, Trouble> {
        let project = org_name(asked.org).rsplit('/').next().unwrap_or_default().to_owned();
        let connection = Connection {
            key: asked.org.to_owned(),
            org: asked.org.to_owned(),
            project: project.clone(),
            token: asked.token.clone(),
            account: None,
        };
        let hub = sign_in(client(web, &connection), &connection).map_err(|error| no_sign_in(&error))?;
        let (repo, (work, code)) = std::thread::scope(|scope| {
            let repo = scope.spawn(|| hub.client.get(&hub.at(""), "read repository"));
            let work = scope.spawn(|| hub.client.get(&hub.at("/issues?per_page=1"), "test issues"));
            let code = hub.client.get(&hub.at("/pulls?per_page=1"), "test pull requests");
            (wait(repo), (wait(work), code))
        });
        let mut work = finding(&work, "Issues");
        if repo.as_ref().is_ok_and(|r| r.get("has_issues").and_then(serde_json::Value::as_bool) == Some(false)) {
            work = Finding { reach: Reach::NoAccess, note: "The repository has its issues switched off.".into() };
        }
        let listed = if repo.is_ok() { vec![project.clone()] } else { Vec::new() };
        Ok(Verdict {
            id: hub.login.clone(),
            org: asked.org.to_owned(),
            account: hub.login.clone(),
            display_name: hub.name.clone(),
            listing: finding(&repo, "Metadata"),
            projects: listed,
            access: vec![Access {
                project,
                work,
                code: finding(&code, "Pull requests"),
                build: Finding::untested("The checks of a pull request show when the token has Checks and Commit statuses: read."),
            }],
        })
    }

    fn snapshot(&self, web: &dyn Transport, found: Import, early: Early) -> Snapshot {
        load_snapshot(web, &found, early)
    }

    fn items(&self, web: &dyn Transport, found: &Import, skip: &[String]) -> ItemLists {
        load_items(web, found, skip)
    }

    fn home(&self, web: &dyn Transport, found: Import, ask: &HomeAsk) -> HomeLoad {
        load_home(web, &found, ask)
    }

    fn pulse(&self, web: &dyn Transport, found: Import, ask: &PulseAsk) -> Pulse {
        load_pulse(web, &found, ask)
    }

    fn pr_detail(&self, web: &dyn Transport, found: Import, pr: &PullRequest, limits: Limits) -> Result<PrDetail, String> {
        load_files(web, &found, pr, None, limits)
    }

    fn item_detail(&self, web: &dyn Transport, found: Import, wanted: &ItemRef) -> Result<ItemDetail, String> {
        load_detail(web, &found, wanted)
    }

    fn answer(&self, web: &dyn Transport, found: Import, request: &Request) -> Result<Reply, String> {
        match request {
            Request::Sprints { place, .. } => load_plan(web, &found, place),
            Request::SprintItems { place, sprint, .. } => load_sprint_items(web, &found, place, sprint),
            Request::FilterTasks { places, filter } => load_filtered(web, &found, places, filter),
            Request::Queries { .. } | Request::Run { .. } => Err(self.has_no("saved queries")),
        }
    }

    fn read(&self, web: &dyn Transport, found: Import, read: &Read) -> Result<Data, String> {
        let found = &found;
        match read {
            Read::Any(link) => Ok(Data::Any(load_any(web, found, link))),
            Read::Form(item) => load_form(web, found, item).map(|form| Data::Form(Box::new(form))),
            Read::Kinds(place) => one(web, found, place, |hub| Ok(kinds(hub))).map(Data::Kinds),
            Read::Kind { place, kind: wanted } => one(web, found, place, |hub| Ok(kind(hub, wanted))).map(Data::Kind),
            Read::Areas(_) => Err(self.has_no("areas")),
            Read::Iterations(place) => one(web, found, place, iteration_tree).map(Data::Tree),
            Read::Tags(place) => one(web, found, place, tags).map(Data::Tags),
            Read::People { place, wanted } => one(web, found, place, |hub| people(hub, wanted)).map(Data::People),
            // The pictures are on another host, and the token goes only to the API. An empty file shows initials.
            Read::Avatar { .. } => Ok(Data::File(Vec::new())),
            Read::File { .. } => Err(self.has_no("pictures and files, which are on another host,")),
            Read::Search { place, words } => load_words(web, found, place, words).map(Data::Items),
            Read::Changed { place, since, known } => load_changed(web, found, place, since, known).map(Data::Items),
            Read::Mentions { place, days } => load_mentions(web, found, place, *days).map(Data::Mentions),
            Read::Boards { .. } => Err(self.has_no("boards")),
            Read::Overview(key) => load_overview(web, found, key).map(|overview| Data::Overview(Box::new(overview))),
            Read::Compare { pr, from, to } => {
                load_files(web, found, pr, Some((*from, *to)), Limits::default()).map(|detail| Data::Compare(Box::new(detail)))
            }
            Read::Repos(place) => one(web, found, place, repos).map(Data::Repos),
            Read::Branches { place, wanted, .. } => one(web, found, place, |hub| branches(hub, wanted)).map(Data::Branches),
            Read::Builds(key) => one(web, found, &key.place, |hub| builds(hub, key)).map(Data::Builds),
            Read::Contributors(keys) => Ok(Data::Contributors(contributors(web, found, keys))),
        }
    }

    fn write(&self, web: &dyn Transport, found: &Import, write: &Write, reviewed: SystemTime) -> Result<Receipt, WriteError> {
        if SystemTime::now().duration_since(reviewed).is_ok_and(|age| age > REVIEW_LIFETIME) {
            return Err(WriteError::Expired);
        }
        let no = |what: &str| Err(WriteError::Setup(self.has_no(what)));
        match write {
            Write::Update(patch) => item_writes::update(web, found, patch),
            Write::UpdateMany { patches, before } => item_writes::update_many(web, found, patches, before),
            Write::Create { place, items, before } => item_writes::create(web, found, place, items, before),
            Write::Delete { .. } => {
                Err(WriteError::Setup("GitHub has no Recycle Bin, so a deleted issue cannot come back. Close it instead.".into()))
            }
            Write::Restore(_) => no("Recycle Bin"),
            Write::Comment { spot, html } => item_writes::comment(web, found, spot, html),
            Write::EditComment { spot, comment, version, html } => item_writes::edit_comment(web, found, spot, (*comment, *version), html),
            Write::DeleteComment { spot, comment } => item_writes::delete_comment(web, found, spot, *comment),
            Write::UploadFile { .. } | Write::AttachFiles { .. } | Write::UploadPrFile { .. } => {
                Err(WriteError::Setup("GitHub takes files only on its own page, not with a token.".into()))
            }
            Write::Review(review) => pull_writes::review(web, found, review),
            Write::Vote { pr, seen, vote } => pull_writes::vote(web, found, pr, *seen, *vote),
            Write::Thread { pr, thread, status } => pull_writes::thread(web, found, pr, *thread, *status),
            Write::LinkItems { pr, add, remove, before } => pull_writes::link_items(web, found, pr, (add, remove), before),
            Write::CreatePr(new) => pull_writes::create(web, found, new),
            Write::EditPr { pr, edit } => pull_writes::edit(web, found, pr, edit),
            Write::AddReviewer { pr, person, .. } => pull_writes::add_reviewer(web, found, pr, person),
            Write::RemoveReviewer { pr, person } => pull_writes::remove_reviewer(web, found, pr, person),
            Write::Finish { pr, how } => pull_writes::finish(web, found, pr, how),
        }
    }
}
