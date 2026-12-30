use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use rune::TextEdit;
use rune_kit::{TableState, TreeModel};
use xtstack_core::live::{Reply, Request};
use xtstack_core::model::{Project, QueryTree, SavedQuery};
use xtstack_core::store::LocalQuery;
use xtstack_core::wiql::{self, Clause, FIELDS, Op, Query, field};

use crate::grid;

use super::{App, Mode, Row};

pub type Saver = Arc<dyn Fn(&[LocalQuery]) -> Result<(), String> + Send + Sync>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueryNode {
    pub name: String,
    pub wiql: Option<String>,
    pub local: bool,
}

impl QueryNode {
    pub fn label(&self) -> &str {
        &self.name
    }
}

pub struct ClauseRow {
    pub or: bool,
    pub grouped: bool,
    pub field: String,
    pub op: Op,
    pub value: TextEdit,
}

pub struct Queries {
    pub place: Option<Project>,
    pub tree: TreeModel<QueryNode>,
    pub search: TextEdit,
    pub loading: bool,
    pub error: Option<String>,
    pub notes: Vec<String>,
    pub reader: String,
    pub locals: Vec<LocalQuery>,
    pub saver: Option<Saver>,
    pub name: TextEdit,
    pub clauses: Vec<ClauseRow>,
    pub as_tree: bool,
    pub columns: Vec<String>,
    order: Vec<(String, bool)>,
    pub text: TextEdit,
    pub show_text: bool,
    pub rows_open: bool,
    pub text_only: Option<String>,
    pub running: bool,
    pub run_error: Option<String>,
    pub ran: Option<String>,
    pub rows: Vec<Row>,
    pub found: usize,
    pub sort: Option<(String, bool)>,
    pub table: TableState,
    saved: QueryTree,
    members: Vec<(String, Option<String>)>,
    closed: BTreeSet<String>,
    wait_tree: Option<u32>,
    wait_run: Option<u32>,
}

impl Default for Queries {
    fn default() -> Queries {
        let mut queries = Queries {
            place: None,
            tree: TreeModel::new().key("query-tree"),
            search: TextEdit::new(""),
            loading: false,
            error: None,
            notes: Vec::new(),
            reader: String::new(),
            locals: Vec::new(),
            saver: None,
            name: TextEdit::new(""),
            clauses: Vec::new(),
            as_tree: false,
            columns: Vec::new(),
            order: Vec::new(),
            text: TextEdit::new(""),
            show_text: false,
            rows_open: true,
            text_only: None,
            running: false,
            run_error: None,
            ran: None,
            rows: Vec::new(),
            found: 0,
            sort: None,
            table: TableState::new(),
            saved: QueryTree::default(),
            members: Vec::new(),
            closed: BTreeSet::new(),
            wait_tree: None,
            wait_run: None,
        };
        queries.fill(starter());
        queries
    }
}

fn starter() -> Query {
    Query {
        tree: false,
        columns: grid::default_query_columns(),
        clauses: vec![
            Clause::new("System.TeamProject", Op::Is, "@Project"),
            Clause::new("System.AssignedTo", Op::Is, "@Me"),
            Clause::new("System.State", Op::NotIn, "Closed, Removed"),
        ],
        order: vec![("System.ChangedDate".into(), true)],
    }
}

impl Queries {
    fn fill(&mut self, query: Query) {
        self.text = TextEdit::new(query.to_text());
        self.take(query);
    }

    fn take(&mut self, query: Query) {
        self.clauses = query
            .clauses
            .into_iter()
            .map(|c| ClauseRow {
                or: c.or,
                grouped: c.grouped,
                field: c.field,
                op: c.op,
                value: TextEdit::new(c.value),
            })
            .collect();
        self.as_tree = query.tree;
        self.columns = query.columns;
        self.order = query.order;
        self.text_only = None;
        self.rows_open = true;
    }

    fn query(&self) -> Query {
        let clauses = self
            .clauses
            .iter()
            .enumerate()
            .map(|(i, c)| Clause {
                or: c.or && i > 0,
                grouped: c.grouped && i > 0,
                field: c.field.clone(),
                op: c.op,
                value: c.value.text.trim().to_owned(),
            })
            .collect();
        Query {
            tree: self.as_tree,
            columns: self.columns.clone(),
            clauses,
            order: self.order.clone(),
        }
    }

    pub fn rows_changed(&mut self) {
        self.text = TextEdit::new(self.query().to_text());
    }

    pub fn text_changed(&mut self) {
        match Query::parse(&self.text.text) {
            Ok(query) => self.take(query),
            Err(reason) => self.text_only = Some(reason),
        }
    }

    pub fn is_stale(&self) -> bool {
        self.ran
            .as_ref()
            .is_some_and(|text| *text != self.text.text)
    }

    pub fn set_field(&mut self, row: usize, reference: &str) {
        let Some(clause) = self.clauses.get_mut(row) else {
            return;
        };
        let allowed = Op::for_kind(field(reference).map_or(wiql::Kind::Text, |f| f.kind));
        clause.field = reference.to_owned();
        if !allowed.contains(&clause.op) {
            clause.op = allowed[0];
        }
        clause.value = TextEdit::new("");
        self.rows_changed();
    }

    pub fn set_op(&mut self, row: usize, op: Op) {
        if let Some(clause) = self.clauses.get_mut(row) {
            clause.op = op;
            self.rows_changed();
        }
    }

    pub fn set_value(&mut self, row: usize, value: &str) {
        if let Some(clause) = self.clauses.get_mut(row) {
            clause.value = TextEdit::new(value);
            self.rows_changed();
        }
    }

    pub fn toggle_or(&mut self, row: usize) {
        if let Some(clause) = self.clauses.get_mut(row) {
            clause.or = !clause.or;
            self.rows_changed();
        }
    }

    pub fn toggle_group(&mut self, row: usize) {
        if let Some(clause) = self.clauses.get_mut(row) {
            clause.grouped = !clause.grouped;
            self.rows_changed();
        }
    }

    pub fn add_clause(&mut self) {
        self.clauses.push(ClauseRow {
            or: false,
            grouped: false,
            field: "System.Title".into(),
            op: Op::Contains,
            value: TextEdit::new(""),
        });
        self.rows_changed();
    }

    pub fn remove_clause(&mut self, row: usize) {
        if row < self.clauses.len() {
            self.clauses.remove(row);
            if let Some(next) = self.clauses.get_mut(row).filter(|_| row == 0) {
                next.grouped = false;
            }
            self.rows_changed();
        }
    }

    pub fn set_tree(&mut self, tree: bool) {
        self.as_tree = tree;
        self.rows_changed();
    }

    pub fn toggle_column(&mut self, reference: &str) {
        if grid::is_identity(super::Screen::Query, reference) {
            return;
        }
        let mut columns = grid::effective_query_columns(&self.columns);
        if let Some(at) = columns
            .iter()
            .position(|c| c.eq_ignore_ascii_case(reference))
        {
            columns.remove(at);
        } else {
            let rank = |name: &str| {
                FIELDS
                    .iter()
                    .position(|f| f.reference.eq_ignore_ascii_case(name))
                    .unwrap_or(FIELDS.len())
            };
            let at = columns
                .iter()
                .position(|c| rank(c) > rank(reference))
                .unwrap_or(columns.len());
            columns.insert(at, reference.to_owned());
        }
        self.columns = columns;
        self.rows_changed();
    }

    pub fn empty_value(&self) -> Option<usize> {
        if self.text_only.is_some() {
            return None;
        }
        let needs = |c: &ClauseRow| c.op.takes_value() && !matches!(c.op, Op::Is | Op::IsNot);
        self.clauses
            .iter()
            .position(|c| needs(c) && c.value.text.trim().is_empty())
    }

    pub fn local_of(&self, name: &str) -> Option<usize> {
        let place = self.place.as_ref()?;
        self.locals.iter().position(|q| {
            q.name.eq_ignore_ascii_case(name.trim())
                && q.org.eq_ignore_ascii_case(&place.org)
                && q.project.eq_ignore_ascii_case(&place.project)
        })
    }

    pub fn fill_tree(&mut self) {
        let mut tree = TreeModel::new().key("query-tree");
        tree.insert_branch(
            None,
            "local",
            QueryNode {
                name: format!("On {}", crate::parts::machine()),
                wiql: None,
                local: true,
            },
        );
        if let Some(place) = &self.place {
            let here = |q: &&LocalQuery| {
                q.org.eq_ignore_ascii_case(&place.org)
                    && q.project.eq_ignore_ascii_case(&place.project)
            };
            for query in self.locals.iter().filter(here) {
                tree.insert(
                    Some("local"),
                    format!("local/{}", query.name),
                    QueryNode {
                        name: query.name.clone(),
                        wiql: Some(query.wiql.clone()),
                        local: true,
                    },
                );
            }
        }
        fn add(tree: &mut TreeModel<QueryNode>, parent: Option<&str>, node: &SavedQuery) {
            let id = format!("server/{}", node.id);
            let data = QueryNode {
                name: node.name.clone(),
                wiql: (!node.folder).then(|| node.wiql.clone()),
                local: false,
            };
            if node.folder {
                tree.insert_branch(parent, id.clone(), data);
                node.children
                    .iter()
                    .for_each(|child| add(tree, Some(&id), child));
            } else {
                tree.insert(parent, id, data);
            }
        }
        self.saved
            .roots
            .iter()
            .for_each(|root| add(&mut tree, None, root));
        tree.expand_all();
        self.tree = tree;
        self.filter_tree();
    }

    pub fn filter_tree(&mut self) {
        let wanted = self.search.text.trim().to_lowercase();
        if wanted.is_empty() {
            self.tree.clear_filter();
        } else {
            self.tree
                .filter(|node| node.wiql.is_some() && node.name.to_lowercase().contains(&wanted));
        }
    }
}

impl App {
    pub(super) fn reset_queries(&mut self) {
        let old = std::mem::take(&mut self.queries);
        self.queries = Queries {
            locals: old.locals,
            saver: old.saver,
            ..Queries::default()
        };
        if self.home == super::Screen::Query {
            self.open_queries();
        }
    }

    pub fn open_queries(&mut self) {
        let Some(place) = self.place() else { return };
        if self.queries.place.is_some() {
            return;
        }
        self.queries.place = Some(place.clone());
        self.queries.fill_tree();
        self.load_queries(place);
    }

    pub fn load_queries(&mut self, place: Project) {
        self.queries.loading = true;
        self.queries.error = None;
        let (ticket, ready) = self.send(Request::Queries { place });
        self.queries.wait_tree = Some(ticket);
        if let Some(reply) = ready {
            self.answer(ticket, reply);
        }
    }

    pub(super) fn receive_query(&mut self, ticket: u32, reply: Result<Reply, String>) {
        if self.queries.wait_tree == Some(ticket) {
            self.queries.wait_tree = None;
            self.queries.loading = false;
            match reply {
                Ok(Reply::Queries(mut tree)) => {
                    self.queries.notes = std::mem::take(&mut tree.notes);
                    self.queries.reader = std::mem::take(&mut tree.reader);
                    self.queries.saved = tree;
                    self.queries.fill_tree();
                }
                Ok(_) => {}
                Err(error) => self.queries.error = Some(error),
            }
        } else if self.queries.wait_run == Some(ticket) {
            self.queries.wait_run = None;
            self.queries.running = false;
            match reply {
                Ok(Reply::Items(set)) => {
                    let Some(place) = self.queries.place.clone() else {
                        return;
                    };
                    let key = |id: u32| super::key_of(&place.org, id);
                    self.queries.members = set
                        .rows
                        .iter()
                        .map(|(id, up)| (key(*id), up.map(key)))
                        .collect();
                    self.queries.reader = set.reader;
                    self.queries.notes = set.notes;
                    self.queries.closed.clear();
                    for item in set.items {
                        self.adopt(item);
                    }
                    self.leave_results();
                    self.queries.rows_open = false;
                    self.need_avatars();
                }
                Ok(_) => {}
                Err(error) => {
                    self.queries.members.clear();
                    self.leave_results();
                    self.queries.run_error = Some(error);
                    self.queries.rows_open = true;
                }
            }
        }
    }

    fn leave_results(&mut self) {
        if self.home == super::Screen::Query {
            self.park();
            self.selected = None;
        }
        self.queries.table = TableState::new();
        self.queries.sort = None;
        self.rebuild_results();
        self.apply_table_prefs(super::Screen::Query);
    }

    pub fn open_saved(&mut self, id: &str) {
        let Some(node) = self.queries.tree.get(id).cloned() else {
            return;
        };
        let Some(text) = node.wiql else { return };
        self.queries.name = TextEdit::new(node.name);
        self.queries.text = TextEdit::new(text);
        self.queries.text_changed();
        self.queries.table.reset_column_order();
        self.apply_table_prefs(super::Screen::Query);
        self.queries.show_text = self.queries.text_only.is_some();
        self.run_query();
    }

    pub fn new_query(&mut self) {
        self.queries.name = TextEdit::new("");
        self.queries.tree.clear_selection();
        self.queries.show_text = false;
        self.queries.fill(starter());
        self.queries.table.reset_column_order();
        self.apply_table_prefs(super::Screen::Query);
    }

    pub fn run_query(&mut self) {
        let Some(place) = self.queries.place.clone() else {
            return;
        };
        if self.queries.empty_value().is_some() {
            return;
        }
        self.open_menu = None;
        self.notice = None;
        self.queries.running = true;
        self.queries.run_error = None;
        let text = self.queries.text.text.clone();
        self.queries.ran = Some(text.clone());
        let team = self
            .board
            .place
            .as_ref()
            .filter(|p| p.org == place.org && p.project == place.project)
            .and(self.board.plan.team.clone());
        let (ticket, ready) = self.send(Request::Run { place, team, text });
        self.queries.wait_run = Some(ticket);
        if let Some(reply) = ready {
            self.answer(ticket, reply);
        }
    }

    pub fn save_query(&mut self) {
        let (Some(place), name) = (
            self.queries.place.clone(),
            self.queries.name.text.trim().to_owned(),
        ) else {
            return;
        };
        if name.is_empty() {
            return;
        }
        let made = LocalQuery {
            org: place.org,
            project: place.project,
            name: name.clone(),
            wiql: self.queries.text.text.clone(),
        };
        match self.queries.local_of(&name) {
            Some(at) => self.queries.locals[at] = made,
            None => self.queries.locals.push(made),
        }
        self.keep_locals(&format!(
            "Saved \u{201C}{name}\u{201D} on {}. Azure DevOps was not changed.",
            crate::parts::machine()
        ));
        self.queries.tree.select(&format!("local/{name}"));
    }

    pub fn forget_query(&mut self) {
        let Some(at) = self.queries.local_of(&self.queries.name.text) else {
            return;
        };
        let gone = self.queries.locals.remove(at);
        self.keep_locals(&format!(
            "Removed \u{201C}{}\u{201D} from {}. The rows are still here, so Save puts it back.",
            gone.name,
            crate::parts::machine()
        ));
    }

    fn keep_locals(&mut self, done: &str) {
        self.queries.fill_tree();
        self.notice = Some(match (&self.queries.saver, self.mode) {
            (Some(save), _) => save(&self.queries.locals)
                .err()
                .unwrap_or_else(|| done.to_owned()),
            (None, Mode::Demo) => "DEMO: kept in this window only. No file was written.".into(),
            (None, Mode::Live) => "The query was not saved: no folder is set.".into(),
        });
    }

    pub(super) fn rebuild_results(&mut self) {
        let members: Vec<(usize, Option<usize>)> = self
            .queries
            .members
            .iter()
            .filter(|(key, _)| !self.deleted.contains(key))
            .filter_map(|(key, up)| {
                Some((
                    self.index_of(key)?,
                    up.as_deref().and_then(|k| self.index_of(k)),
                ))
            })
            .collect();
        let mut below: HashMap<usize, Vec<usize>> = HashMap::new();
        let mut tops = Vec::new();
        for &(index, up) in &members {
            match up {
                Some(up) if up != index => below.entry(up).or_default().push(index),
                _ => tops.push(index),
            }
        }
        // Results default to the newest Changed date first; a table-column sort can override it.
        let (column, down) = self
            .queries
            .sort
            .clone()
            .unwrap_or_else(|| ("System.ChangedDate".to_owned(), true));
        let items = &self.items;
        let order = |a: &usize, b: &usize| {
            let order = wiql::compare(&items[*a], &items[*b], &column)
                .then_with(|| items[*a].id.cmp(&items[*b].id));
            if down { order.reverse() } else { order }
        };
        tops.sort_by(order);
        below
            .values_mut()
            .for_each(|children| children.sort_by(order));
        let mut rows = Vec::new();
        for top in tops {
            self.result_rows(top, 0, &below, &mut rows);
        }
        self.queries.found = members.iter().map(|m| m.0).collect::<BTreeSet<_>>().len();
        self.queries.rows = rows;
    }

    fn result_rows(
        &self,
        index: usize,
        depth: u32,
        below: &HashMap<usize, Vec<usize>>,
        rows: &mut Vec<Row>,
    ) {
        let children = below.get(&index).map(Vec::as_slice).unwrap_or_default();
        let open = !self.queries.closed.contains(&self.item_key(index));
        rows.push(Row {
            index,
            depth,
            open: (!children.is_empty()).then_some(open),
        });
        if open && depth < 8 {
            for &child in children {
                self.result_rows(child, depth + 1, below, rows);
            }
        }
    }

    pub fn toggle_result(&mut self, key: &str, open: bool) {
        if open {
            self.queries.closed.remove(key);
        } else {
            self.queries.closed.insert(key.to_owned());
        }
        self.rebuild_results();
    }

    pub fn sort_results(&mut self, column: &str, down: bool) {
        self.queries.sort = Some((column.to_owned(), down));
        self.rebuild_results();
    }

    pub fn value_choices(&self, reference: &str) -> Vec<String> {
        let macros: &[&str] = match reference {
            "System.AssignedTo" => &["@Me"],
            "System.IterationPath" => &["@CurrentIteration"],
            "System.TeamProject" => &["@Project"],
            r if field(r).is_some_and(|f| f.kind == wiql::Kind::Date) => {
                &["@Today", "@Today - 7", "@Today - 30", "@Today + 7"]
            }
            _ => &[],
        };
        let listed = !matches!(reference, "System.Id" | "System.Title" | "System.Tags")
            && !field(reference).is_some_and(|f| f.kind == wiql::Kind::Date);
        let mut found = BTreeSet::new();
        if let (true, Some(choice)) = (listed, self.current_project()) {
            found = self
                .items
                .iter()
                .filter(|i| choice.holds(&i.org, &i.project))
                .map(|i| wiql::value(i, reference))
                .filter(|v| !v.is_empty())
                .collect();
        }
        macros
            .iter()
            .map(|m| (*m).to_owned())
            .chain(found.into_iter().take(40))
            .collect()
    }
}
