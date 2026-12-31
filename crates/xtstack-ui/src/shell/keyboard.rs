use rune::{Key, KeyEvent, Tx};

use crate::app::{App, Screen};
use crate::pull_requests::pr_filter_state::PR_SEARCH_KEY;
use crate::shell::notifications_state::BELL;
use crate::shell::project_scope_state::ALL_PROJECTS;
use crate::work_items::work_list_state::SEARCH_KEY;

const EDIT_KEYS: [&str; 7] =
    ["edit-remaining", "edit-estimate", "edit-start", "edit-finish", "edit-title", "description-edit", "criteria-edit"];

impl App {
    pub fn on_confirm_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        ev.key == Key::Enter && ev.mods.cmd && self.on_key(ev, tx)
    }

    /// The keys of the project tabs. All projects does not close, so Cmd+W closes the window there.
    fn on_tab_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let of = |plain: char, shifted: char| ev.mods.shift && (ev.is_command(plain) || ev.is_command(shifted));
        let turn = ev.key == Key::Tab && ev.mods.ctrl && !ev.mods.alt;
        if turn || of(']', '}') || of('[', '{') {
            self.step_tab(if turn { !ev.mods.shift } else { of(']', '}') });
        } else if ev.is_command('w') && !ev.mods.shift && self.tabs.active() != ALL_PROJECTS {
            self.close_active_tab();
        } else {
            return false;
        }
        self.focus_screen(tx);
        true
    }

    pub fn on_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let covered = self.has_dialog() || self.is_choosing() || self.switcher.is_open();
        // Without this, Cmd+W in a dialog of a project tab closes the window.
        if covered && ev.is_command('w') && self.tabs.active() != ALL_PROJECTS {
            return true;
        }
        if self.show_errors || self.show_keys || self.leaving || self.keyring.removing.is_some() || self.is_choosing() {
            return false;
        }
        if ev.key == Key::Enter && ev.mods.cmd {
            if let Some(form) = &self.create {
                if form.review.is_some() { self.confirm_create() } else { self.review_create() }
            } else if self.runs.start.is_some() {
                self.confirm_task(tx);
            } else if self.plan.is_some() {
                self.confirm_plan();
            } else if self.many.is_some() {
                self.plan_many();
            } else if self.split.is_some() {
                self.plan_split();
            } else if self.pulls.merge.is_some() {
                self.plan_merge();
            } else if self.has_pull_dialog() {
                self.plan_pull();
            } else if self.review.is_some() {
                self.send_review(tx);
            } else if self.submit.is_some() {
                self.confirm_submit();
            } else if self.delete.is_some() {
                self.confirm_delete();
            } else if self.screen == Screen::Accounts && self.keyring.flow.is_some() {
                self.flow_next(tx);
            } else if self.screen == Screen::PrReview && self.compose.is_some() {
                self.add_to_draft();
                tx.focus("diff", false);
            } else if self.screen == Screen::PrReview {
                self.open_submit();
            } else if self.screen == Screen::Query && !tx.focus_within("detail") {
                self.run_query();
            } else if matches!(self.screen, Screen::Work | Screen::Item | Screen::Sprint | Screen::Query) {
                if tx.focus_within("comment-new") {
                    self.plan_comment();
                    return true;
                }
                if tx.focus_within("comment-edit") {
                    self.plan_edit_comment();
                    return true;
                }
                self.writing_in = EDIT_KEYS.into_iter().find(|key| tx.focus_within(key));
                self.open_review();
            } else {
                return false;
            }
            return true;
        }
        if ev.is_command('k') && !ev.mods.shift {
            if self.palette.is_some() {
                self.close_palette(tx);
            } else if !self.has_dialog() {
                self.open_palette(tx);
            }
            return true;
        }
        if self.has_dialog() {
            return false;
        }
        if self.work_filter.open
            && ev.key == Key::Escape
            && self.open_menu.is_none()
            && !self.work_filter.assignee_pick.is_open()
            && !self.work_filter.tag_pick.is_open()
        {
            self.close_work_filter();
            return true;
        }
        if ev.is_command('p') && !ev.mods.shift {
            self.open_switcher(tx);
            return true;
        }
        if ev.is_command('t') && !ev.mods.shift {
            if !self.switcher.is_open() {
                self.open_switcher(tx);
            }
            return true;
        }
        if self.switcher.is_open() {
            return false;
        }
        if self.on_tab_key(ev, tx) {
            return true;
        }
        if ev.is_command('0') {
            self.choose_project(ALL_PROJECTS);
            self.focus_screen(tx);
            return true;
        }
        let reload = ev.key == Key::Function(5) && !(ev.mods.cmd || ev.mods.alt || ev.mods.ctrl || ev.mods.shift);
        if reload || ev.is_command('r') && !ev.mods.shift {
            self.sync_now();
            return true;
        }
        if self.open_menu == Some(BELL) && ev.key == Key::Escape {
            self.open_menu = None;
            tx.focus(BELL, true);
            return true;
        }
        if ev.is_command('n') && ev.mods.shift {
            self.flip_bell(tx);
            return true;
        }
        if ev.is_command('c') && ev.mods.shift {
            self.copy_link(tx);
            return true;
        }
        for (digit, screen) in [
            ('1', Screen::Home),
            ('2', Screen::Work),
            ('3', Screen::PrList),
            ('4', Screen::Sprint),
            ('5', Screen::Query),
            ('6', Screen::Board),
            ('7', Screen::Repos),
            ('8', Screen::Runs),
        ] {
            if ev.is_command(digit) {
                self.show(screen, tx);
                return true;
            }
        }
        let plain = !ev.mods.cmd && !ev.mods.alt && !ev.mods.ctrl && !tx.text_focused();
        if plain && ev.key == Key::Text("?".into()) {
            self.open_menu = None;
            self.show_keys = true;
            return true;
        }
        if plain && ev.key == Key::Text("x".into()) && matches!(self.screen, Screen::Work | Screen::Sprint | Screen::Query | Screen::PrList)
        {
            if self.screen == Screen::PrList {
                if let Some(key) = self.picked_pr() {
                    self.flip_pr_mark(&key);
                }
            } else if let Some(key) = self.selected.clone() {
                self.flip_mark(&key);
            }
            return true;
        }
        if self.screen == Screen::Accounts {
            return self.on_accounts_key(ev, tx);
        }
        if self.screen == Screen::Home {
            return self.on_home_key(ev, tx);
        }
        if self.screen == Screen::Sprint && self.on_board_key(ev, tx) {
            return true;
        }
        if self.screen == Screen::Item && self.on_item_key(ev, tx) {
            return true;
        }
        if plain && ev.key == Key::Text("/".into()) {
            match self.screen {
                Screen::Work => tx.focus(SEARCH_KEY, true),
                Screen::PrList => tx.focus(PR_SEARCH_KEY, true),
                Screen::Query => tx.focus("query-search", true),
                _ => return false,
            }
            return true;
        }
        if self.screen != Screen::PrReview {
            return false;
        }
        if ev.key == Key::Escape && self.compose.is_some() {
            self.keep_compose();
            tx.focus("diff", false);
            return true;
        }
        if self.on_review_key(ev, tx) || self.diff.key(ev, tx) {
            return true;
        }
        if ev.key == Key::Escape && self.open_menu.is_none() {
            self.go_back(tx);
            return true;
        }
        false
    }
}
