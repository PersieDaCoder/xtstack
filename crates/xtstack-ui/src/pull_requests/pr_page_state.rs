use std::collections::BTreeSet;
use std::time::SystemTime;

use rune::{TextEdit, Tx};
use xtstack_core::connectors::provider::org_name;
use xtstack_core::connectors::provider::{Provider, place_name};
use xtstack_core::data::read_dispatch::Read;
use xtstack_core::data::write_dispatch::{PrState, Write};
use xtstack_core::data::write_edits::{Finish, MergeOptions, NewPr, PR_TEXT_LIMIT, PrEdit, Spot, Swap};
use xtstack_core::model::{
    BuildInfo, CheckState, ItemRef, Iteration, MergeStrategy, Person, PrKey, PrOverview, PrStatus, PrThread, Project, PullRequest, Repo,
    Thread, ThreadStatus, WorkItem,
};
use xtstack_core::work_items::search_items::{Link, parse_link};

use crate::app::{App, Screen};
use crate::data::read_queue_state::{Want, at};
use crate::data::write_queue_state::{Act, Plan, Then};
use crate::pull_requests::pr_filter_state::is_open;
use crate::pull_requests::pr_review_state::Target;
use crate::shell::urls::repo_name;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PrPage {
    #[default]
    Overview,
    Files,
    Activity,
}

pub struct Merge {
    pub auto: bool,
    pub strategy: MergeStrategy,
    pub delete_source: bool,
    pub close_items: bool,
    pub message: TextEdit,
}

pub struct NewPull {
    pub place: Project,
    pub repo: String,
    pub source: String,
    pub target: String,
    pub title: TextEdit,
    pub description: TextEdit,
    pub items: TextEdit,
    pub draft: bool,
    pub reviewers: Vec<(Person, bool)>,
    pub person: TextEdit,
    pub branch: TextEdit,
    pub onto: TextEdit,
}

#[derive(Default)]
pub struct Pulls {
    pub page: PrPage,
    pub overview: Option<PrOverview>,
    pub error: Option<String>,
    pub builds: Vec<BuildInfo>,
    pub person: TextEdit,
    pub link: TextEdit,
    pub words: Option<(TextEdit, TextEdit)>,
    pub conflicts_open: bool,
    pub merge: Option<Merge>,
    pub new: Option<NewPull>,
    pub open: bool,
}

pub fn strategy_name(strategy: MergeStrategy) -> &'static str {
    match strategy {
        MergeStrategy::NoFastForward => "Merge commit",
        MergeStrategy::Squash => "Squash commit",
        MergeStrategy::Rebase => "Rebase and fast-forward",
        MergeStrategy::RebaseMerge => "Rebase with merge commit",
    }
}

pub fn check_name(state: CheckState) -> &'static str {
    match state {
        CheckState::Approved => "Passed",
        CheckState::Queued => "Queued",
        CheckState::Running => "Running",
        CheckState::Rejected => "Failed",
        CheckState::Broken => "Broken",
        CheckState::NotApplicable => "Not needed",
    }
}

pub fn thread_name(status: ThreadStatus) -> &'static str {
    match status {
        ThreadStatus::Active => "Active",
        ThreadStatus::Fixed => "Fixed",
        ThreadStatus::WontFix => "Won't fix",
        ThreadStatus::Closed => "Closed",
        ThreadStatus::ByDesign => "By design",
        ThreadStatus::Pending => "Pending",
    }
}

fn plain_thread(thread: &PrThread) -> Thread {
    let comments = thread
        .comments
        .iter()
        .map(|c| xtstack_core::model::Comment { author: c.author.name.clone(), body: c.body.clone(), when: c.when.clone() })
        .collect();
    Thread {
        id: thread.id,
        path: thread.path.clone(),
        side: thread.side,
        line: thread.last.or(thread.first),
        status: thread.status,
        comments,
    }
}

impl App {
    pub fn need_overview(&mut self) {
        let Some((key, pr)) = self.open_key().zip(self.open_pr.as_ref()) else { return };
        let read = Read::Overview(pr.key());
        let builds = Read::Builds(pr.key());
        self.pulls.error = None;
        self.want(Want::Overview(key.clone()), read);
        self.want(Want::Builds(key), builds);
    }

    pub fn show_page(&mut self, page: PrPage) {
        self.pulls.page = page;
        self.open_menu = None;
        if matches!(page, PrPage::Overview | PrPage::Activity) && self.pulls.overview.is_none() {
            self.need_overview();
        }
    }

    pub(crate) fn reread_threads(&mut self) {
        self.need_overview();
    }

    pub(crate) fn take_overview(&mut self, key: &str, result: Result<PrOverview, String>) {
        if self.open_key().as_deref() != Some(key) {
            return;
        }
        let overview = match result {
            Ok(overview) => overview,
            Err(error) => {
                self.pulls.error = Some(error);
                return;
            }
        };
        self.library.learn(overview.reviewers.iter().map(|r| r.person.clone()).chain([overview.creator.clone()]));
        self.pulls.error = None;
        if self.detail.is_some() {
            for fresh in &overview.threads {
                match self.threads.iter_mut().find(|t| t.id == fresh.id) {
                    Some(old) => {
                        let fresh = plain_thread(fresh);
                        (old.status, old.comments) = (fresh.status, fresh.comments);
                    }
                    None => self.threads.push(plain_thread(fresh)),
                }
            }
            let known: BTreeSet<u32> = overview.threads.iter().map(|t| t.id).collect();
            if !known.is_empty() {
                self.threads.retain(|t| known.contains(&t.id));
            }
            self.threads.sort_by_key(|t| !is_open(t.status));
            self.annotate();
        } else {
            self.threads = overview.threads.iter().map(plain_thread).collect();
            self.threads.sort_by_key(|t| !is_open(t.status));
        }
        let open = overview.threads.iter().filter(|t| t.is_open()).count() as u32;
        for pr in self
            .open_pr
            .iter_mut()
            .chain(self.prs.iter_mut().filter(|p| (&p.org, &p.repo, p.id) == (&overview.pr.org, &overview.pr.repo, overview.pr.id)))
        {
            pr.open_threads = open;
            if overview.pr.threads_loaded {
                pr.threads_loaded = true;
            }
            pr.status = overview.status;
            pr.title.clone_from(&overview.pr.title);
            pr.draft = overview.pr.draft;
            pr.auto_complete = overview.auto_complete.is_some();
            pr.conflicts = if overview.merge.is_empty() { overview.pr.conflicts } else { overview.merge == "conflicts" };
            if overview.pr.contributors_loaded {
                pr.main_contributor.clone_from(&overview.pr.main_contributor);
                pr.main_contributor_commits = overview.pr.main_contributor_commits;
                pr.contributors_loaded = true;
            }
            if !overview.pr.updated.is_empty() {
                pr.updated.clone_from(&overview.pr.updated);
            }
        }
        self.pulls.overview = Some(overview);
        self.need_prose_pictures();
        self.need_avatars();
    }

    pub fn is_new_push(&self) -> Option<(u32, u32)> {
        let (detail, overview) = (self.detail.as_ref()?, self.pulls.overview.as_ref()?);
        let latest = overview.latest();
        (latest > detail.seen && detail.seen > 0).then_some((detail.seen, latest))
    }

    pub fn iterations(&self) -> &[Iteration] {
        self.pulls.overview.as_ref().map(|o| o.iterations.as_slice()).unwrap_or_default()
    }

    pub fn compare(&mut self, from: u32, to: u32) {
        self.open_menu = None;
        let Some((key, pr)) = self.open_key().zip(self.open_pr.clone()) else { return };
        let old = |target: &Target| matches!(target, Target::Lines(range) if range.end.side == xtstack_kit::base::diff::Side::Old);
        if self.detail.as_ref().is_some_and(|d| d.from != from) && self.drafts.iter().any(|d| old(&d.target)) {
            self.notice = Some("A draft is on a removed line. Send or remove it first: the old side changes with the comparison.".into());
            return;
        }
        self.keep_compose();
        self.restage();
        self.pr_loading = true;
        self.pr_error = None;
        let latest = self.iterations().iter().map(|i| i.id).max().unwrap_or_default();
        if from == 0 && (to == 0 || to >= latest) {
            self.load_pr(pr);
        } else {
            self.want(Want::Compare(key, from, to), Read::Compare { pr: Box::new(pr), from, to });
        }
    }

    pub fn plan_thread(&mut self, id: u32, status: ThreadStatus) {
        let (Some(pr), Some(key)) = (self.write_or_reader_key(), self.open_key()) else { return };
        let Some(thread) = self.threads.iter().find(|t| t.id == id).filter(|t| t.status != status) else {
            self.open_menu = None;
            return;
        };
        let place = thread.path.clone().map_or("Whole pull request".to_owned(), |p| thread.line.map_or(p.clone(), |l| format!("{p}:{l}")));
        let first = thread.comments.first().map(|c| format!("{}: {}", c.author, c.body)).unwrap_or_default();
        let plan = Plan::new(
            "Set thread status",
            self.pr_line(),
            format!("Set {}", thread_name(status)),
            Write::Thread { pr, thread: id, status },
        )
        .row("Thread", "", &place)
        .row("Status", thread_name(thread.status), thread_name(status))
        .text("First comment", &first)
        .then(Then::Pr(key));
        self.open_plan(plan);
    }

    fn write_or_reader_key(&self) -> Option<PrKey> {
        self.write_key().or_else(|| self.open_pr.as_ref().map(PullRequest::key))
    }

    pub fn pr_line(&self) -> String {
        self.open_pr.as_ref().map(|p| format!("{} {} \u{00B7} {}", repo_name(&p.org, &p.repo), p.id, p.title)).unwrap_or_default()
    }

    pub fn plan_reviewer(&mut self, person: Person, required: bool) {
        let (Some(pr), Some(key)) = (self.write_or_reader_key(), self.open_key()) else { return };
        let plan = Plan::new(
            "Add reviewer",
            self.pr_line(),
            format!("Add {}", person.name),
            Write::AddReviewer { pr, person: person.clone(), required },
        )
        .row("Reviewer", "", &format!("{} ({})", person.name, person.unique))
        .row("Kind", "", if required { "Required" } else { "Optional" })
        .then(Then::Pr(key));
        self.open_plan(plan);
    }

    pub fn plan_remove_reviewer(&mut self, person: Person) {
        let (Some(pr), Some(key)) = (self.write_or_reader_key(), self.open_key()) else { return };
        let plan = Plan::new(
            "Remove reviewer",
            self.pr_line(),
            format!("Remove {}", person.name),
            Write::RemoveReviewer { pr, person: person.clone() },
        )
        .row("Reviewer", &person.name, "")
        .danger()
        .then(Then::Pr(key));
        self.open_plan(plan);
    }

    fn spot_for(&self, word: &str, near: &str) -> Result<(Spot, String), String> {
        let (org, id) = match parse_link(word) {
            Some(Link::Item { org, id }) => (Some(org), id),
            Some(Link::Bare(id)) => (None, id),
            _ => return Err(format!("{word} is not a work item ID or URL.")),
        };
        let mut hits: Vec<&WorkItem> =
            self.items.iter().filter(|i| i.id == id && org.as_ref().is_none_or(|o| o.eq_ignore_ascii_case(&i.org))).collect();
        if hits.len() > 1 && hits.iter().any(|i| i.org.eq_ignore_ascii_case(near)) {
            hits.retain(|i| i.org.eq_ignore_ascii_case(near));
        }
        match hits.as_slice() {
            [item] => {
                let place = self.write_place(&item.org, &item.project, false).unwrap_or_else(|| Project {
                    org: item.org.clone(),
                    project: item.project.clone(),
                    account: item.account.clone(),
                });
                Ok((Spot { place, id }, format!("{} {} {}", item.kind, item.id, item.title)))
            }
            [] => Err(format!("{id} is not read yet. Open it one time with {}, then link it.", xtstack_kit::controls::combo("K"))),
            _ => Err(format!("{id} is in more than one place. Paste the URL.")),
        }
    }

    pub fn plan_link_items(&mut self) {
        let (Some(pr), Some(key)) = (self.write_or_reader_key(), self.open_key()) else { return };
        let near = pr.place.org.clone();
        let words: Vec<String> =
            self.pulls.link.text.split([' ', ',', ';', '\n', '\t']).filter(|w| !w.is_empty()).map(str::to_owned).collect();
        let mut add = Vec::new();
        let mut names = Vec::new();
        for word in &words {
            match self.spot_for(word, &near) {
                Ok((spot, name)) => {
                    add.push(spot);
                    names.push(name);
                }
                Err(error) => {
                    self.notice = Some(error);
                    return;
                }
            }
        }
        if add.is_empty() {
            return;
        }
        let mut plan = Plan::new(
            "Link work items",
            self.pr_line(),
            format!("Link {}", add.len()),
            Write::LinkItems { pr, add, remove: Vec::new(), before: Vec::new() },
        )
        .then(Then::Pr(key));
        plan.names = names;
        self.open_plan(plan);
    }

    pub fn plan_unlink(&mut self, item: &ItemRef) {
        let (Some(pr), Some(key)) = (self.write_or_reader_key(), self.open_key()) else { return };
        let place = self.write_place(&item.org, &item.project, false).unwrap_or_else(|| Project {
            org: item.org.clone(),
            project: item.project.clone(),
            account: item.account.clone(),
        });
        let remove = vec![Spot { place, id: item.id }];
        let mut plan = Plan::new(
            "Remove link",
            self.pr_line(),
            format!("Unlink {}", item.id),
            Write::LinkItems { pr, add: Vec::new(), remove, before: Vec::new() },
        )
        .danger()
        .then(Then::Pr(key));
        plan.names = vec![format!("{} {} {}", item.kind, item.id, item.title)];
        self.open_plan(plan);
    }

    pub fn edit_words(&mut self) {
        if let Some(overview) = &self.pulls.overview {
            self.pulls.words = Some((TextEdit::new(overview.pr.title.clone()), TextEdit::new(overview.description.clone())));
        }
    }

    pub fn words_problem(&self) -> Option<String> {
        let (title, text) = self.pulls.words.as_ref()?;
        if title.text.trim().is_empty() {
            return Some("Enter a title.".into());
        }
        let long = text.text.chars().count();
        (long > PR_TEXT_LIMIT).then(|| format!("The description has {long} characters. The limit is {PR_TEXT_LIMIT}."))
    }

    pub fn plan_words(&mut self) {
        if self.words_problem().is_some() {
            return;
        }
        let (Some(pr), Some(key)) = (self.write_or_reader_key(), self.open_key()) else { return };
        let (Some((title, text)), Some(overview)) = (&self.pulls.words, &self.pulls.overview) else { return };
        let (old_title, new_title) = (overview.pr.title.clone(), title.text.trim().to_owned());
        let (old_text, new_text) = (overview.description.clone(), text.text.clone());
        let edit = PrEdit {
            title: (old_title != new_title).then(|| Swap { old: old_title.clone(), new: new_title.clone() }),
            description: (old_text != new_text).then(|| Swap { old: old_text.clone(), new: new_text.clone() }),
            ..PrEdit::default()
        };
        if edit == PrEdit::default() {
            self.pulls.words = None;
            return;
        }
        let mut plan =
            Plan::new("Edit pull request", self.pr_line(), "Save the text".into(), Write::EditPr { pr, edit }).then(Then::Pr(key));
        if old_title != new_title {
            plan = plan.row("Title", &old_title, &new_title);
        }
        if old_text != new_text {
            plan = plan.text("New description", &new_text);
        }
        self.open_plan(plan);
    }

    pub fn plan_draft(&mut self) {
        let (Some(pr), Some(key)) = (self.write_or_reader_key(), self.open_key()) else { return };
        let Some(draft) = self.pulls.overview.as_ref().map(|o| o.pr.draft) else { return };
        let name = |draft: bool| if draft { "Draft" } else { "Published" };
        let edit = PrEdit { draft: Some(!draft), ..PrEdit::default() };
        let plan = Plan::new(
            if draft { "Publish pull request" } else { "Mark as draft" },
            self.pr_line(),
            if draft { "Publish" } else { "Mark as draft" }.into(),
            Write::EditPr { pr, edit },
        )
        .row("State", name(draft), name(!draft))
        .then(Then::Pr(key));
        self.open_plan(plan);
    }

    pub fn start_merge(&mut self, auto: bool) {
        let Some(overview) = &self.pulls.overview else { return };
        let strategy = overview
            .strategies
            .iter()
            .copied()
            .find(|s| *s == MergeStrategy::Squash)
            .or(overview.strategies.first().copied())
            .unwrap_or(MergeStrategy::NoFastForward);
        self.pulls.merge = Some(Merge { auto, strategy, delete_source: true, close_items: false, message: TextEdit::new("") });
    }

    pub fn plan_merge(&mut self) {
        let (Some(pr), Some(key)) = (self.write_or_reader_key(), self.open_key()) else { return };
        let (Some(merge), Some(overview)) = (&self.pulls.merge, &self.pulls.overview) else { return };
        let message = merge.message.text.trim().to_owned();
        let options = MergeOptions {
            strategy: merge.strategy,
            delete_source: merge.delete_source,
            close_items: merge.close_items,
            message: (!message.is_empty()).then(|| message.clone()),
        };
        let seen = overview.latest();
        let yes = |on: bool| if on { "Yes" } else { "No" };
        let (title, button, how) = if merge.auto {
            ("Set auto-complete", "Set auto-complete", Finish::AutoComplete { seen, options })
        } else {
            ("Complete pull request", "Complete", Finish::Complete { seen, options })
        };
        let branch = format!("{} into {}", overview.pr.source_branch, overview.pr.target_branch);
        let waiting: Vec<String> = overview.blockers().map(|c| format!("{} ({})", c.name, check_name(c.state).to_lowercase())).collect();
        let conflicts = overview.merge == "conflicts";
        let service = Provider::of(&overview.pr.org).name();
        let message_shown = if message.is_empty() { "Default message" } else { message.as_str() };
        let mut plan = Plan::new(title, self.pr_line(), button.into(), Write::Finish { pr, how })
            .row("Merge", "", &branch)
            .row("Merge type", "", strategy_name(merge.strategy))
            .row("Delete source branch", "", yes(merge.delete_source))
            .row("Complete linked work items", "", yes(merge.close_items))
            .row("Merge message", "", message_shown)
            .then(Then::Pr(key));
        let mut warn = Vec::new();
        if conflicts {
            warn.push("Merge conflicts: this pull request cannot merge until they are resolved.".to_owned());
        }
        if merge.auto {
            if waiting.is_empty() {
                if !conflicts {
                    warn.push(format!("All policies pass now, so {service} can merge at once."));
                }
            } else {
                warn.push(format!("{service} merges when these pass: {}.", waiting.join(", ")));
            }
        }
        if !warn.is_empty() {
            plan = plan.warn(warn.join(" "));
        }
        if conflicts || !merge.auto {
            plan = plan.danger();
        }
        self.open_plan(plan);
    }

    pub fn plan_finish(&mut self, how: Finish) {
        let (Some(pr), Some(key)) = (self.write_or_reader_key(), self.open_key()) else { return };
        let (title, button, old, new) = match how {
            Finish::Abandon => ("Abandon pull request", "Abandon", "Active", "Abandoned"),
            Finish::Reactivate => ("Reactivate pull request", "Reactivate", "Abandoned", "Active"),
            Finish::CancelAutoComplete => ("Cancel auto-complete", "Cancel auto-complete", "Auto-complete", "Manual"),
            _ => return,
        };
        let danger = how == Finish::Abandon;
        let plan = Plan::new(title, self.pr_line(), button.into(), Write::Finish { pr, how }).row("State", old, new).then(Then::Pr(key));
        self.open_plan(if danger { plan.danger() } else { plan });
    }

    pub(crate) fn pr_changed(&mut self, state: &PrState) {
        let same = |pr: &PullRequest| {
            pr.id == state.id && pr.org.eq_ignore_ascii_case(&state.place.org) && pr.repo.eq_ignore_ascii_case(&state.repo)
        };
        if state.status != PrStatus::Active {
            self.prs.retain(|p| !same(p));
            self.refilter_prs();
        }
        if let Some(overview) = self.pulls.overview.as_mut().filter(|o| same(&o.pr)) {
            overview.status = state.status;
            overview.pr.draft = state.draft;
            if !state.merge.is_empty() {
                overview.pr.conflicts = state.merge == "conflicts";
                overview.merge.clone_from(&state.merge);
            }
            overview.auto_complete.clone_from(&state.auto_complete);
        }
        for pr in self.open_pr.iter_mut().chain(self.prs.iter_mut().filter(|p| same(p))) {
            pr.status = state.status;
            pr.draft = state.draft;
            pr.auto_complete = state.auto_complete.is_some() && state.status == PrStatus::Active;
            if !state.merge.is_empty() {
                pr.conflicts = state.merge == "conflicts";
            }
        }
        self.pulls.merge = None;
        self.pulls.words = None;
    }

    pub fn seek_reviewer(&mut self) {
        let words = self.pulls.person.text.clone();
        if let Some(place) = self.open_pr.as_ref().map(|p| p.key().place) {
            self.seek_people(&place, &words);
        }
    }

    pub fn seek_pull_person(&mut self) {
        let Some((place, words)) = self.pulls.new.as_ref().map(|n| (n.place.clone(), n.person.text.clone())) else { return };
        self.seek_people(&place, &words);
    }

    pub fn take_pull_person(&mut self) {
        let Some(new) = &self.pulls.new else { return };
        let hit = self.match_people(&new.place, &new.person.text).into_iter().find(|p| !p.id.is_empty());
        if let Some(person) = hit {
            self.add_pull_person(person);
        }
    }

    pub fn add_pull_person(&mut self, person: Person) {
        let Some(new) = &mut self.pulls.new else { return };
        new.person.amend_text("");
        if !new.reviewers.iter().any(|(p, _)| p.id == person.id) {
            new.reviewers.push((person, false));
        }
    }

    pub fn seek_branch(&mut self, source: bool) {
        let words = self.pulls.new.as_ref().map(|n| if source { n.branch.text.clone() } else { n.onto.text.clone() }).unwrap_or_default();
        self.need_branches(&words);
    }

    pub fn pick_branch(&mut self, source: bool, at: usize) {
        let words = self.pulls.new.as_ref().map(|n| if source { n.branch.text.clone() } else { n.onto.text.clone() }).unwrap_or_default();
        let Some(name) = self.branches(&words).get(at).cloned() else { return };
        let Some(new) = &mut self.pulls.new else { return };
        if source {
            new.source = name;
            new.branch = TextEdit::new("");
        } else {
            new.target = name;
            new.onto = TextEdit::new("");
        }
    }

    pub fn repos_problem(&self) -> Option<String> {
        let place = &self.pulls.new.as_ref()?.place;
        self.library.failed.get(&Want::Repos(at(&place.org, &place.project))).cloned()
    }

    pub fn has_pull_dialog(&self) -> bool {
        self.pulls.merge.is_some() || self.pulls.open && self.pulls.new.is_some()
    }

    pub fn hide_pull(&mut self) {
        self.pulls.open = false;
        self.open_menu = None;
    }

    pub(crate) fn kept_pull(&self) -> Option<NewPr> {
        let new = self.pulls.new.as_ref().filter(|n| !n.title.text.trim().is_empty() || !n.description.text.trim().is_empty())?;
        Some(NewPr {
            place: new.place.clone(),
            repo: new.repo.clone(),
            source: new.source.clone(),
            target: new.target.clone(),
            title: new.title.text.clone(),
            description: new.description.text.clone(),
            draft: new.draft,
            reviewers: new.reviewers.clone(),
            items: new.items.text.split([',', ' ']).filter_map(|w| w.trim().trim_start_matches('#').parse().ok()).collect(),
        })
    }

    pub fn start_pull(&mut self, tx: &mut Tx) {
        if !self.can_write() {
            return;
        }
        self.pulls.open = true;
        if self.pulls.new.is_none() {
            let choice = self
                .current_project()
                .cloned()
                .or_else(|| self.projects.iter().find(|p| self.prs.iter().any(|r| r.org == p.org && r.project == p.project)).cloned())
                .or_else(|| self.projects_for(Screen::PrList).first().map(|p| (*p).clone()));
            let Some(choice) = choice else { return };
            self.pulls.new = Some(NewPull {
                place: Project { org: choice.org, project: choice.project, account: choice.accounts.first().cloned().unwrap_or_default() },
                repo: String::new(),
                source: String::new(),
                target: String::new(),
                title: TextEdit::new(""),
                description: TextEdit::new(""),
                items: TextEdit::new(""),
                draft: false,
                reviewers: Vec::new(),
                person: TextEdit::new(""),
                branch: TextEdit::new(""),
                onto: TextEdit::new(""),
            });
        }
        self.need_repos();
        tx.focus_when_shown("pull-title", true);
    }

    fn need_repos(&mut self) {
        if let Some(place) = self.pulls.new.as_ref().map(|n| n.place.clone()) {
            self.want(Want::Repos(at(&place.org, &place.project)), Read::Repos(place));
        }
    }

    pub fn pull_repos(&self) -> &[Repo] {
        self.pulls
            .new
            .as_ref()
            .and_then(|n| self.library.repos.get(&at(&n.place.org, &n.place.project)))
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    pub fn set_pull_place(&mut self, choice: usize) {
        let (Some(choice), Some(new)) = (self.projects_for(Screen::PrList).get(choice).map(|p| (*p).clone()), &mut self.pulls.new) else {
            return;
        };
        new.place = Project { org: choice.org, project: choice.project, account: choice.accounts.first().cloned().unwrap_or_default() };
        for text in [&mut new.repo, &mut new.source, &mut new.target] {
            text.clear();
        }
        self.need_repos();
    }

    pub fn set_pull_repo(&mut self, name: &str) {
        let target = self.pull_repos().iter().find(|r| r.name == name).map(|r| r.default_branch.clone()).unwrap_or_default();
        let Some(new) = &mut self.pulls.new else { return };
        name.clone_into(&mut new.repo);
        new.source.clear();
        new.target = target;
        self.need_branches("");
    }

    pub fn need_branches(&mut self, words: &str) {
        let Some(new) = &self.pulls.new else { return };
        if new.repo.is_empty() {
            return;
        }
        let words = words.trim().to_owned();
        let want = Want::Branches(at(&new.place.org, &new.place.project), new.repo.clone(), words.to_lowercase());
        let read = Read::Branches { place: new.place.clone(), repo: new.repo.clone(), wanted: words };
        self.want(want, read);
    }

    pub fn branches(&self, words: &str) -> Vec<String> {
        let Some(new) = &self.pulls.new else { return Vec::new() };
        let here = at(&new.place.org, &new.place.project);
        let words = words.trim().to_lowercase();
        let known = self
            .library
            .branches
            .get(&(here.clone(), new.repo.clone(), words.clone()))
            .or_else(|| self.library.branches.get(&(here, new.repo.clone(), String::new())));
        known.into_iter().flatten().filter(|b| b.name.to_lowercase().contains(&words)).map(|b| b.name.clone()).take(8).collect()
    }

    pub fn pull_problem(&self) -> Option<String> {
        let new = self.pulls.new.as_ref()?;
        if new.repo.is_empty() {
            return Some("Choose a repository.".into());
        }
        if new.source.is_empty() {
            return Some("Choose the source branch.".into());
        }
        if new.target.is_empty() || new.target == new.source {
            return Some("Choose a target branch that is not the source branch.".into());
        }
        if new.title.text.trim().is_empty() {
            return Some("Enter a title.".into());
        }
        let long = new.description.text.chars().count();
        if long > PR_TEXT_LIMIT {
            return Some(format!("The description has {long} characters. The limit is {PR_TEXT_LIMIT}."));
        }
        let bad = new.items.text.split([' ', ',', ';', '\n']).filter(|w| !w.is_empty()).find(|w| self.pull_item(w).is_none());
        bad.map(|word| format!("{word} is not a work item ID of {}.", org_name(&new.place.org)))
    }

    fn pull_item(&self, word: &str) -> Option<u32> {
        let org = &self.pulls.new.as_ref()?.place.org;
        match parse_link(word)? {
            Link::Bare(id) => Some(id),
            Link::Item { org: of, id } if of.eq_ignore_ascii_case(org) => Some(id),
            _ => None,
        }
    }

    pub fn plan_pull(&mut self) {
        if self.pull_problem().is_some() {
            return;
        }
        let Some(form) = &self.pulls.new else { return };
        let place = self.write_place(&form.place.org, &form.place.project, true).unwrap_or_else(|| form.place.clone());
        let new = NewPr {
            place: place.clone(),
            repo: form.repo.clone(),
            source: form.source.clone(),
            target: form.target.clone(),
            title: form.title.text.trim().to_owned(),
            description: form.description.text.clone(),
            draft: form.draft,
            reviewers: form.reviewers.clone(),
            items: form.items.text.split([' ', ',', ';', '\n']).filter_map(|w| self.pull_item(w)).collect(),
        };
        let people = new
            .reviewers
            .iter()
            .map(|(p, required)| if *required { format!("{} (required)", p.name) } else { p.name.clone() })
            .collect::<Vec<_>>()
            .join(", ");
        let items = new.items.iter().map(u32::to_string).collect::<Vec<_>>().join(", ");
        let nobody = |text: String| if text.is_empty() { "None".to_owned() } else { text };
        let mut plan = Plan::new(
            "Create pull request",
            format!("{} \u{00B7} {}", place_name(&place.org, &place.project), new.repo),
            "Create pull request".into(),
            Write::CreatePr(new.clone()),
        )
        .row("Title", "", &new.title)
        .row("Merge", "", &format!("{} into {}", new.source, new.target))
        .row("State", "", if new.draft { "Draft" } else { "Published" })
        .row("Reviewers", "", &nobody(people))
        .row("Work items", "", &nobody(items))
        .then(Then::NewPr);
        if !new.description.trim().is_empty() {
            plan = plan.text("Description", &new.description);
        }
        self.open_plan(plan);
    }

    pub(crate) fn pull_created(&mut self, state: &PrState, title: String, source: String, target: String) {
        self.pulls.new = None;
        let me = self
            .keyring
            .book
            .holders
            .iter()
            .find(|h| h.account.eq_ignore_ascii_case(&state.place.account))
            .map_or_else(|| state.place.account.clone(), |h| h.display_name.clone());
        let created = xtstack_core::dates::utc(SystemTime::now());
        self.prs.push(PullRequest {
            org: state.place.org.clone(),
            project: state.place.project.clone(),
            repo: state.repo.clone(),
            account: state.place.account.clone(),
            id: state.id,
            title,
            author: me,
            source_branch: source,
            target_branch: target,
            created: created.clone(),
            updated: created,
            status: xtstack_core::model::PrStatus::Active,
            draft: state.draft,
            auto_complete: state.auto_complete.is_some(),
            my_vote: None,
            required: false,
            conflicts: state.merge == "conflicts",
            open_threads: 0,
            threads_loaded: true,
            main_contributor: String::new(),
            main_contributor_commits: 0,
            contributors_loaded: false,
        });
        self.refilter_prs();
        let key = self.pr_key(self.prs.len() - 1);
        self.tell(format!("Created pull request {}.", state.id), Act::Pr(key));
        if self.refresher.is_some() {
            self.refresh();
        }
    }
}
