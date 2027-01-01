use std::collections::{BTreeSet, HashSet};

use rune::{Key, KeyEvent, TextEdit, Tx};
use xtstack_core::model::{ChangedFile, PrDetail, PullRequest, Vote};
use xtstack_core::work_items::search_items::Link;
use xtstack_kit::base::FileTree;
use xtstack_kit::base::diff::{DiffMode, DiffState, FileDiff, LineRange};

use crate::app::{App, Mode, Screen};
use crate::demo;
use crate::pull_requests::pr_filter_state::{Wanted, is_open, key_for};
use crate::pull_requests::pr_page_state::{PrPage, Pulls};
use crate::shell::split_panes_state::Pane;

pub const COMPOSE_KEY: &str = "compose-body";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Pr,
    Lines(LineRange),
    Reply(u32),
}

pub struct Compose {
    pub target: Target,
    pub body: TextEdit,
    pub editing: Option<DraftComment>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DraftComment {
    pub id: u32,
    pub target: Target,
    pub path: String,
    pub line: Option<u32>,
    pub body: String,
    pub quote: String,
    pub lost: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Submit {
    Confirm,
    NewPush(Vec<usize>),
    Behind { seen: u32, latest: u32 },
}

#[derive(Clone, Copy, Debug)]
pub struct FileMark {
    pub index: usize,
    pub added: usize,
    pub removed: usize,
}

#[derive(Default)]
pub struct ParkedReview {
    pub drafts: Vec<DraftComment>,
    pub compose: Option<Compose>,
    pub compose_path: Option<String>,
    pub vote: Option<Vote>,
    pub read: BTreeSet<String>,
    pub pushed: BTreeSet<String>,
    /// The title and the description that the user writes.
    pub words: Option<(TextEdit, TextEdit)>,
}

impl ParkedReview {
    fn unsent(&self) -> usize {
        self.drafts.len() + usize::from(self.compose.is_some()) + usize::from(self.vote.is_some()) + usize::from(self.words.is_some())
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.unsent() == 0 && self.read.is_empty()
    }
}

fn file_diff(file: &ChangedFile) -> FileDiff {
    let path = file.path.trim_start_matches('/').to_owned();
    match (file.old_text.is_empty(), file.new_text.is_empty()) {
        (true, false) => FileDiff::between(None, Some(path), "", &file.new_text),
        (false, true) => FileDiff::between(Some(path), None, &file.old_text, ""),
        _ => FileDiff::from_texts(path, &file.old_text, &file.new_text),
    }
}

impl App {
    pub fn pr_news(&self, pr: &PullRequest) -> Option<&'static str> {
        self.dash.news.get(&key_for(pr)).copied()
    }

    pub fn check_state(&self, pr: &PullRequest) -> Option<&'static str> {
        self.dash.checks.get(&key_for(pr)).copied()
    }

    pub(crate) fn relook_prs(&mut self) {
        let contributors = self.sync_contributors();
        let watched = || self.dash.data.iter().flat_map(|d| &d.prs);
        let news = watched().filter_map(|w| Some((key_for(&w.pr), w.follow_up()?))).collect();
        let checks = watched().filter_map(|w| Some((key_for(&w.pr), w.check_state()?))).collect();
        let holds = watched().filter(|w| w.mine).map(|w| key_for(&w.pr)).collect();
        self.dash.checks = checks;
        if contributors || (&self.dash.news, &self.dash.holds) != (&news, &holds) {
            (self.dash.news, self.dash.holds) = (news, holds);
            self.refilter_prs();
        }
    }

    pub fn seek_prs(&mut self) {
        self.refilter_prs();
        let typed = self.pr_search.text.clone();
        let words = typed.split([' ', ',', ';', '\n', '\t']).filter_map(Wanted::parse);
        let lost: Vec<Wanted> = words.filter(|w| w.org.is_some() && self.pr_missing.contains(&w.name())).collect();
        for want in lost {
            if let Some(org) = want.org.clone() {
                self.need_queued(want.name(), Link::Pr { org, id: want.id });
            }
        }
    }

    pub(crate) fn pr_selection(&mut self, old: Vec<String>, picked: Option<String>) {
        self.pr_table.reset_selection();
        if let Some(key) = picked {
            let now: Vec<String> = self.pr_visible.iter().map(|&i| self.pr_key(i)).collect();
            let near = if now.contains(&key) {
                Some(key)
            } else {
                let kept: HashSet<&String> = now.iter().collect();
                let before = old.iter().take_while(|k| **k != key).filter(|k| kept.contains(k)).count();
                now.get(before).or(now.last()).cloned()
            };
            if let Some(key) = near {
                self.pr_table.select(&key);
            }
        }
    }

    pub fn picked_pr(&self) -> Option<String> {
        self.pr_table.selected().next().map(str::to_owned)
    }

    pub fn pr_key(&self, index: usize) -> String {
        key_for(&self.prs[index])
    }

    pub fn open_key(&self) -> Option<String> {
        self.open_pr.as_ref().map(key_for)
    }

    pub fn unsent_in(&self, key: &str) -> usize {
        if self.open_key().as_deref() == Some(key) {
            self.drafts.len()
                + usize::from(self.compose.as_ref().is_some_and(|c| !c.body.text.trim().is_empty()))
                + usize::from(self.vote != self.old_vote())
                + usize::from(self.pulls.words.is_some())
        } else {
            self.reviews.get(key).map_or(0, ParkedReview::unsent)
        }
    }

    pub fn unsent_reviews(&self) -> usize {
        let open = self.open_key().map_or(0, |key| self.unsent_in(&key));
        usize::from(open > 0) + self.reviews.values().filter(|r| r.unsent() > 0).count()
    }

    pub(crate) fn path_at(&self, file: usize) -> Option<String> {
        self.detail.as_ref()?.files.get(file).map(|f| f.path.clone())
    }

    fn park_review(&mut self) {
        let Some(key) = self.open_key() else { return };
        let paths = |files: &mut dyn Iterator<Item = usize>| files.filter_map(|f| self.path_at(f)).collect::<BTreeSet<_>>();
        let mut read = paths(&mut self.reviewed.iter().copied());
        let mut pushed = paths(&mut self.pushed.iter().copied());
        read.append(&mut self.waiting_read.clone());
        pushed.append(&mut self.waiting_pushed.clone());
        let vote = (self.vote != self.old_vote()).then_some(self.vote);
        let compose = self.compose.take().filter(|c| !c.body.text.trim().is_empty() || c.editing.is_some());
        let compose_path = compose.as_ref().and_then(|c| match &c.target {
            Target::Lines(range) => self.path_at(range.file).or_else(|| self.compose_path.clone()),
            Target::Reply(_) | Target::Pr => None,
        });
        let parked = ParkedReview {
            drafts: std::mem::take(&mut self.drafts),
            compose,
            compose_path,
            vote,
            read,
            pushed,
            words: self.pulls.words.take(),
        };
        if !parked.is_empty() {
            self.reviews.insert(key, parked);
        }
    }

    /// Closes the open pull request. What is not sent stays in `reviews`.
    pub(crate) fn forget_review(&mut self) {
        self.park_review();
        self.clear_review();
        self.open_pr = None;
        self.pr_loading = false;
        self.pulls = Pulls { new: self.pulls.new.take(), open: self.pulls.open, ..Pulls::default() };
    }

    fn clear_review(&mut self) {
        self.submitted = None;
        self.open_thread = None;
        self.thread_at = None;
        self.detail = None;
        self.pr_error = None;
        self.reviewed.clear();
        self.pushed.clear();
        self.since.clear();
        self.read_upto = 0;
        self.threads.clear();
    }

    pub fn open_pr_key(&mut self, key: &str) {
        let Some(index) = (0..self.prs.len()).find(|&i| self.pr_key(i) == key) else { return };
        let pr = self.prs[index].clone();
        self.screen = Screen::PrReview;
        self.from_home = false;
        self.open_menu = None;
        if self.pr_visible.contains(&index) {
            self.queue = self.pr_visible.iter().map(|&i| self.pr_key(i)).collect();
            self.pr_table.select(key);
        } else if !self.queue.iter().any(|k| k == key) {
            self.queue = vec![key.to_owned()];
        }
        if self.open_key().as_deref() == Some(key) && (self.detail.is_some() || self.pr_loading) {
            return;
        }
        self.park_review();
        self.notice = None;
        self.clear_review();
        let parked = self.reviews.remove(key).unwrap_or_default();
        self.vote = parked.vote.or(pr.my_vote).unwrap_or(Vote::NoVote);
        self.drafts = parked.drafts;
        self.compose = parked.compose;
        self.compose_path = parked.compose_path;
        self.waiting_read = parked.read;
        self.waiting_pushed = parked.pushed;
        self.open_pr = Some(pr.clone());
        self.pulls =
            Pulls { new: self.pulls.new.take(), page: PrPage::Overview, open: self.pulls.open, words: parked.words, ..Pulls::default() };
        if let Some(at) = self.kept_details.iter().position(|(k, _)| k == key) {
            let (_, kept) = self.kept_details[at].clone();
            self.receive_detail(key, Ok(kept));
        }
        self.load_pr(pr);
        self.need_overview();
        self.saw_pr();
    }

    pub(crate) fn load_pr(&mut self, pr: PullRequest) {
        self.pr_error = None;
        match (&self.loader, self.mode) {
            (Some(load), _) => {
                self.pr_loading = true;
                load(pr);
            }
            (None, Mode::Demo) => self.receive_detail(&key_for(&pr), Ok(demo::detail(&pr))),
            (None, Mode::Live) => self.pr_error = Some("No loader for pull requests.".into()),
        }
    }

    pub fn retry_pr(&mut self) {
        if let Some(pr) = self.open_pr.clone() {
            self.load_pr(pr);
        }
    }

    pub fn receive_detail(&mut self, key: &str, detail: Result<PrDetail, String>) {
        if self.open_key().as_deref() != Some(key) {
            return;
        }
        self.pr_loading = false;
        let mut detail = match detail {
            Ok(detail) => detail,
            Err(error) => {
                self.pr_error = Some(error);
                return;
            }
        };
        self.pr_error = None;
        const KEPT: usize = 12;
        let at = self.kept_details.iter().position(|(k, _)| k == key);
        let same = at.is_some_and(|at| self.kept_details[at].1 == detail);
        if same && self.detail.is_some() {
            self.settle_approve();
            return;
        }
        if !same {
            at.map(|at| self.kept_details.remove(at));
            if self.kept_details.len() >= KEPT {
                self.kept_details.remove(0);
            }
            self.kept_details.push((key.to_owned(), detail.clone()));
        }
        detail.files.sort_by(|a, b| a.path.cmp(&b.path));
        let files: Vec<FileDiff> = detail.files.iter().map(file_diff).collect();
        self.tree = FileTree::new().build(files.iter().zip(&detail.files).enumerate().map(|(index, (diff, file))| {
            (file.path.trim_start_matches('/').to_owned(), FileMark { index, added: diff.additions(), removed: diff.deletions() })
        }));
        self.tree.expand_all();
        self.diff = DiffState::new(files);
        self.threads = std::mem::take(&mut detail.threads);
        self.threads.sort_by_key(|t| !is_open(t.status));
        self.detail = Some(detail);
        if let Some(fresh) = self.detail.as_ref().map(|d| d.pr.clone()) {
            for pr in self
                .open_pr
                .iter_mut()
                .chain(self.prs.iter_mut().filter(|p| p.id == fresh.id && p.org == fresh.org && p.repo == fresh.repo))
            {
                pr.open_threads = fresh.open_threads;
                pr.threads_loaded = fresh.threads_loaded;
                if !fresh.updated.is_empty() {
                    pr.updated.clone_from(&fresh.updated);
                }
            }
        }
        self.place_drafts();
        self.annotate();
        self.filter_files();
        self.need_prose_pictures();
        self.need_avatars();
        self.settle_approve();
    }

    pub fn compare_since(&mut self, choice: usize) {
        let latest = self.iterations().iter().map(|i| i.id).max().unwrap_or_default();
        let from =
            std::iter::once(0).chain(self.iterations().iter().map(|i| i.id).filter(|id| *id < latest)).nth(choice).unwrap_or_default();
        self.compare(from, latest);
    }

    pub fn compare_until(&mut self, choice: usize) {
        let from = self.detail.as_ref().map_or(0, |d| d.from);
        let Some(to) = self.iterations().iter().map(|i| i.id).filter(|id| *id > from).nth(choice) else { return };
        self.compare(from, to);
    }

    pub fn is_behind(&self) -> Option<(u32, u32)> {
        match self.submit {
            Some(Submit::Behind { seen, latest }) => Some((seen, latest)),
            _ => None,
        }
    }

    pub fn read_new_push(&mut self) {
        let Some((seen, latest)) = self.is_behind() else { return };
        self.submit = None;
        self.compare(seen, latest);
    }

    pub fn near_pr(&self, forward: bool) -> Option<usize> {
        let at = self.queue.iter().position(|k| Some(k) == self.open_key().as_ref())?;
        let ahead: Vec<&String> = if forward { self.queue[at + 1..].iter().collect() } else { self.queue[..at].iter().rev().collect() };
        ahead.into_iter().find_map(|key| (0..self.prs.len()).find(|&i| self.pr_key(i) == *key))
    }

    pub fn step_pr(&mut self, forward: bool, tx: &mut Tx) {
        match self.near_pr(forward) {
            Some(index) => {
                let (key, queue) = (self.pr_key(index), self.queue.clone());
                self.open_pr_key(&key);
                self.queue = queue;
                self.focus_screen(tx);
            }
            None => {
                self.notice = Some(
                    if forward { "This is the last pull request of the list." } else { "This is the first pull request of the list." }
                        .into(),
                )
            }
        }
    }

    pub fn show_changed(&mut self, tx: &mut Tx) {
        self.submit = None;
        self.since = std::mem::take(&mut self.pushed);
        for file in 0..self.diff.files().len() {
            let new = self.since.contains(&file);
            if new {
                self.reviewed.remove(&file);
            }
            self.diff.set_collapsed(file, !new);
        }
        self.filter_files();
        if let Some(&first) = self.since.first() {
            self.diff.scroll_to_file(first, tx);
        }
        self.focus_screen(tx);
    }

    pub fn show_every_file(&mut self) {
        if self.detail.as_ref().is_some_and(|d| d.from > 0) {
            self.compare(0, self.iterations().iter().map(|i| i.id).max().unwrap_or_default());
            return;
        }
        self.since.clear();
        for file in 0..self.diff.files().len() {
            self.diff.set_collapsed(file, false);
        }
        self.filter_files();
    }

    pub fn toggle_reviewed(&mut self, file: usize) {
        if !self.reviewed.remove(&file) {
            self.reviewed.insert(file);
        }
        self.filter_files();
    }

    pub fn read_on(&mut self, file: usize, tx: &mut Tx) {
        self.reviewed.insert(file);
        self.filter_files();
        let count = self.diff.files().len();
        let changed = !self.since.is_empty();
        match (1..count).map(|step| (file + step) % count).find(|f| !self.reviewed.contains(f) && (!changed || self.since.contains(f))) {
            Some(next) => self.diff.scroll_to_file(next, tx),
            None => self.notice = Some(if changed { "All changed files are read." } else { "All files are read." }.into()),
        }
    }

    pub fn set_unread_only(&mut self, on: bool) {
        self.unread_only = on;
        self.filter_files();
    }

    fn filter_files(&mut self) {
        if self.unread_only || !self.since.is_empty() {
            let (read, since) = (if self.unread_only { self.reviewed.clone() } else { Default::default() }, self.since.clone());
            self.tree.filter(move |node| {
                node.data.is_some_and(|mark| !read.contains(&mark.index) && (since.is_empty() || since.contains(&mark.index)))
            });
        } else {
            self.tree.clear_filter();
        }
    }

    pub fn set_split(&mut self, split: bool) {
        self.diff.set_mode(if split { DiffMode::Split } else { DiffMode::Unified });
    }

    pub(crate) fn on_review_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if ev.mods.cmd || ev.mods.alt || ev.mods.ctrl || tx.text_focused() {
            return false;
        }
        let Key::Text(text) = &ev.key else { return false };
        match text.to_lowercase().as_str() {
            "v" => {
                let file = self.diff.visible_file();
                if ev.mods.shift || text == "V" {
                    self.reviewed.remove(&file);
                    self.filter_files();
                } else {
                    self.read_on(file, tx);
                }
            }
            "f" => self.toggle_pane(Pane::Files, tx),
            "t" => self.next_thread(tx),
            "n" => self.step_pr(true, tx),
            "p" => self.step_pr(false, tx),
            _ => return false,
        }
        true
    }
}
