use std::collections::HashMap;

use xtstack_core::data::read_dispatch::Read;
use xtstack_core::model::PrKey;
use xtstack_core::pull_requests::read_pr::ContributorReply;

use crate::app::{App, Screen};
use crate::data::read_queue_state::Want;
use crate::pull_requests::pr_filter_state::key_for;

impl App {
    pub(crate) fn sync_contributors(&mut self) -> bool {
        let from_home: HashMap<String, (String, u32)> = self
            .dash
            .data
            .iter()
            .flat_map(|d| &d.prs)
            .filter(|w| w.pr.contributors_loaded)
            .map(|w| (key_for(&w.pr), (w.pr.main_contributor.clone(), w.pr.main_contributor_commits)))
            .collect();
        if from_home.is_empty() {
            return false;
        }
        let mut changed = false;
        for pr in self.prs.iter_mut().chain(self.open_pr.iter_mut()) {
            let Some((name, count)) = from_home.get(&key_for(pr)) else { continue };
            if pr.contributors_loaded && pr.main_contributor == *name && pr.main_contributor_commits == *count {
                continue;
            }
            pr.main_contributor.clone_from(name);
            pr.main_contributor_commits = *count;
            pr.contributors_loaded = true;
            changed = true;
        }
        changed
    }

    pub(crate) fn take_contributors(&mut self, results: Vec<ContributorReply>) {
        for (key, result) in results {
            let name = format!("{}/{}/{}", key.place.org, key.repo, key.id);
            match result {
                Ok(found) => {
                    self.contributors_failed.remove(&name);
                    let (contributor, commits) = found.unwrap_or_default();
                    for pr in self.prs.iter_mut().chain(self.open_pr.iter_mut()) {
                        if pr.contributors_loaded || pr.id != key.id || pr.org != key.place.org || pr.repo != key.repo {
                            continue;
                        }
                        pr.main_contributor.clone_from(&contributor);
                        pr.main_contributor_commits = commits;
                        pr.contributors_loaded = true;
                    }
                }
                Err(_) => {
                    self.contributors_failed.insert(name);
                }
            }
        }
        self.keep_pr_filters();
        self.refilter_prs();
        self.need_avatars();
    }

    pub(crate) fn tick_pr_contributors(&mut self) {
        if self.screen != Screen::PrList || (self.dash.data.is_none() && self.dash.error.is_none()) {
            return;
        }
        let searching = !self.pr_search.text.trim().is_empty();
        let keys: Vec<(String, PrKey)> = self
            .prs
            .iter()
            .filter_map(|pr| {
                if pr.contributors_loaded || self.contributors_failed.contains(&key_for(pr)) {
                    return None;
                }
                let in_scope = if searching { self.in_project(&pr.org, &pr.project) } else { self.in_tab(pr, self.tab) };
                (in_scope && self.pr_matches_without_contributor(pr)).then(|| (key_for(pr), pr.key()))
            })
            .take(32)
            .collect();
        if keys.is_empty() {
            return;
        }
        let want = Want::Contributors(keys.iter().map(|(key, _)| key.clone()).collect());
        if self.library.is_reading(&want) {
            return;
        }
        let read = Read::Contributors(keys.into_iter().map(|(_, key)| key).collect());
        self.want(want, read);
    }
}
