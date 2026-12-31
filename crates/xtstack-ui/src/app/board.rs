use xtstack_core::dates::Day;
use xtstack_core::live::{Reply, Request};
use xtstack_core::model::{Project, Sprint, SprintPlan};
use rune::{Key, KeyEvent, Tx};

use super::{App, Mode, Row, missing_plan};
use crate::demo;
use rune_kit::TableState;
use std::collections::{BTreeSet, HashMap};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Totals {
    pub items: usize,
    pub remaining: f64,
    pub missing: usize,
}

pub struct Board {
    pub place: Option<Project>,
    pub plan: SprintPlan,
    pub sprint: Option<usize>,
    pub loading: bool,
    pub error: Option<String>,
    pub notes: Vec<String>,
    pub reader: String,
    pub taskboard: bool,
    pub everyone: bool,
    pub missing: bool,
    pub states: BTreeSet<String>,
    pub totals: Totals,
    pub rows: Vec<Row>,
    pub cards: Vec<usize>,
    pub over: Option<String>,
    pub table: TableState,
    pub sort: Option<(String, bool)>,
    members: Vec<(String, Option<String>)>,
    closed: BTreeSet<String>,
    wait: Option<u32>,
}

impl Default for Board {
    fn default() -> Self {
        Board {
            place: None,
            plan: SprintPlan::default(),
            sprint: None,
            loading: false,
            error: None,
            notes: Vec::new(),
            reader: String::new(),
            taskboard: false,
            everyone: true,
            missing: false,
            states: BTreeSet::new(),
            totals: Totals::default(),
            rows: Vec::new(),
            cards: Vec::new(),
            over: None,
            table: TableState::new(),
            sort: None,
            members: Vec::new(),
            closed: BTreeSet::new(),
            wait: None,
        }
    }
}

impl Board {
    pub fn waits_for(&self, ticket: u32) -> bool {
        self.wait == Some(ticket)
    }

    pub fn current(&self) -> Option<&Sprint> {
        self.plan.sprints.get(self.sprint?)
    }

    fn parent_of(&self, key: &str) -> Option<&str> {
        self.members.iter().find(|(k, _)| k == key).and_then(|(_, up)| up.as_deref())
    }
}

pub fn is_done(state: &str) -> bool {
    matches!(state, "Closed" | "Done" | "Completed" | "Removed")
}

fn days(sprint: &Sprint) -> (Option<Day>, Option<Day>) {
    let day = |text: &Option<String>| text.as_deref().and_then(Day::from_iso);
    (day(&sprint.start), day(&sprint.finish))
}

fn current_sprint(sprints: &[Sprint], today: Day) -> Option<usize> {
    let inside = sprints.iter().rposition(|s| matches!(days(s), (Some(a), Some(b)) if a <= today && today <= b));
    let started = || sprints.iter().rposition(|s| days(s).0.is_some_and(|a| a <= today));
    inside.or_else(started).or(if sprints.is_empty() { None } else { Some(0) })
}

impl App {
    pub(super) fn send(&mut self, request: Request) -> (u32, Option<Result<Reply, String>>) {
        let ready = match (&self.asker, self.mode) {
            (Some(_), _) => None,
            (None, Mode::Demo) => Some(demo::answer(&self.items[..self.listed], self.today, &request)),
            (None, Mode::Live) => Some(Err("No loader for this screen.".into())),
        };
        (self.ask(request), ready)
    }

    fn send_board(&mut self, request: Request) {
        self.board.loading = true;
        self.board.error = None;
        let (ticket, ready) = self.send(request);
        self.board.wait = Some(ticket);
        if let Some(reply) = ready {
            self.answer(ticket, reply);
        }
    }

    pub(super) fn reset_board(&mut self) {
        let old = std::mem::take(&mut self.board);
        self.board = Board { taskboard: old.taskboard, ..Board::default() };
        if self.home == super::Screen::Sprint {
            self.open_board();
        }
    }

    pub fn open_board(&mut self) {
        let Some(place) = self.place() else { return };
        if self.board.place.is_none() {
            self.board.place = Some(place.clone());
            self.send_board(Request::Sprints { place, team: None });
        }
    }

    pub fn reload_board(&mut self) {
        let Some(place) = self.board.place.clone() else { return };
        self.send_board(Request::Sprints { place, team: self.board.plan.team.clone() });
    }

    pub fn choose_team(&mut self, team: String) {
        self.open_menu = None;
        let Some(place) = self.board.place.clone() else { return };
        self.clear_members();
        self.send_board(Request::Sprints { place, team: Some(team) });
    }

    fn clear_members(&mut self) {
        self.leave_selection();
        self.board.members.clear();
        self.fresh_table(super::Screen::Sprint);
        self.rebuild_board();
    }

    fn leave_selection(&mut self) {
        if self.home != super::Screen::Sprint {
            return;
        }
        self.park();
        self.selected = None;
    }

    pub fn choose_sprint(&mut self, index: usize) {
        self.open_menu = None;
        let (Some(place), Some(sprint)) = (self.board.place.clone(), self.board.plan.sprints.get(index).cloned()) else { return };
        if self.board.sprint != Some(index) {
            self.clear_members();
        }
        self.board.sprint = Some(index);
        self.send_board(Request::SprintItems { place, team: self.board.plan.team.clone(), sprint });
    }

    pub fn can_step_sprint(&self, forward: bool) -> bool {
        self.board.sprint.is_some_and(|at| if forward { at + 1 < self.board.plan.sprints.len() } else { at > 0 })
    }

    pub fn step_sprint(&mut self, forward: bool) {
        if let (true, Some(at)) = (self.can_step_sprint(forward), self.board.sprint) {
            self.choose_sprint(if forward { at + 1 } else { at - 1 });
        }
    }

    pub(super) fn receive_board(&mut self, reply: Result<Reply, String>) {
        self.board.wait = None;
        self.board.loading = false;
        match reply {
            Ok(Reply::Sprints(mut plan)) => {
                plan.sprints.sort_by(|a, b| (a.start.is_none(), &a.start, &a.name).cmp(&(b.start.is_none(), &b.start, &b.name)));
                let kept = self.board.current().map(|s| s.id.clone()).and_then(|id| plan.sprints.iter().position(|s| s.id == id));
                self.board.notes = plan.notes.clone();
                self.board.reader.clone_from(&plan.reader);
                self.board.sprint = kept.or_else(|| current_sprint(&plan.sprints, self.today));
                self.board.plan = plan;
                if let Some(index) = self.board.sprint {
                    self.choose_sprint(index);
                }
            }
            Ok(Reply::Items(set)) => {
                let Some(place) = self.board.place.clone() else { return };
                let key = |id: u32| super::key_of(&place.org, id);
                self.board.members = set.rows.iter().map(|(id, up)| (key(*id), up.map(key))).collect();
                self.board.reader = set.reader;
                self.board.notes.extend(set.notes);
                for item in set.items {
                    self.adopt(item);
                }
                self.rebuild_board();
                self.need_avatars();
            }
            Ok(Reply::Queries(_)) => {}
            Err(error) => {
                self.board.error = Some(error);
                self.board.totals = Totals::default();
                self.board.rows.clear();
                self.board.cards.clear();
                self.board.over = None;
            }
        }
    }

    pub(super) fn rebuild_board(&mut self) {
        let members: Vec<(usize, Option<usize>)> = self
            .board
            .members
            .iter()
            .filter(|(key, _)| !self.deleted.contains(key))
            .filter_map(|(key, up)| Some((self.index_of(key)?, up.as_deref().and_then(|k| self.index_of(k)))))
            .filter(|&(index, _)| self.items[index].state != "Removed")
            .collect();
        let present: BTreeSet<usize> = members.iter().map(|m| m.0).collect();
        let mut below: HashMap<usize, Vec<usize>> = HashMap::new();
        let mut tops = Vec::new();
        for &(index, up) in &members {
            match up.filter(|up| present.contains(up) && *up != index) {
                Some(up) => below.entry(up).or_default().push(index),
                None => tops.push(index),
            }
        }
        // Newest changed first at every nesting level; children stay under their parent.
        let items = &self.items;
        let newest = |a: &usize, b: &usize| {
            let at = |index: usize| xtstack_core::dates::millis(&items[index].changed).unwrap_or_default();
            at(*b)
                .cmp(&at(*a))
                .then_with(|| items[*a].id.cmp(&items[*b].id))
                .then_with(|| items[*a].org.cmp(&items[*b].org))
        };
        // A column sort orders the stories, and the tasks inside each story.
        let sort = self.board.sort.clone();
        let order = |a: &usize, b: &usize| match &sort {
            Some((column, down)) => {
                let order = xtstack_core::wiql::compare(&items[*a], &items[*b], column);
                (if *down { order.reverse() } else { order }).then_with(|| newest(a, b))
            }
            None => newest(a, b),
        };
        tops.sort_by(order);
        below.values_mut().for_each(|children| children.sort_by(order));
        let path = self.board.current().map(|s| s.path.clone());
        let wanted = |index: usize| {
            let item = &self.items[index];
            path.as_ref().is_none_or(|p| item.iteration.is_empty() || *p == item.iteration)
                && (!self.board.missing || !is_done(&item.state) && missing_plan(item))
        };
        let mut totals = Totals::default();
        let mut rows = Vec::new();
        let mut cards = Vec::new();
        for &top in &tops {
            self.board_rows(top, 0, &below, &wanted, &mut rows, &mut cards);
        }
        for index in present.iter().copied().filter(|&i| wanted(i)) {
            let item = &self.items[index];
            totals.items += 1;
            if !is_done(&item.state) {
                totals.remaining += item.remaining_work.map_or(0.0, |h| h.get());
                totals.missing += usize::from(missing_plan(item));
            }
        }
        // The board's column cards are ordered by their own latest change as well.
        cards.sort_by(newest);
        self.board.totals = totals;
        self.board.rows = rows;
        self.board.cards = cards;
    }

    fn board_rows(&self, index: usize, depth: u32, below: &HashMap<usize, Vec<usize>>, wanted: &dyn Fn(usize) -> bool, rows: &mut Vec<Row>, cards: &mut Vec<usize>) -> bool {
        let children = below.get(&index).map(Vec::as_slice).unwrap_or_default();
        let closed = self.board.closed.contains(&self.item_key(index));
        let at = rows.len();
        rows.push(Row { index, depth, open: None });
        let mut inside = false;
        if depth < 8 {
            for &child in children {
                inside |= self.board_rows(child, depth + 1, below, wanted, rows, cards);
            }
        }
        let mine = wanted(index);
        if !mine && !inside {
            rows.truncate(at);
            return false;
        }
        if inside {
            rows[at].open = Some(!closed);
            if closed {
                rows.truncate(at + 1);
            }
        }
        if mine && (children.is_empty() || self.items[index].kind == "Task") {
            cards.push(index);
        }
        true
    }

    pub fn sort_board(&mut self, column: &str, down: bool) {
        self.board.sort = Some((column.to_owned(), down));
        self.rebuild_board();
    }

    pub fn toggle_row(&mut self, key: &str, open: bool) {
        if open {
            self.board.closed.remove(key);
        } else {
            self.board.closed.insert(key.to_owned());
        }
        self.rebuild_board();
    }

    pub fn toggle_all_rows(&mut self) {
        if self.board.closed.is_empty() {
            self.board.closed = self.board.rows.iter().filter(|r| r.open.is_some()).map(|r| self.item_key(r.index)).collect();
        } else {
            self.board.closed.clear();
        }
        self.rebuild_board();
    }

    pub fn set_everyone(&mut self, _everyone: bool) {
        self.board.everyone = true;
        self.rebuild_board();
    }

    pub fn toggle_board_state(&mut self, state: &str) {
        if !self.board.states.remove(state) {
            self.board.states.insert(state.to_owned());
        }
    }

    pub fn board_lanes(&self) -> Vec<String> {
        let all = self.board_columns();
        if self.board.states.is_empty() {
            all.into_iter().filter(|state| !self.column_cards(state).is_empty()).collect()
        } else {
            all.into_iter().filter(|state| self.board.states.contains(state)).collect()
        }
    }

    pub fn toggle_board_missing(&mut self) {
        self.board.missing = !self.board.missing;
        self.rebuild_board();
    }

    pub fn board_dates(&self) -> Option<(String, String)> {
        let (start, finish) = days(self.board.current()?);
        let (start, finish) = (start?, finish?);
        let left = if self.today > finish {
            "finished".to_owned()
        } else if self.today < start {
            match start.since(self.today) {
                1 => "starts tomorrow".to_owned(),
                n => format!("starts in {n} days"),
            }
        } else {
            match self.today.work_days_to(finish) {
                1 => "1 work day left".to_owned(),
                n => format!("{n} work days left"),
            }
        };
        let short = |day: Day| super::short_time(&day.to_string());
        Some((format!("{} \u{2013} {}", short(start), short(finish)), left))
    }

    pub fn board_columns(&self) -> Vec<String> {
        const ORDER: [&str; 4] = ["Proposed", "InProgress", "Resolved", "Completed"];
        let on_cards: BTreeSet<&str> = self.board.cards.iter().map(|&i| self.items[i].kind.as_str()).collect();
        let mut found: Vec<(usize, String)> = Vec::new();
        for (name, category) in self.board.plan.kinds.iter().filter(|k| on_cards.contains(k.kind.as_str())).flat_map(|k| &k.states) {
            if let Some(rank) = ORDER.iter().position(|c| c == category)
                && !found.iter().any(|(_, n)| n == name)
            {
                found.push((rank, name.clone()));
            }
        }
        for &index in &self.board.cards {
            let state = self.shown_state(index);
            if !found.iter().any(|(_, n)| n == state) {
                let rank = match state {
                    "New" | "To Do" | "Proposed" | "Approved" => 0,
                    "Resolved" => 2,
                    s if is_done(s) => 3,
                    _ => 1,
                };
                found.push((rank, state.to_owned()));
            }
        }
        found.sort_by_key(|f| f.0);
        found.into_iter().map(|f| f.1).collect()
    }

    pub fn column_cards(&self, state: &str) -> Vec<usize> {
        self.board.cards.iter().copied().filter(|&i| self.shown_state(i) == state).collect()
    }

    pub fn card_parent(&self, index: usize) -> Option<usize> {
        self.index_of(self.board.parent_of(&self.item_key(index))?)
    }

    pub fn can_move(&self, index: usize, state: &str) -> bool {
        let item = &self.items[index];
        self.can_write() && (item.state == state || self.next_states(index).iter().any(|s| s == state))
    }

    pub fn move_card(&mut self, index: usize, state: &str) {
        self.board.over = None;
        if self.shown_state(index) == state {
            return;
        }
        if !self.can_write() {
            self.notice = Some("This data is read-only. The card did not move.".into());
            return;
        }
        let (kind, saved) = (self.items[index].kind.clone(), self.items[index].state.clone());
        if !self.knows_states(index) {
            self.need_item_choices(index);
            self.notice = Some(self.states_problem(index).map_or("The allowed states are not read yet. Move the card again in a moment.".into(), |e| format!("The allowed states were not read: {e}")));
            return;
        }
        if !self.can_move(index, state) {
            let allowed: Vec<String> = self.next_states(index).into_iter().filter(|s| *s != saved).collect();
            self.notice = Some(format!("A {kind} cannot go from {saved} to {state}. It can go to {}.", allowed.join(" or ")));
            return;
        }
        self.select_item(index);
        if let Some(draft) = &mut self.draft {
            draft.state = state.to_owned();
        }
    }

    fn step_card(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(index) = self.selected_index() else { return false };
        let columns = self.board_columns();
        let Some(at) = columns.iter().position(|c| c == self.shown_state(index)) else { return false };
        let forward = matches!(ev.key, Key::Right | Key::Down);
        if ev.mods.shift && matches!(ev.key, Key::Left | Key::Right) {
            let ahead: Vec<&String> = if forward { columns[at + 1..].iter().collect() } else { columns[..at].iter().rev().collect() };
            if let Some(state) = ahead.into_iter().find(|s| self.can_move(index, s)).cloned() {
                self.move_card(index, &state);
                tx.focus(format!("card-{}", self.item_key(index)), true);
            }
            return true;
        }
        let cards = self.column_cards(&columns[at]);
        let row = cards.iter().position(|&i| i == index).unwrap_or(0);
        let next = match ev.key {
            Key::Down => cards.get(row + 1).copied(),
            Key::Up => row.checked_sub(1).and_then(|r| cards.get(r).copied()),
            Key::Left | Key::Right => {
                let ahead: Vec<&String> = if forward { columns[at + 1..].iter().collect() } else { columns[..at].iter().rev().collect() };
                ahead.into_iter().map(|c| self.column_cards(c)).find(|c| !c.is_empty()).map(|c| c[row.min(c.len() - 1)])
            }
            _ => return false,
        };
        if let Some(next) = next {
            self.select_item(next);
            tx.focus(format!("card-{}", self.item_key(next)), true);
        }
        true
    }

    pub(super) fn on_board_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if tx.text_focused() || ev.mods.alt || ev.mods.ctrl || ev.mods.cmd {
            return false;
        }
        match &ev.key {
            Key::Text(t) if t == "[" => self.step_sprint(false),
            Key::Text(t) if t == "]" => self.step_sprint(true),
            Key::Text(t) if t == "b" => {
                self.board.taskboard = !self.board.taskboard;
                self.focus_screen(tx);
            }
            Key::Text(t) if t == "a" => self.start_new_item(tx),
            Key::Enter if self.board.taskboard => {
                if let Some(index) = self.selected_index() {
                    self.open_item(index);
                    self.focus_screen(tx);
                }
            }
            Key::Left | Key::Right | Key::Up | Key::Down if self.board.taskboard => return self.step_card(ev, tx),
            _ => return false,
        }
        true
    }
}
