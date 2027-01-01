//! Sends each question to the connector of its service, and puts the answers of all services together.
//!
//! The app and the command line call only this module, never a connector.

use std::sync::Mutex;
use std::time::SystemTime;

use crate::accounts::account_desk::Trouble;
use crate::accounts::check_access::Verdict;
use crate::accounts::credentials::Import;
use crate::ado_http::client::Transport;
use crate::ado_http::read_helpers::Limits;
use crate::connectors::azure_devops::AzureDevOps;
use crate::connectors::connector::{Asked, Connector, Early};
use crate::connectors::github::GitHub;
use crate::connectors::gitlab::GitLab;
use crate::connectors::jira::Jira;
use crate::connectors::provider::Provider;
use crate::connectors::{github_text, gitlab_text};
use crate::data::live_pulse::{Pulse, PulseAsk};
use crate::data::read_dispatch::{Data, Read, Reply, Request};
use crate::data::write_dispatch::{Receipt, Row, Write};
use crate::data::write_edits::ItemPatch;
use crate::data::write_errors::{PlanError, WriteError};
use crate::home::read_home::{HomeAsk, HomeLoad};
use crate::html::can_write;
use crate::model::{ItemDetail, ItemRef, ItemSet, PrDetail, Project, PullRequest, Snapshot, WorkItem};
use crate::pull_requests::read_pr::ContributorReply;
use crate::work_items::read_item_lists::ItemLists;
use crate::work_items::search_items::{Link, Matches};

/// The HTML of typed text, for a service that keeps Markdown. `None`: the service keeps something else.
///
/// Text that would come out different is refused, so nobody sends a broken table without knowing it.
pub fn typed_markdown(org: &str, text: &str) -> Result<Option<String>, String> {
    let service = Provider::of(org);
    let html = match service {
        Provider::GitHub => github_text::editable(text),
        Provider::GitLab => {
            let html = gitlab_text::to_html(text, "");
            let kept = can_write(&html) && gitlab_text::to_markdown(&html, "", "", &|_| None).is_ok();
            kept.then_some(html)
        }
        Provider::AzureDevOps | Provider::Jira => return Ok(None),
    };
    html.map(Some).ok_or_else(|| {
        format!(
            "this text holds Markdown that XTStack cannot send unchanged, such as a table or a code block with a language; \
             change it, or write it on the page of {}",
            service.name()
        )
    })
}

pub fn connector(provider: Provider) -> &'static dyn Connector {
    match provider {
        Provider::AzureDevOps => &AzureDevOps,
        Provider::GitHub => &GitHub,
        Provider::GitLab => &GitLab,
        Provider::Jira => &Jira,
    }
}

fn of(org: &str) -> &'static dyn Connector {
    connector(Provider::of(org))
}

fn only(found: &Import, provider: Provider) -> Import {
    Import {
        connections: found.connections.iter().filter(|c| Provider::of(&c.org) == provider).cloned().collect(),
        routes: found.routes.iter().filter(|p| Provider::of(&p.org) == provider).cloned().collect(),
        problems: Vec::new(),
    }
}

/// The services that have a connection, each with its own part. The first one tells the problems of
/// the credential store. Without any connection it is Azure DevOps, which then says what is missing.
fn parts(found: Import) -> Vec<(&'static dyn Connector, Import)> {
    let mut out: Vec<(&'static dyn Connector, Import)> = Provider::ALL
        .into_iter()
        .map(|provider| (connector(provider), only(&found, provider)))
        .filter(|(_, part)| !part.connections.is_empty())
        .collect();
    if out.is_empty() {
        out.push((connector(Provider::AzureDevOps), Import { connections: Vec::new(), ..found.clone() }));
    }
    out[0].1.problems = found.problems;
    out
}

/// Asks all services at the same time.
fn ask_all<T: Send>(parts: Vec<(&'static dyn Connector, Import)>, ask: impl Fn(&dyn Connector, Import) -> T + Sync) -> Vec<T> {
    std::thread::scope(|scope| {
        let ask = &ask;
        let running: Vec<_> = parts.into_iter().map(|(service, part)| scope.spawn(move || ask(service, part))).collect();
        running.into_iter().map(|one| one.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))).collect()
    })
}

pub fn verify(web: &dyn Transport, asked: &Asked) -> Result<Verdict, Trouble> {
    of(asked.org).verify(web, asked)
}

fn join_snapshots(all: impl IntoIterator<Item = Snapshot>) -> Snapshot {
    let mut out = Snapshot::default();
    for part in all {
        for account in part.accounts {
            if !out.accounts.iter().any(|a| a.sign_in_name.eq_ignore_ascii_case(&account.sign_in_name)) {
                out.accounts.push(account);
            }
        }
        out.projects.extend(part.projects);
        out.work_items.extend(part.work_items);
        out.pull_requests.extend(part.pull_requests);
        out.errors.extend(part.errors);
        out.faults.extend(part.faults);
    }
    out.work_items.sort_by(|a, b| b.changed.cmp(&a.changed));
    out.pull_requests.sort_by(|a, b| b.required.cmp(&a.required).then_with(|| b.created.cmp(&a.created)));
    out
}

/// `early` gets the lists of all services at once, so no list becomes shorter for a moment.
pub fn snapshot(web: &dyn Transport, found: Import, early: Early) -> Snapshot {
    let mut parts = parts(found);
    let (first, own) = parts.remove(0);
    if parts.is_empty() {
        return first.snapshot(web, own, early);
    }
    std::thread::scope(|scope| {
        let others = scope.spawn(|| ask_all(parts, |service, part| service.snapshot(web, part, None)));
        let (waiting, ready) = (Mutex::new(Some(others)), Mutex::new(Vec::new()));
        let settle = || {
            if let Some(others) = waiting.lock().unwrap_or_else(|e| e.into_inner()).take() {
                let done = others.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic));
                *ready.lock().unwrap_or_else(|e| e.into_inner()) = done;
            }
            ready.lock().unwrap_or_else(|e| e.into_inner()).clone()
        };
        let both = |lists: Snapshot| {
            if let Some(early) = early {
                early(join_snapshots([lists].into_iter().chain(settle())));
            }
        };
        let own = first.snapshot(web, own, early.map(|_| &both as &dyn Fn(Snapshot)));
        join_snapshots([own].into_iter().chain(settle()))
    })
}

pub fn items(web: &dyn Transport, found: &Import, skip: &[String]) -> ItemLists {
    let mut out = ItemLists::default();
    for part in ask_all(parts(found.clone()), |service, part| service.items(web, &part, skip)) {
        out.items.extend(part.items);
        out.missing.extend(part.missing);
        out.again |= part.again;
    }
    out.items.sort_by(|a, b| b.changed.cmp(&a.changed));
    out
}

pub fn home(web: &dyn Transport, found: Import, ask: &HomeAsk) -> HomeLoad {
    let mut out = HomeLoad::default();
    for part in ask_all(parts(found), |service, part| service.home(web, part, ask)) {
        out.data.me.extend(part.data.me);
        out.data.prs.extend(part.data.prs);
        out.data.items.extend(part.data.items);
        out.data.mentions.extend(part.data.mentions);
        out.data.sprints.extend(part.data.sprints);
        out.data.sources.extend(part.data.sources);
        out.data.problems.extend(part.data.problems);
        out.retry_after = out.retry_after.max(part.retry_after);
    }
    out
}

pub fn pulse(web: &dyn Transport, found: Import, ask: &PulseAsk) -> Pulse {
    let all = ask_all(parts(found), |service, part| service.pulse(web, part, ask));
    let mut out = Pulse { failed: all.iter().all(|part| part.failed), ..Pulse::default() };
    for part in all {
        out.items.extend(part.items);
        if let Some(prs) = part.prs {
            out.prs.get_or_insert_default().extend(prs);
        }
        out.whole.extend(part.whole);
        out.threads.extend(part.threads);
        out.looked.extend(part.looked);
        out.trouble.extend(part.trouble);
    }
    out
}

pub fn pr_detail(web: &dyn Transport, found: Import, pr: &PullRequest, limits: Limits) -> Result<PrDetail, String> {
    let service = of(&pr.org);
    service.pr_detail(web, only(&found, service.provider()), pr, limits)
}

pub fn item_detail(web: &dyn Transport, found: Import, wanted: &ItemRef) -> Result<ItemDetail, String> {
    let service = of(&wanted.org);
    service.item_detail(web, only(&found, service.provider()), wanted)
}

fn join_sets(all: Vec<Result<ItemSet, String>>) -> Result<ItemSet, String> {
    let mut out = ItemSet::default();
    let (mut readers, mut failed, mut good) = (Vec::new(), Vec::new(), false);
    for set in all {
        match set {
            Ok(set) => {
                good = true;
                out.items.extend(set.items);
                out.rows.extend(set.rows);
                out.notes.extend(set.notes);
                readers.extend(Some(set.reader).filter(|r| !r.is_empty() && !readers.contains(r)));
            }
            Err(error) => failed.push(error),
        }
    }
    if !good && !failed.is_empty() {
        return Err(failed.join("; "));
    }
    out.notes.extend(failed);
    out.reader = readers.join(", ");
    Ok(out)
}

pub fn answer(web: &dyn Transport, found: Import, request: &Request) -> Result<Reply, String> {
    let place = match request {
        Request::Sprints { place, .. } | Request::SprintItems { place, .. } | Request::Queries { place } | Request::Run { place, .. } => {
            place
        }
        Request::FilterTasks { places, filter } => {
            let wanted = Provider::ALL.into_iter().filter_map(|provider| {
                let places: Vec<Project> = places.iter().filter(|p| Provider::of(&p.org) == provider).cloned().collect();
                (!places.is_empty()).then(|| Request::FilterTasks { places, filter: filter.clone() })
            });
            let all = crate::ado_http::read_helpers::par_map(&wanted.collect::<Vec<_>>(), |request| {
                let Request::FilterTasks { places, .. } = request else { return Ok(ItemSet::default()) };
                let service = of(&places[0].org);
                match service.answer(web, only(&found, service.provider()), request)? {
                    Reply::Items(set) => Ok(set),
                    _ => Err("the answer has no items".to_owned()),
                }
            });
            return join_sets(all).map(Reply::Items);
        }
    };
    let service = of(&place.org);
    service.answer(web, only(&found, service.provider()), request)
}

/// The place that a read is about. `None`: it is about more than one.
fn org_of(read: &Read) -> Option<&str> {
    Some(match read {
        Read::Any(Link::Item { org, .. } | Link::Pr { org, .. }) | Read::Avatar { org, .. } => org,
        Read::Any(Link::Bare(_)) | Read::Contributors(_) => return None,
        Read::Form(item) => &item.org,
        Read::Kinds(place)
        | Read::Kind { place, .. }
        | Read::Areas(place)
        | Read::Iterations(place)
        | Read::Tags(place)
        | Read::People { place, .. }
        | Read::File { place, .. }
        | Read::Search { place, .. }
        | Read::Changed { place, .. }
        | Read::Mentions { place, .. }
        | Read::Boards { place, .. }
        | Read::Repos(place)
        | Read::Branches { place, .. } => &place.org,
        Read::Overview(key) | Read::Builds(key) => &key.place.org,
        Read::Compare { pr, .. } => &pr.org,
    })
}

pub fn read(web: &dyn Transport, found: Import, read: &Read) -> Result<Data, String> {
    if let Some(org) = org_of(read) {
        let service = of(org);
        return service.read(web, only(&found, service.provider()), read);
    }
    match read {
        Read::Contributors(keys) => {
            let mut out: Vec<ContributorReply> = Vec::new();
            for provider in Provider::ALL {
                let mine: Vec<_> = keys.iter().filter(|k| Provider::of(&k.place.org) == provider).cloned().collect();
                if mine.is_empty() {
                    continue;
                }
                match connector(provider).read(web, only(&found, provider), &Read::Contributors(mine.clone())) {
                    Ok(Data::Contributors(all)) => out.extend(all),
                    Ok(_) => {}
                    Err(error) => out.extend(mine.into_iter().map(|key| (key, Err(error.clone())))),
                }
            }
            Ok(Data::Contributors(out))
        }
        _ => {
            let mut out = Matches::default();
            for part in ask_all(parts(found), |service, part| service.read(web, part, read)) {
                match part {
                    Ok(Data::Any(part)) => {
                        out.items.extend(part.items);
                        out.prs.extend(part.prs);
                        out.notes.extend(part.notes);
                    }
                    Ok(_) => {}
                    Err(error) => out.notes.push(error),
                }
            }
            if !out.items.is_empty() || !out.prs.is_empty() {
                // One service has it. That the others do not is no news.
                out.notes.clear();
            }
            Ok(Data::Any(out))
        }
    }
}

pub fn write(web: &dyn Transport, found: &Import, write: &Write, reviewed: SystemTime) -> Result<Receipt, WriteError> {
    let mut services: Vec<Provider> = write.places().iter().map(|p| Provider::of(&p.org)).collect();
    if let Write::LinkItems { pr, .. } = write {
        services.push(Provider::of(&pr.place.org));
    }
    services.sort();
    services.dedup();
    match (services.as_slice(), write) {
        ([one], _) => connector(*one).write(web, &only(found, *one), write, reviewed),
        ([_, _, ..], Write::UpdateMany { patches, before }) => update_many(web, found, &services, patches, before, reviewed),
        ([], _) => Err(PlanError::NoChanges.into()),
        _ => Err(WriteError::Setup("this change is about more than one service. Do it for each service.".into())),
    }
}

/// Each service writes its own items. The rows come back in the order of the patches.
fn update_many(
    web: &dyn Transport,
    found: &Import,
    services: &[Provider],
    patches: &[ItemPatch],
    before: &[Row<WorkItem>],
    reviewed: SystemTime,
) -> Result<Receipt, WriteError> {
    if !before.is_empty() && before.len() != patches.len() {
        return Err(PlanError::Rows.into());
    }
    let mut rows: Vec<Row<WorkItem>> = (0..patches.len()).map(|at| before.get(at).cloned().unwrap_or(Row::NotSent)).collect();
    for provider in services {
        let at: Vec<usize> = (0..patches.len()).filter(|&i| Provider::of(&patches[i].place.org) == *provider).collect();
        let part = Write::UpdateMany {
            patches: at.iter().map(|&i| patches[i].clone()).collect(),
            before: if before.is_empty() { Vec::new() } else { at.iter().map(|&i| before[i].clone()).collect() },
        };
        match connector(*provider).write(web, &only(found, *provider), &part, reviewed) {
            Ok(Receipt::Items(done)) => at.iter().zip(done).for_each(|(&i, row)| rows[i] = row),
            Ok(_) => {}
            // Another service may have written already, so the whole batch cannot fail.
            Err(error) => at.iter().for_each(|&i| {
                if rows[i].done().is_none() {
                    rows[i] = if error.unsure() { Row::Unsure(error.clone()) } else { Row::Failed(error.clone()) };
                }
            }),
        }
    }
    Ok(Receipt::Items(rows))
}
