//! What the board and the decision cards show. All of it comes from the
//! view model of Home, so each number here is the number that Home shows.

use std::collections::BTreeMap;

use rune::Tx;
use xtstack_core::connectors::provider::place_name;
use xtstack_core::home::home_view_model::{GroupKind, HomeRow, Reason, Target};
use xtstack_core::model::{CheckState, PrStatus, Vote};

use crate::app::{App, Screen};
use crate::home::home_state::row_id;
use crate::pull_requests::pr_filter_state::Tab;
use crate::widgets::bot_icons::BotKind;

/// The bot whose queue has this row. Merged and finished rows have none.
pub fn bot_of(kind: GroupKind, reason: &Reason) -> Option<BotKind> {
    match (kind, reason) {
        (GroupKind::DoneToday, _) => None,
        (GroupKind::ToReview, _) => Some(BotKind::Reviewer),
        (GroupKind::StillOpen, _) => Some(BotKind::Backlog),
        (GroupKind::PlanGaps, _) => Some(BotKind::Planner),
        (GroupKind::News, _) => Some(BotKind::Builder),
        (GroupKind::MyPrs, Reason::CheckFailed { .. } | Reason::Conflict) => Some(BotKind::Fixer),
        (GroupKind::MyPrs, Reason::Ready) => Some(BotKind::Lander),
        (GroupKind::MyPrs, _) => Some(BotKind::Replier),
    }
}

/// My open pull requests by the result of their checks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub total: usize,
    pub pass: usize,
    pub fail: usize,
    pub answered: usize,
    pub clean: usize,
}

/// One repository with open pull requests.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RepoLine {
    pub org: String,
    pub repo: String,
    /// The title of the pull request that changed last.
    pub latest: String,
    updated: String,
    pub open: usize,
    pub mine: usize,
    pub to_review: usize,
    pub conflicts: usize,
}

impl App {
    pub fn bot_rows(&self, bot: BotKind) -> Vec<&HomeRow> {
        self.dash.view.groups.iter().flat_map(|g| g.rows.iter().filter(move |r| bot_of(g.kind, &r.reason) == Some(bot))).collect()
    }

    pub fn bot_count(&self, bot: BotKind) -> usize {
        if bot == BotKind::Scout { self.dash.view.waiting.len() } else { self.bot_rows(bot).len() }
    }

    /// Shows the queue of a bot: its first row on Home, or the list of my pull requests.
    pub fn open_bot(&mut self, bot: BotKind, tx: &mut Tx) {
        if bot == BotKind::Scout {
            self.set_tab(Tab::Mine);
            self.show(Screen::PrList, tx);
            return;
        }
        let first = self.bot_rows(bot).first().map(|r| row_id(r));
        self.show(Screen::Home, tx);
        if let Some(id) = first {
            self.jump_row(&id, tx);
        }
    }

    /// The rows that wait for a decision of the user, in the order of Home.
    pub fn decisions(&self) -> Vec<(BotKind, &HomeRow)> {
        self.dash
            .view
            .groups
            .iter()
            .flat_map(|g| g.rows.iter().filter_map(move |r| bot_of(g.kind, &r.reason).filter(|_| r.reason.needs_me()).map(|bot| (bot, r))))
            .collect()
    }

    /// Opens a row from the board. Back goes to the board again.
    pub fn look_row(&mut self, id: &str, tx: &mut Tx) {
        let base = self.screen;
        self.open_group_of(id);
        self.open_row(id, tx);
        if self.from_home && matches!(base, Screen::Home | Screen::Board) {
            self.base = base;
        }
    }

    /// Whether the decision can be a vote: a pull request of somebody else, and writes are on.
    pub fn may_approve(&self, bot: BotKind, row: &HomeRow) -> bool {
        bot == BotKind::Reviewer && matches!(row.target, Target::Pr(_)) && self.can_write()
    }

    /// Opens the pull request, selects the vote and asks for the confirmation. Nothing is sent
    /// before the user confirms in the submit dialog.
    pub fn approve_row(&mut self, id: &str, tx: &mut Tx) {
        self.look_row(id, tx);
        if self.screen == Screen::PrReview {
            self.approve_due = self.open_key();
            self.settle_approve();
        }
    }

    /// Continues an approval when the changes of the pull request are here.
    pub(crate) fn settle_approve(&mut self) {
        let Some(due) = self.approve_due.take() else { return };
        if self.screen != Screen::PrReview || self.open_key().as_ref() != Some(&due) || self.has_dialog() {
            return;
        }
        if self.detail.is_none() {
            self.approve_due = Some(due);
            return;
        }
        if self.old_vote() == Vote::Approved {
            self.notice = Some("You approved this pull request already.".into());
            return;
        }
        self.set_vote(Vote::Approved);
        self.open_submit();
    }

    pub fn tally(&self) -> Tally {
        let mut out = Tally::default();
        let Some(data) = &self.dash.data else { return out };
        for watch in data.prs.iter().filter(|w| w.mine && w.status == PrStatus::Active && self.in_project(&w.pr.org, &w.pr.project)) {
            out.total += 1;
            out.clean += usize::from(!watch.pr.conflicts);
            out.answered += usize::from(watch.pr.open_threads == 0);
            let checks = watch.checks.as_deref().unwrap_or_default();
            if checks.iter().any(|c| matches!(c.state, CheckState::Rejected | CheckState::Broken)) {
                out.fail += 1;
            } else if !checks.is_empty() && checks.iter().all(|c| matches!(c.state, CheckState::Approved | CheckState::NotApplicable)) {
                out.pass += 1;
            }
        }
        out
    }

    /// The repositories with open pull requests, by project.
    pub fn repo_groups(&self) -> Vec<(String, Vec<RepoLine>)> {
        let mut groups: BTreeMap<String, BTreeMap<String, RepoLine>> = BTreeMap::new();
        for pr in self.prs.iter().filter(|p| self.in_tab(p, Tab::Active) && !p.repo.trim().is_empty()) {
            let line = groups.entry(place_name(&pr.org, &pr.project)).or_default().entry(pr.repo.to_lowercase()).or_default();
            let mine = self.holds_mine(pr);
            line.org.clone_from(&pr.org);
            line.repo.clone_from(&pr.repo);
            line.open += 1;
            line.mine += usize::from(mine);
            line.to_review += usize::from(!mine && pr.my_vote == Some(Vote::NoVote));
            line.conflicts += usize::from(pr.conflicts);
            if line.latest.is_empty() || pr.last_updated() > line.updated.as_str() {
                line.latest.clone_from(&pr.title);
                line.updated = pr.last_updated().to_owned();
            }
        }
        groups.into_iter().map(|(name, repos)| (name, repos.into_values().collect())).collect()
    }

    pub fn repo_total(&self) -> usize {
        self.repo_groups().iter().map(|(_, repos)| repos.len()).sum()
    }

    /// Shows the open pull requests of one repository.
    pub fn open_repo(&mut self, repo: &str, tx: &mut Tx) {
        self.set_tab(Tab::Active);
        self.set_pr_repo(Some(repo.to_owned()));
        self.show(Screen::PrList, tx);
    }
}
