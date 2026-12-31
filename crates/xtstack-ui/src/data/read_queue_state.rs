use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use rune::Tx;
use xtstack_core::data::read_dispatch::{Data, Read};
use xtstack_core::model::{Branch, ItemForm, KindInfo, Person, Project, Repo};
use xtstack_core::work_items::search_items::Link;

use crate::app::{App, Mode, Screen, key_of};
use crate::demo;
use crate::demo::demo_reads;

pub type Reader = Arc<dyn Fn(u32, Read) + Send + Sync>;
type At = (String, String);

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Want {
    Kinds(At),
    Rules(At, String),
    Form(String),
    Areas(At),
    Sprints(At),
    Tags(At),
    People(At, String),
    Avatar { org: String, query: String, name: String },
    Overview(String),
    Compare(String, u32, u32),
    Builds(String),
    Contributors(Vec<String>),
    Repos(At),
    Branches(At, String, String),
    Open(String),
    Agent(String),
    Queue(String),
    Search(String),
    File(String),
    Save(String, std::path::PathBuf),
}

#[derive(Default)]
pub struct Library {
    pub reader: Option<Reader>,
    asked: HashMap<u32, Want>,
    pub failed: HashMap<Want, String>,
    pub kinds: HashMap<At, Vec<KindInfo>>,
    pub rules: HashMap<(At, String), KindInfo>,
    pub areas: HashMap<At, Vec<String>>,
    pub sprints: HashMap<At, Vec<String>>,
    pub tags: HashMap<At, Vec<String>>,
    pub people: BTreeMap<String, Person>,
    pub found: HashMap<(At, String), Vec<Person>>,
    pub repos: HashMap<At, Vec<Repo>>,
    pub branches: HashMap<(At, String, String), Vec<Branch>>,
}

pub fn at(org: &str, project: &str) -> At {
    (org.to_lowercase(), project.to_lowercase())
}

impl Library {
    pub fn is_reading(&self, want: &Want) -> bool {
        self.asked.values().any(|w| w == want)
    }

    fn holds(&self, want: &Want) -> bool {
        match want {
            Want::Kinds(at) => self.kinds.contains_key(at),
            Want::Rules(at, kind) => self.rules.contains_key(&(at.clone(), kind.clone())),
            Want::Areas(at) => self.areas.contains_key(at),
            Want::Sprints(at) => self.sprints.contains_key(at),
            Want::Tags(at) => self.tags.contains_key(at),
            Want::People(at, words) => self.found.contains_key(&(at.clone(), words.clone())),
            Want::Repos(at) => self.repos.contains_key(at),
            Want::Branches(at, repo, words) => self.branches.contains_key(&(at.clone(), repo.clone(), words.clone())),
            Want::File(_)
            | Want::Save(..)
            | Want::Open(_)
            | Want::Agent(_)
            | Want::Queue(_)
            | Want::Search(_)
            | Want::Form(_)
            | Want::Overview(_)
            | Want::Compare(..)
            | Want::Builds(_)
            | Want::Contributors(_)
            | Want::Avatar { .. } => false,
        }
    }

    pub fn learn(&mut self, people: impl IntoIterator<Item = Person>) {
        for person in people.into_iter().filter(|p| !p.unique.is_empty() && !p.name.is_empty()) {
            self.people.entry(person.unique.to_lowercase()).or_insert(person);
        }
    }
}

impl App {
    pub(crate) fn want(&mut self, want: Want, read: Read) {
        if self.library.holds(&want) || self.library.is_reading(&want) {
            return;
        }
        self.library.failed.remove(&want);
        match (self.library.reader.clone(), self.mode) {
            (Some(reader), _) => {
                self.ticket += 1;
                self.library.asked.insert(self.ticket, want);
                reader(self.ticket, read);
            }
            (None, Mode::Demo) => {
                let data = demo_reads::read(self, &read);
                self.take_data(want, data);
            }
            (None, Mode::Live) => self.take_data(want, Err("No loader for this data.".into())),
        }
    }

    pub fn receive_read(&mut self, ticket: u32, result: Result<Data, String>, tx: &mut Tx) {
        if let Some(want) = self.library.asked.remove(&ticket) {
            self.take_data(want, result);
            self.settle_palette(tx);
            self.refocus(tx);
        }
    }

    pub fn refocus(&mut self, tx: &mut Tx) {
        if std::mem::take(&mut self.focus_due) {
            self.focus_screen(tx);
        }
    }

    fn take_data(&mut self, want: Want, result: Result<Data, String>) {
        let data = match result {
            Ok(data) => data,
            Err(error) => {
                match &want {
                    Want::Overview(key) => self.take_overview(key, Err(error)),
                    Want::Compare(key, ..) => self.receive_detail(key, Err(error)),
                    Want::Open(typed) | Want::Search(typed) => self.found_any(typed, Err(error)),
                    Want::Agent(typed) => self.agent_found(typed, Err(error)),
                    Want::Contributors(keys) => {
                        for key in keys {
                            self.contributors_failed.insert(key.clone());
                        }
                    }
                    Want::Save(..) => self.notice = Some(format!("The file was not read: {error}")),
                    _ => {
                        self.library.failed.insert(want, error);
                    }
                }
                return;
            }
        };
        match (want, data) {
            (Want::Kinds(at), Data::Kinds(kinds)) => {
                self.library.kinds.insert(at, kinds);
            }
            (Want::Rules(at, kind), Data::Kind(info)) => {
                self.library.rules.insert((at, kind), info);
            }
            (Want::Areas(at), Data::Tree(tree)) => {
                self.library.areas.insert(at, tree.paths());
            }
            (Want::Sprints(at), Data::Tree(tree)) => {
                self.library.sprints.insert(at, tree.paths());
            }
            (Want::Tags(at), Data::Tags(tags)) => {
                self.library.tags.insert(at, tags);
            }
            (Want::People(at, words), Data::People(people)) => {
                self.library.learn(people.iter().cloned());
                self.library.found.insert((at, words), people);
            }
            (Want::Form(key), Data::Form(form)) => self.take_form(&key, *form),
            (Want::Overview(key), Data::Overview(overview)) => self.take_overview(&key, Ok(*overview)),
            (Want::Compare(key, ..), Data::Compare(detail)) => self.receive_detail(&key, Ok(*detail)),
            (Want::Builds(key), Data::Builds(builds)) => {
                if self.open_key() == Some(key) {
                    self.pulls.builds = builds;
                }
            }
            (Want::Contributors(_), Data::Contributors(results)) => self.take_contributors(results),
            (Want::Save(_, path), Data::File(bytes)) => self.write_file(&path, &bytes),
            (Want::File(url), Data::File(bytes)) => self.keep_picture(url, bytes),
            (Want::Avatar { name, .. }, Data::File(bytes)) => self.keep_avatar(&name, bytes),
            (Want::Open(typed), Data::Any(found)) => self.found_any(&typed, Ok(found)),
            (Want::Agent(typed), Data::Any(found)) => self.agent_found(&typed, Ok(found)),
            (Want::Queue(name), Data::Any(found)) => self.take_queued(name, found),
            (Want::Search(typed), Data::Items(set)) => self.found_words(&typed, Ok(set)),
            (Want::Repos(at), Data::Repos(repos)) => {
                self.library.repos.insert(at, repos);
            }
            (Want::Branches(at, repo, words), Data::Branches(branches)) => {
                self.library.branches.insert((at, repo, words), branches);
            }
            _ => {}
        }
    }

    fn take_form(&mut self, key: &str, form: ItemForm) {
        self.library.learn(form.assignee.iter().cloned().chain(form.comments.iter().map(|c| c.author.clone())));
        self.adopt(form.item.clone());
        if self.selected.as_deref() == Some(key)
            && let Some(draft) = &mut self.draft
        {
            draft.take_form(&form);
        }
        self.forms.insert(key.to_owned(), form);
        self.need_pictures(key);
        self.need_avatars();
    }

    pub fn need_kinds(&mut self, org: &str, project: &str, account: &str) {
        let place = Project { org: org.into(), project: project.into(), account: account.into() };
        self.want(Want::Kinds(at(org, project)), Read::Kinds(place));
    }

    pub fn need_item_choices(&mut self, index: usize) {
        let item = &self.items[index];
        let (org, project, kind, account) = (item.org.clone(), item.project.clone(), item.kind.clone(), item.account.clone());
        let place = Project { org, project, account };
        self.want(Want::Kinds(at(&place.org, &place.project)), Read::Kinds(place.clone()));
        if !kind.is_empty() {
            self.need_rules(place, kind);
        }
    }

    pub(crate) fn need_rules(&mut self, place: Project, kind: String) {
        self.want(Want::Rules(at(&place.org, &place.project), kind.clone()), Read::Kind { place, kind });
    }

    pub(crate) fn need_queued(&mut self, name: String, link: Link) {
        let want = Want::Queue(name);
        if !self.library.failed.contains_key(&want) {
            self.want(want, Read::Any(link));
        }
    }

    pub fn is_reading_queue(&self) -> bool {
        self.library.asked.values().any(|w| matches!(w, Want::Queue(_)))
    }

    fn take_queued(&mut self, name: String, found: xtstack_core::work_items::search_items::Matches) {
        if found.prs.is_empty() {
            let why = found.notes.into_iter().next().unwrap_or_else(|| "It was not found.".into());
            self.library.failed.insert(Want::Queue(name), why);
        }
        for pr in found.prs {
            self.adopt_pr(pr);
        }
        self.refilter_prs();
    }

    pub fn need_form(&mut self, index: usize) {
        let key = self.item_key(index);
        if !self.forms.contains_key(&key) {
            let wanted = self.items[index].reference();
            self.want(Want::Form(key), Read::Form(wanted));
        }
    }

    pub fn need_areas(&mut self, place: &Project) {
        self.want(Want::Areas(at(&place.org, &place.project)), Read::Areas(place.clone()));
    }

    pub fn need_sprints(&mut self, place: &Project) {
        self.want(Want::Sprints(at(&place.org, &place.project)), Read::Iterations(place.clone()));
    }

    pub fn need_tags(&mut self, place: &Project) {
        self.want(Want::Tags(at(&place.org, &place.project)), Read::Tags(place.clone()));
    }

    pub fn need_people(&mut self, place: &Project, words: &str) {
        let words = words.trim().to_lowercase();
        self.want(Want::People(at(&place.org, &place.project), words.clone()), Read::People { place: place.clone(), wanted: words });
    }

    pub fn need_avatar(&mut self, org: &str, name: &str, query: &str) {
        if self.mode != Mode::Live || self.library.reader.is_none() {
            return;
        }
        let name = name.trim();
        let query = query.trim();
        if org.trim().is_empty() || name.is_empty() || query.is_empty() {
            return;
        }
        let key = self.avatar_key(name);
        if self.avatar(name).is_some() || self.avatar_asked(&key) {
            return;
        }
        self.mark_avatar_asked(key);
        self.want(
            Want::Avatar { org: org.to_lowercase(), query: query.to_lowercase(), name: name.to_owned() },
            Read::Avatar { org: org.to_owned(), wanted: query.to_owned() },
        );
    }

    pub fn need_avatars(&mut self) {
        if self.mode != Mode::Live || self.library.reader.is_none() {
            return;
        }
        let mut names: Vec<(String, String, String)> = Vec::new();
        let mut add = |org: &str, name: &str, query: &str| {
            let name = name.trim();
            let query = query.trim();
            if org.trim().is_empty() || name.is_empty() || matches!(name.to_lowercase().as_str(), "nobody" | "unassigned") {
                return;
            }
            if !names.iter().any(|(o, n, _)| o.eq_ignore_ascii_case(org) && n.eq_ignore_ascii_case(name)) {
                names.push((org.to_owned(), name.to_owned(), if query.is_empty() { name.to_owned() } else { query.to_owned() }));
            }
        };
        for item in &self.items[..self.listed.min(self.items.len())] {
            add(&item.org, &item.assigned_to, &item.assigned_to);
        }
        for (key, detail) in &self.details {
            let org = key.rsplit_once('/').map_or("", |(org, _)| org);
            add(org, &detail.item.assigned_to, &detail.item.assigned_to);
            for comment in &detail.comments {
                add(org, &comment.author, &comment.author);
            }
            for entry in &detail.history {
                add(org, &entry.author, &entry.author);
            }
        }
        for (key, form) in &self.forms {
            let org = key.rsplit_once('/').map_or("", |(org, _)| org);
            if let Some(person) = &form.assignee {
                add(org, &person.name, if person.unique.is_empty() { &person.name } else { &person.unique });
            }
            for comment in &form.comments {
                add(
                    org,
                    &comment.author.name,
                    if comment.author.unique.is_empty() { &comment.author.name } else { &comment.author.unique },
                );
            }
        }
        if let Some(data) = &self.dash.data {
            for me in &data.me {
                add(&me.org, &me.account, &me.account);
            }
            for watch in &data.prs {
                add(&watch.pr.org, &watch.pr.author, &watch.pr.author);
                for reviewer in &watch.reviewers {
                    add(
                        &watch.pr.org,
                        &reviewer.person.name,
                        if reviewer.person.unique.is_empty() { &reviewer.person.name } else { &reviewer.person.unique },
                    );
                }
                for thread in watch.threads.iter().flatten() {
                    for comment in &thread.comments {
                        add(
                            &watch.pr.org,
                            &comment.author.name,
                            if comment.author.unique.is_empty() { &comment.author.name } else { &comment.author.unique },
                        );
                    }
                }
            }
            for watch in &data.items {
                add(&watch.item.org, &watch.item.assigned_to, &watch.item.assigned_to);
            }
            for sprint in &data.sprints {
                for item in &self.items {
                    if item.org.eq_ignore_ascii_case(&sprint.place.org) && item.project.eq_ignore_ascii_case(&sprint.place.project) {
                        add(&item.org, &item.assigned_to, &item.assigned_to);
                    }
                }
            }
        }
        if matches!(self.screen, Screen::PrList | Screen::PrReview) {
            for pr in self.prs.iter().chain(self.open_pr.iter()) {
                add(&pr.org, &pr.author, &pr.author);
                if pr.contributors_loaded {
                    add(&pr.org, &pr.main_contributor, &pr.main_contributor);
                }
            }
        }
        if let Some(pr) = &self.open_pr {
            add(&pr.org, &pr.author, &pr.author);
            if pr.contributors_loaded {
                add(&pr.org, &pr.main_contributor, &pr.main_contributor);
            }
        }
        if let Some(overview) = &self.pulls.overview {
            add(
                &overview.pr.org,
                &overview.creator.name,
                if overview.creator.unique.is_empty() { &overview.creator.name } else { &overview.creator.unique },
            );
            for reviewer in &overview.reviewers {
                add(
                    &overview.pr.org,
                    &reviewer.person.name,
                    if reviewer.person.unique.is_empty() { &reviewer.person.name } else { &reviewer.person.unique },
                );
            }
            for push in &overview.iterations {
                add(
                    &overview.pr.org,
                    &push.author.name,
                    if push.author.unique.is_empty() { &push.author.name } else { &push.author.unique },
                );
            }
            for commit in &overview.commits {
                add(&overview.pr.org, &commit.author, &commit.email);
            }
        }
        if let Some(pr) = &self.open_pr {
            for thread in &self.threads {
                for comment in &thread.comments {
                    add(&pr.org, &comment.author, &comment.author);
                }
            }
        }
        for holder in &self.keyring.book.holders {
            add(&holder.org, &holder.account, &holder.account);
        }
        for (org, name, query) in names {
            self.need_avatar(&org, &name, &query);
        }
    }

    pub fn kind_info(&self, org: &str, project: &str, kind: &str) -> Option<&KindInfo> {
        self.library.kinds.get(&at(org, project))?.iter().find(|k| k.name.eq_ignore_ascii_case(kind))
    }

    pub fn kind_rules(&self, org: &str, project: &str, kind: &str) -> Option<&KindInfo> {
        self.library.rules.get(&(at(org, project), kind.to_owned()))
    }

    pub fn next_states(&self, index: usize) -> Vec<String> {
        let item = &self.items[index];
        let mut out = vec![item.state.clone()];
        if let Some(info) = self.kind_info(&item.org, &item.project, &item.kind) {
            out.extend(info.next_states(&item.state).iter().filter(|s| **s != item.state).cloned());
        } else if self.mode == Mode::Demo {
            out.extend(demo::next_states(&item.kind, &item.state).iter().filter(|s| **s != item.state).map(|s| (*s).to_owned()));
        }
        out
    }

    pub fn knows_states(&self, index: usize) -> bool {
        let item = &self.items[index];
        self.mode == Mode::Demo || self.kind_info(&item.org, &item.project, &item.kind).is_some()
    }

    pub fn states_problem(&self, index: usize) -> Option<&String> {
        let item = &self.items[index];
        self.library.failed.get(&Want::Kinds(at(&item.org, &item.project)))
    }

    pub fn known_people(&self) -> Vec<Person> {
        let mut out: Vec<Person> = self.library.people.values().cloned().collect();
        let mut names: HashSet<String> = out.iter().map(|p| p.name.to_lowercase()).collect();
        for item in &self.items {
            if !item.assigned_to.is_empty() && names.insert(item.assigned_to.to_lowercase()) {
                out.push(Person { id: String::new(), name: item.assigned_to.clone(), unique: String::new() });
            }
        }
        out.sort_by_key(|p| p.name.to_lowercase());
        out
    }

    pub fn seek_people(&mut self, place: &Project, words: &str) {
        if words.trim().chars().count() >= 2 {
            self.need_people(place, words);
        }
    }

    pub fn match_people(&self, place: &Project, words: &str) -> Vec<Person> {
        let words = words.trim().to_lowercase();
        let found = self.library.found.get(&(at(&place.org, &place.project), words.clone())).into_iter().flatten().cloned();
        let hit = |p: &Person| words.is_empty() || p.name.to_lowercase().contains(&words) || p.unique.to_lowercase().contains(&words);
        let mut out: Vec<Person> = Vec::new();
        for person in found.chain(self.library.people.values().filter(|p| hit(p)).cloned()) {
            if !out.iter().any(|p| p.unique.eq_ignore_ascii_case(&person.unique)) {
                out.push(person);
            }
        }
        out
    }

    pub fn people_note(&self, place: &Project, words: &str) -> String {
        let want = Want::People(at(&place.org, &place.project), words.trim().to_lowercase());
        if self.library.is_reading(&want) {
            "Looking for people.".into()
        } else if self.library.failed.contains_key(&want) {
            "The people search is not allowed for this account. Type a full sign-in name, or choose a person that the app has seen.".into()
        } else {
            "Nobody matches.".into()
        }
    }

    pub fn open_reference(&mut self, target: &xtstack_core::model::ItemRef, tx: &mut Tx) {
        let key = key_of(&target.org, target.id);
        if self.index_of(&key).is_none() {
            self.adopt(crate::work_items::item_open_state::stub(target));
        }
        self.open_item_key(&key);
        self.focus_screen(tx);
    }

    pub fn form_of(&self, index: usize) -> Option<&ItemForm> {
        let item = &self.items[index];
        self.forms.get(&key_of(&item.org, item.id))
    }
}
