//! The connector of GitLab. The parts are in the `gitlab_*.rs` files.

use std::time::SystemTime;

use crate::accounts::account_desk::Trouble;
use crate::accounts::check_access::Verdict;
use crate::accounts::credentials::Import;
use crate::ado_http::client::{AdoError, Transport};
use crate::ado_http::read_helpers::{Limits, par_map};
use crate::connectors::connector::{Asked, Connector, Early};
use crate::connectors::gitlab_client::{self, Desk, first, pen};
use crate::connectors::provider::Provider;
use crate::connectors::{
    gitlab_changes, gitlab_home, gitlab_issues, gitlab_lists, gitlab_merge_requests as merge_requests, gitlab_pickers as pickers,
    gitlab_pulse, gitlab_review, gitlab_write_issues as issues, gitlab_write_merge_requests as merges,
};
use crate::data::live_pulse::{Pulse, PulseAsk};
use crate::data::read_dispatch::{Data, Read, Reply, Request};
use crate::data::write_dispatch::{REVIEW_LIFETIME, Receipt, Write};
use crate::data::write_errors::WriteError;
use crate::home::read_home::{HomeAsk, HomeLoad};
use crate::model::{ItemDetail, ItemRef, PrDetail, Project, PullRequest, Snapshot};
use crate::work_items::read_item_lists::ItemLists;

pub struct GitLab;

/// Says it when another account than the one of the row had to read.
fn reader_note(desk: &Desk, account: &str) -> Option<String> {
    let name = &desk.me.username;
    (!name.eq_ignore_ascii_case(account)).then(|| format!("read with {name}; {account} could not read it"))
}

fn place_of(item: &ItemRef) -> Project {
    Project { org: item.org.clone(), project: item.project.clone(), account: item.account.clone() }
}

fn detail(web: &dyn Transport, found: &Import, pr: &PullRequest, range: Option<(u32, u32)>, limits: Limits) -> Result<PrDetail, String> {
    let (mut detail, desk) = first(web, found, &pr.key().place, true, |desk| gitlab_changes::pr_detail(desk, pr, range, limits))?;
    detail.errors.extend(reader_note(&desk, &pr.account));
    Ok(detail)
}

impl Connector for GitLab {
    fn provider(&self) -> Provider {
        Provider::GitLab
    }

    fn verify(&self, web: &dyn Transport, asked: &Asked) -> Result<Verdict, Trouble> {
        gitlab_client::verify(web, asked)
    }

    fn snapshot(&self, web: &dyn Transport, found: Import, early: Early) -> Snapshot {
        gitlab_lists::snapshot(web, &found, early)
    }

    fn items(&self, web: &dyn Transport, found: &Import, skip: &[String]) -> ItemLists {
        gitlab_lists::items(web, found, skip)
    }

    fn home(&self, web: &dyn Transport, found: Import, ask: &HomeAsk) -> HomeLoad {
        gitlab_home::home(web, &found, ask)
    }

    fn pulse(&self, web: &dyn Transport, found: Import, ask: &PulseAsk) -> Pulse {
        gitlab_pulse::pulse(web, &found, ask)
    }

    fn pr_detail(&self, web: &dyn Transport, found: Import, pr: &PullRequest, limits: Limits) -> Result<PrDetail, String> {
        detail(web, &found, pr, None, limits)
    }

    fn item_detail(&self, web: &dyn Transport, found: Import, wanted: &ItemRef) -> Result<ItemDetail, String> {
        let place = place_of(wanted);
        let (mut detail, desk) = first(web, &found, &place, false, |desk| gitlab_issues::item_detail(desk, wanted.id))?;
        detail.errors.extend(reader_note(&desk, &wanted.account));
        Ok(detail)
    }

    fn answer(&self, web: &dyn Transport, found: Import, request: &Request) -> Result<Reply, String> {
        match request {
            Request::Sprints { place, .. } => first(web, &found, place, false, pickers::sprint_plan).map(|r| Reply::Sprints(r.0)),
            Request::SprintItems { place, sprint, .. } => {
                first(web, &found, place, false, |desk| pickers::sprint_items(desk, sprint)).map(|r| Reply::Items(r.0))
            }
            Request::FilterTasks { places, filter } => pickers::filter_tasks(web, &found, places, filter).map(Reply::Items),
            Request::Queries { .. } | Request::Run { .. } => Err(self.has_no("queries")),
        }
    }

    fn read(&self, web: &dyn Transport, found: Import, read: &Read) -> Result<Data, String> {
        let found = &found;
        match read {
            Read::Any(link) => Ok(Data::Any(pickers::any(web, found, link))),
            Read::Form(item) => {
                let (mut form, desk) = first(web, found, &place_of(item), false, |desk| gitlab_issues::item_form(desk, item))?;
                form.notes.extend(reader_note(&desk, &item.account));
                Ok(Data::Form(Box::new(form)))
            }
            Read::Kinds(_) => Ok(Data::Kinds(pickers::kinds())),
            Read::Kind { kind, .. } => {
                let one = pickers::kinds().into_iter().find(|k| k.name.eq_ignore_ascii_case(kind));
                one.map(Data::Kind).ok_or_else(|| self.has_no(&format!("issue type {kind}")))
            }
            Read::Areas(_) => Err(self.has_no("areas")),
            Read::Boards { .. } => Err(self.has_no("boards")),
            Read::Iterations(place) => first(web, found, place, false, pickers::milestone_tree).map(|r| Data::Tree(r.0)),
            Read::Tags(place) => first(web, found, place, false, pickers::labels).map(|r| Data::Tags(r.0)),
            Read::People { place, wanted } => {
                first(web, found, place, false, |desk| pickers::people(desk, wanted)).map(|r| Data::People(r.0))
            }
            Read::Avatar { org, wanted } => {
                let place = Project { org: org.clone(), ..Default::default() };
                first(web, found, &place, false, |desk| pickers::avatar(web, desk, wanted)).map(|r| Data::File(r.0))
            }
            Read::File { place, url, max_bytes } => {
                first(web, found, place, false, |desk| pickers::file(desk, url, *max_bytes)).map(|r| Data::File(r.0))
            }
            Read::Search { words, .. } if words.trim().is_empty() => Err("Enter a word to search for.".into()),
            Read::Search { place, words } => first(web, found, place, false, |desk| pickers::search(desk, words)).map(|r| Data::Items(r.0)),
            Read::Changed { place, since, known } => {
                first(web, found, place, false, |desk| pickers::changed(desk, since, known)).map(|r| Data::Items(r.0))
            }
            Read::Mentions { place, days } => {
                first(web, found, place, false, |desk| pickers::mentions_of_days(desk, *days)).map(|r| Data::Mentions(r.0))
            }
            Read::Overview(key) => {
                let (mut overview, desk) = first(web, found, &key.place, true, |desk| merge_requests::overview(desk, key))?;
                overview.notes.extend(reader_note(&desk, &key.place.account));
                Ok(Data::Overview(Box::new(overview)))
            }
            Read::Compare { from, to, .. } if from >= to => Err("Choose an older iteration on the left.".into()),
            Read::Compare { pr, from, to } => {
                detail(web, found, pr, Some((*from, *to)), Limits::default()).map(|d| Data::Compare(Box::new(d)))
            }
            Read::Repos(place) => first(web, found, place, true, merge_requests::repo).map(|r| Data::Repos(vec![r.0])),
            Read::Branches { place, wanted, .. } => {
                first(web, found, place, true, |desk| merge_requests::branches(desk, wanted)).map(|r| Data::Branches(r.0))
            }
            Read::Builds(key) => {
                first(web, found, &key.place, true, |desk| merge_requests::builds(desk, key.id)).map(|r| Data::Builds(r.0))
            }
            Read::Contributors(keys) => {
                let read = |desk: &Desk, id: u32| -> Result<Option<(String, u32)>, AdoError> { merge_requests::contributor(desk, id) };
                let all = par_map(keys, |key| first(web, found, &key.place, true, |desk| read(desk, key.id)).map(|r| r.0));
                Ok(Data::Contributors(keys.iter().cloned().zip(all).collect()))
            }
        }
    }

    fn write(&self, web: &dyn Transport, found: &Import, write: &Write, reviewed: SystemTime) -> Result<Receipt, WriteError> {
        if SystemTime::now().duration_since(reviewed).is_ok_and(|age| age > REVIEW_LIFETIME) {
            return Err(WriteError::Expired);
        }
        let item = |place| pen(web, found, place, false);
        let code = |place| pen(web, found, place, true);
        match write {
            Write::Update(patch) => issues::update(&item(&patch.place)?, patch),
            Write::UpdateMany { patches, before } => issues::update_many(web, found, patches, before),
            Write::Create { place, items, before } => issues::create(&item(place)?, items, before),
            // The app promises that a deleted item can be restored. GitLab deletes for good.
            Write::Delete { .. } | Write::Restore(_) => Err(WriteError::Setup(format!(
                "{} A deleted issue cannot come back, so delete it only on the page of GitLab.",
                self.has_no("recycle bin")
            ))),
            Write::Comment { spot, html } => issues::comment(&item(&spot.place)?, spot, html),
            Write::EditComment { spot, comment, version, html } => {
                issues::edit_comment(&item(&spot.place)?, spot, *comment, *version, html)
            }
            Write::DeleteComment { spot, comment } => issues::delete_comment(&item(&spot.place)?, spot, *comment),
            Write::UploadFile { place, file } => issues::upload(&item(place)?, file).map(Receipt::File),
            Write::AttachFiles { spot, rev, files } => issues::attach(&item(&spot.place)?, spot, *rev, files),
            Write::Review(review) => gitlab_review::review(web, &code(&review.pr.place)?, review),
            Write::Vote { pr, seen, vote } => gitlab_review::vote(web, &code(&pr.place)?, pr, *seen, *vote),
            Write::Thread { pr, thread, status } => gitlab_review::thread(&code(&pr.place)?, pr, *thread, *status),
            Write::UploadPrFile { pr, file } => issues::upload(&code(&pr.place)?, file).map(Receipt::File),
            Write::LinkItems { pr, add, remove, before } => merges::link_items(&code(&pr.place)?, pr, add, remove, before),
            Write::CreatePr(new) => merges::create(&code(&new.place)?, new),
            Write::EditPr { pr, edit } => merges::edit(&code(&pr.place)?, pr, edit),
            Write::AddReviewer { pr, person, required } => merges::add_reviewer(&code(&pr.place)?, pr, person, *required),
            Write::RemoveReviewer { pr, person } => merges::remove_reviewer(&code(&pr.place)?, pr, person),
            Write::Finish { pr, how } => merges::finish(&code(&pr.place)?, pr, how),
        }
    }
}
