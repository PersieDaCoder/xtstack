use rune::Tx;

use crate::app::{App, Mode, Screen};
use crate::board::board_canvas::CANVAS_KEY;
use crate::pull_requests::pr_page_state::PrPage;
use crate::shell::project_scope_state::PROJECT_KEY;

impl App {
    pub fn go(&mut self, screen: Screen) {
        if screen == Screen::Components && self.mode != Mode::Demo {
            return;
        }
        if screen == Screen::Components {
            self.showcase.load_picture();
        }
        self.open_menu = None;
        self.switcher.close();
        self.notice = None;
        let from_item = self.screen == Screen::Item;
        if self.screen == Screen::Home && screen != Screen::Home {
            self.leave_home();
        }
        if std::mem::take(&mut self.from_home) && from_item {
            self.item_open = false;
            self.trail.clear();
        }
        if matches!(screen, Screen::Home | Screen::Board | Screen::Repos) {
            self.base = if screen == Screen::Board { Screen::Board } else { Screen::Home };
            self.visit_home();
        }
        let screen = if screen == Screen::PrReview && self.open_pr.is_none() { Screen::PrList } else { screen };
        if !matches!(screen, Screen::Work | Screen::Sprint | Screen::Query) {
            self.screen = screen;
            return;
        }
        if screen != self.home {
            self.enter_home(screen);
        } else if from_item {
            self.item_open = false;
            self.trail.clear();
            if let Some(index) = self.origin.as_ref().and_then(|(key, _)| self.index_of(key))
                && self.item_in_scope(index)
            {
                self.select_item(index);
            }
        } else if self.item_open && self.screen != screen {
            self.screen = Screen::Item;
            return;
        }
        self.screen = screen;
        match screen {
            Screen::Sprint => self.open_board(),
            Screen::Query => self.open_queries(),
            _ => {}
        }
    }

    fn enter_home(&mut self, home: Screen) {
        self.park();
        self.selected = None;
        self.origin = None;
        self.trail.clear();
        self.item_open = false;
        self.home = home;
        let key = self.grid(home).selected().next().map(str::to_owned);
        if let Some(index) = key.and_then(|key| self.index_of(&key))
            && self.item_in_scope(index)
        {
            self.select_item(index);
        }
    }

    pub fn show(&mut self, screen: Screen, tx: &mut Tx) {
        self.go(screen);
        if matches!(self.screen, Screen::Work | Screen::Query | Screen::Sprint | Screen::PrList) {
            self.need_avatars();
        }
        self.focus_screen(tx);
    }

    pub fn focus_screen(&mut self, tx: &mut Tx) {
        // Opening a screen moves keyboard focus there so arrows and Enter work at once. In
        // handlers reachable from both pointer and keyboard, `tx.by_keys()` keeps a pointer
        // click on the rail, a row, a Home chip or a choice from painting Rune's focus ring
        // around the whole table, list or first row, while keyboard opens (Cmd+1..7, Enter,
        // `/`, Esc) still show it. Programmatic and background opens pass `false` and stay
        // ringless.
        let ring = tx.by_keys();
        if !matches!(self.screen, Screen::Accounts | Screen::Runs | Screen::Components) {
            // A page that explains takes the place of the screen.
            if self.waits_for_project() {
                return tx.focus(if self.loading || self.refreshing { PROJECT_KEY } else { "tab-accounts" }, ring);
            }
            if self.gap_on(self.screen).is_some() {
                return tx.focus("tab-gap-work", ring);
            }
        }
        if matches!(self.screen, Screen::Sprint | Screen::Query) && self.project.is_none() {
            if self.projects_for(self.screen).is_empty() {
                tx.focus(PROJECT_KEY, ring);
            } else {
                tx.focus("choose-project-0", ring);
            }
            return;
        }
        match self.screen {
            Screen::Work | Screen::Sprint | Screen::Query => {
                if self.selected.is_none()
                    && let Some(index) = self.listed_at(0)
                {
                    self.select_item(index);
                }
                let Some(index) = self.selected_index() else {
                    match self.screen {
                        Screen::Query => tx.focus("query-run", ring),
                        Screen::Sprint => tx.focus("sprint-picker", ring),
                        _ => {}
                    }
                    return;
                };
                let key = self.item_key(index);
                if self.screen == Screen::Sprint && self.board.taskboard {
                    tx.focus(format!("card-{key}"), ring);
                    return;
                }
                let home = self.home;
                if self.listed_position(index).is_some() {
                    self.grid_mut(home).reveal(key, tx);
                }
                tx.focus("table", ring);
            }
            Screen::PrList => {
                let key = self
                    .pr_table
                    .selected()
                    .next()
                    .map(str::to_owned)
                    .filter(|key| self.pr_visible.iter().any(|&i| self.pr_key(i) == *key))
                    .or_else(|| self.pr_visible.first().map(|&i| self.pr_key(i)));
                if let Some(key) = key {
                    self.pr_table.reveal(key, tx);
                    tx.focus("table", ring);
                }
            }
            Screen::Home => self.focus_home(tx),
            Screen::Board => tx.focus(CANVAS_KEY, ring),
            Screen::Repos => tx.focus("repo-0", ring),
            // The review targets are scrollable documents (`pr-overview`, `diff`, `pr-activity`):
            // a ring around one would frame the whole pane, so focus never shows one there.
            Screen::PrReview => tx.focus(
                match self.pulls.page {
                    PrPage::Overview => "pr-overview",
                    PrPage::Files => "diff",
                    PrPage::Activity => "pr-activity",
                },
                false,
            ),
            Screen::Runs => tx.focus(if self.runs.list.is_empty() { "rail-runs" } else { "run-show-0" }, ring),
            Screen::Components => tx.focus(self.showcase.group.key(), ring),
            Screen::Accounts => self.focus_accounts(tx),
            // Without this, the focus goes to the last control of the top row, and Enter presses it.
            Screen::Item => tx.blur(),
        }
    }

    pub fn go_back(&mut self, tx: &mut Tx) {
        let back = match self.screen {
            _ if self.from_home => self.base,
            Screen::PrReview => Screen::PrList,
            _ => self.home,
        };
        self.show(back, tx);
    }

    pub fn open_switcher(&mut self, tx: &mut Tx) {
        self.open_menu = None;
        let current = self.tabs.active().to_owned();
        xtstack_kit::base::toggle_combobox(&mut self.switcher, Some(&current), PROJECT_KEY, tx);
    }

    pub fn has_dialog(&self) -> bool {
        self.review.is_some()
            || self.many.is_some()
            || self.split.is_some()
            || self.palette.is_some()
            || self.settings.is_some()
            || self.runs.start.is_some()
            || self.plan.is_some()
            || self.has_pull_dialog()
            || self.delete.is_some()
            || self.submit.is_some()
            || self.create.is_some()
            || self.show_errors
            || self.show_keys
            || self.showcase.dialog
            || self.leaving
            || self.keyring.removing.is_some()
    }

    pub fn unsent(&self) -> Vec<String> {
        let count = |n: usize, one: &str, many: &str| (n > 0).then(|| format!("{n} {}", if n == 1 { one } else { many }));
        [
            count(self.edited_keys().len(), "work item with unsent changes", "work items with unsent changes"),
            count(self.unsent_reviews(), "review with unsent comments or a vote", "reviews with unsent comments or a vote"),
            count(
                self.creations.len() + usize::from(self.create.is_some()),
                "new item that is not created",
                "new items that are not created",
            ),
            count(
                self.splits.len() + usize::from(self.split.is_some()),
                "breakdown that is not created",
                "breakdowns that are not created",
            ),
            count(
                self.comments.values().filter(|c| !c.text.text.trim().is_empty() || c.edit.is_some()).count(),
                "comment that is not sent",
                "comments that are not sent",
            ),
            count(usize::from(self.kept_pull().is_some()), "pull request that is not created", "pull requests that are not created"),
            count(usize::from(self.is_sending()), "write that is being sent", "writes that are being sent"),
            count(
                usize::from(self.keyring.flow.as_ref().is_some_and(|f| !f.token.is_empty())),
                "account that is not saved",
                "accounts that are not saved",
            ),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    pub fn may_leave(&mut self) -> bool {
        self.save_drafts();
        if let Some(flush) = &self.dash.flusher {
            flush();
        }
        self.leaving = !self.unsent().is_empty();
        !self.leaving
    }
}
