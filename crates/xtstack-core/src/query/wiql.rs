use std::cmp::Ordering;

use crate::dates::Day;
use crate::model::WorkItem;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Text,
    Choice,
    Person,
    Path,
    Number,
    Date,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldDef {
    pub label: &'static str,
    pub reference: &'static str,
    pub kind: Kind,
}

const fn def(label: &'static str, reference: &'static str, kind: Kind) -> FieldDef {
    FieldDef { label, reference, kind }
}

pub const FIELDS: [FieldDef; 16] = [
    def("ID", "System.Id", Kind::Number),
    def("Type", "System.WorkItemType", Kind::Choice),
    def("Title", "System.Title", Kind::Text),
    def("State", "System.State", Kind::Choice),
    def("Assigned to", "System.AssignedTo", Kind::Person),
    def("Project", "System.TeamProject", Kind::Choice),
    def("Sprint", "System.IterationPath", Kind::Path),
    def("Area", "System.AreaPath", Kind::Path),
    def("Tags", "System.Tags", Kind::Text),
    def("Priority", "Microsoft.VSTS.Common.Priority", Kind::Number),
    def("Remaining", "Microsoft.VSTS.Scheduling.RemainingWork", Kind::Number),
    def("Estimate", "Microsoft.VSTS.Scheduling.OriginalEstimate", Kind::Number),
    def("Start date", "Microsoft.VSTS.Scheduling.StartDate", Kind::Date),
    def("Finish date", "Microsoft.VSTS.Scheduling.FinishDate", Kind::Date),
    def("Changed", "System.ChangedDate", Kind::Date),
    def("Created", "System.CreatedDate", Kind::Date),
];

pub fn field(reference: &str) -> Option<&'static FieldDef> {
    FIELDS.iter().find(|f| f.reference.eq_ignore_ascii_case(reference))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Is,
    IsNot,
    Contains,
    NotContains,
    Under,
    NotUnder,
    In,
    NotIn,
    Greater,
    AtLeast,
    Less,
    AtMost,
    Empty,
    NotEmpty,
}

const OPS: [(Op, &str, &str); 14] = [
    (Op::Is, "=", "is"),
    (Op::IsNot, "<>", "is not"),
    (Op::Contains, "CONTAINS", "contains"),
    (Op::NotContains, "NOT CONTAINS", "does not contain"),
    (Op::Under, "UNDER", "under"),
    (Op::NotUnder, "NOT UNDER", "not under"),
    (Op::In, "IN", "in list"),
    (Op::NotIn, "NOT IN", "not in list"),
    (Op::Greater, ">", ">"),
    (Op::AtLeast, ">=", ">="),
    (Op::Less, "<", "<"),
    (Op::AtMost, "<=", "<="),
    (Op::Empty, "IS EMPTY", "is empty"),
    (Op::NotEmpty, "IS NOT EMPTY", "is not empty"),
];

impl Op {
    pub fn label(self) -> &'static str {
        OPS.iter().find(|o| o.0 == self).map_or("", |o| o.2)
    }

    fn text(self) -> &'static str {
        OPS.iter().find(|o| o.0 == self).map_or("", |o| o.1)
    }

    pub fn takes_value(self) -> bool {
        !matches!(self, Op::Empty | Op::NotEmpty)
    }

    pub fn for_kind(kind: Kind) -> &'static [Op] {
        match kind {
            Kind::Text => &[Op::Contains, Op::NotContains, Op::Is, Op::IsNot],
            Kind::Choice => &[Op::Is, Op::IsNot, Op::In, Op::NotIn],
            Kind::Person => &[Op::Is, Op::IsNot, Op::In, Op::NotIn],
            Kind::Path => &[Op::Under, Op::NotUnder, Op::Is, Op::IsNot],
            Kind::Number | Kind::Date => &[Op::Is, Op::IsNot, Op::Greater, Op::AtLeast, Op::Less, Op::AtMost],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clause {
    pub or: bool,
    pub grouped: bool,
    pub field: String,
    pub op: Op,
    pub value: String,
}

impl Clause {
    pub fn new(field: &str, op: Op, value: &str) -> Clause {
        Clause { or: false, grouped: false, field: field.into(), op, value: value.into() }
    }

    fn text(&self, prefix: &str) -> String {
        let kind = field(&self.field).map_or(Kind::Text, |f| f.kind);
        let head = format!("{prefix}[{}] {}", self.field, self.op.text());
        match self.op {
            Op::Empty | Op::NotEmpty => head,
            Op::In | Op::NotIn => {
                let list: Vec<String> = self.value.split(',').map(|v| literal(v.trim(), kind)).collect();
                format!("{head} ({})", list.join(", "))
            }
            _ => format!("{head} {}", literal(self.value.trim(), kind)),
        }
    }
}

fn literal(value: &str, kind: Kind) -> String {
    let plain = value.starts_with('@') || kind == Kind::Number && value.parse::<f64>().is_ok();
    if plain { value.to_owned() } else { format!("'{}'", value.replace('\'', "''")) }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Query {
    pub tree: bool,
    pub columns: Vec<String>,
    pub clauses: Vec<Clause>,
    pub order: Vec<(String, bool)>,
}

const CHILDREN: &str = "System.LinkTypes.Hierarchy-Forward";

impl Query {
    pub fn to_text(&self) -> String {
        let columns: Vec<String> = self.columns.iter().map(|c| format!("[{c}]")).collect();
        let prefix = if self.tree { "[Source]." } else { "" };
        let mut filter = String::new();
        for (i, clause) in self.clauses.iter().enumerate() {
            let opens = !clause.grouped && self.clauses.get(i + 1).is_some_and(|next| next.grouped);
            let closes = clause.grouped && !self.clauses.get(i + 1).is_some_and(|next| next.grouped);
            if i > 0 {
                filter.push_str(if clause.or { "\n    OR " } else { "\n    AND " });
            }
            if opens {
                filter.push('(');
            }
            filter.push_str(&clause.text(prefix));
            if closes {
                filter.push(')');
            }
        }
        let mut out = format!("SELECT {}\nFROM {}", columns.join(", "), if self.tree { "workitemLinks" } else { "workitems" });
        if self.tree {
            let source = if filter.is_empty() { "[Source].[System.WorkItemType] <> ''".to_owned() } else { filter };
            out.push_str(&format!(
                "\nWHERE ({source})\n    AND ([System.Links.LinkType] = '{CHILDREN}')\n    AND ([Target].[System.WorkItemType] <> '')"
            ));
        } else if !filter.is_empty() {
            out.push_str(&format!("\nWHERE {filter}"));
        }
        if !self.order.is_empty() {
            let order: Vec<String> =
                self.order.iter().map(|(f, down)| format!("{prefix}[{f}]{}", if *down { " DESC" } else { "" })).collect();
            out.push_str(&format!("\nORDER BY {}", order.join(", ")));
        }
        if self.tree {
            out.push_str("\nMODE (Recursive)");
        }
        out
    }

    pub fn parse(text: &str) -> Result<Query, String> {
        Parser { tokens: tokens(text)?, at: 0 }.query()
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Word(String),
    Name(String),
    Text(String),
    Macro(String),
    Sign(String),
}

fn tokens(text: &str) -> Result<Vec<Token>, String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    let quoted = |start: usize| -> Result<(String, usize), String> {
        let mark = chars[start];
        let mut value = String::new();
        let mut i = start + 1;
        while let Some(&c) = chars.get(i) {
            if c != mark {
                value.push(c);
                i += 1;
            } else if chars.get(i + 1) == Some(&mark) {
                value.push(mark);
                i += 2;
            } else {
                return Ok((value, i + 1));
            }
        }
        Err("A quote is not closed.".into())
    };
    let run = |start: usize, ok: &dyn Fn(char) -> bool| chars[start..].iter().take_while(|c| ok(**c)).count() + start;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
        } else if c == '[' {
            let end = run(i, &|c| c != ']');
            if end >= chars.len() {
                return Err("A [ is not closed.".into());
            }
            out.push(Token::Name(chars[i + 1..end].iter().collect::<String>().trim().to_owned()));
            i = end + 1;
        } else if c == '\'' || c == '"' {
            let (value, end) = quoted(i)?;
            out.push(Token::Text(value));
            i = end;
        } else if c == '@' {
            let mut end = run(i + 1, &|c| c.is_alphanumeric());
            let mut value: String = chars[i..end].iter().collect();
            if chars.get(end) == Some(&'(') {
                let close = run(end, &|c| c != ')');
                if close >= chars.len() {
                    return Err("A ( is not closed.".into());
                }
                value.extend(&chars[end..=close]);
                end = close + 1;
            }
            let sign = run(end, &|c| c == ' ');
            if matches!(chars.get(sign), Some('+' | '-')) {
                let digits = run(sign + 1, &|c| c == ' ');
                let stop = run(digits, &|c| c.is_ascii_digit());
                if stop > digits {
                    value.push_str(&format!(" {} {}", chars[sign], chars[digits..stop].iter().collect::<String>()));
                    end = stop;
                }
            }
            out.push(Token::Macro(value));
            i = end;
        } else if c.is_alphanumeric() || c == '-' || c == '_' {
            let end = run(i, &|c| c.is_alphanumeric() || "-_.".contains(c));
            out.push(Token::Word(chars[i..end].iter().collect()));
            i = end;
        } else {
            let two: String = chars[i..chars.len().min(i + 2)].iter().collect();
            let sign = if ["<>", ">=", "<=", "!="].contains(&two.as_str()) { two } else { c.to_string() };
            if !["<>", ">=", "<=", "!=", "=", "<", ">", "(", ")", ",", "."].contains(&sign.as_str()) {
                return Err(format!("The character {sign} is not known."));
            }
            i += sign.chars().count();
            out.push(Token::Sign(sign));
        }
    }
    Ok(out)
}

enum Node {
    One(String, Clause),
    Many(Vec<(bool, Node)>),
}

struct Parser {
    tokens: Vec<Token>,
    at: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.at)
    }

    fn next(&mut self) -> Option<Token> {
        self.at += 1;
        self.tokens.get(self.at - 1).cloned()
    }

    fn word(&mut self, want: &str) -> bool {
        let found = matches!(self.peek(), Some(Token::Word(w)) if w.eq_ignore_ascii_case(want));
        self.at += usize::from(found);
        found
    }

    fn sign(&mut self, want: &str) -> bool {
        let found = matches!(self.peek(), Some(Token::Sign(s)) if s == want);
        self.at += usize::from(found);
        found
    }

    fn name(&mut self) -> Result<(String, String), String> {
        let first = match self.next() {
            Some(Token::Name(name) | Token::Word(name)) => name,
            _ => return Err("A field name is missing.".into()),
        };
        if self.sign(".") {
            return match self.next() {
                Some(Token::Name(name)) => Ok((first.to_lowercase(), name)),
                _ => Err("A field name is missing after the dot.".into()),
            };
        }
        Ok((String::new(), first))
    }

    fn query(mut self) -> Result<Query, String> {
        if !self.word("select") {
            return Err("The text must start with SELECT.".into());
        }
        let mut columns = Vec::new();
        loop {
            columns.push(known(self.name()?.1));
            if !self.sign(",") {
                break;
            }
        }
        if !self.word("from") {
            return Err("FROM is missing.".into());
        }
        let links = match self.next() {
            Some(Token::Word(w)) if w.eq_ignore_ascii_case("workitems") => false,
            Some(Token::Word(w)) if w.eq_ignore_ascii_case("workitemlinks") => true,
            _ => return Err("FROM must name WorkItems or WorkItemLinks.".into()),
        };
        let nodes = if self.word("where") { self.nodes()? } else { Vec::new() };
        let mut order = Vec::new();
        if self.word("order") {
            if !self.word("by") {
                return Err("BY is missing after ORDER.".into());
            }
            loop {
                let name = known(self.name()?.1);
                let down = self.word("desc");
                if !down {
                    self.word("asc");
                }
                order.push((name, down));
                if !self.sign(",") {
                    break;
                }
            }
        }
        if self.word("mode") {
            let ok = self.sign("(") && self.word("recursive") && self.sign(")");
            if !ok || !links {
                return Err("Only the tree mode (Recursive) can show as rows.".into());
            }
        } else if links {
            return Err("Only the tree mode (Recursive) can show as rows.".into());
        }
        if self.peek().is_some() {
            return Err("The end of the text is not known.".into());
        }
        let clauses = if links { flat(source(nodes)?)? } else { flat(nodes)? };
        Ok(Query { tree: links, columns, clauses, order })
    }

    fn nodes(&mut self) -> Result<Vec<(bool, Node)>, String> {
        let mut out = vec![(false, self.node()?)];
        loop {
            let or = if self.word("and") {
                false
            } else if self.word("or") {
                true
            } else {
                return Ok(out);
            };
            out.push((or, self.node()?));
        }
    }

    fn node(&mut self) -> Result<Node, String> {
        if self.sign("(") {
            let inner = self.nodes()?;
            if !self.sign(")") {
                return Err("A ) is missing.".into());
            }
            return Ok(Node::Many(inner));
        }
        let (scope, name) = self.name()?;
        let op = self.op()?;
        let value = match op {
            Op::Empty | Op::NotEmpty => String::new(),
            Op::In | Op::NotIn => {
                if !self.sign("(") {
                    return Err("A list needs ( and ).".into());
                }
                let mut list = Vec::new();
                loop {
                    list.push(self.value()?);
                    if !self.sign(",") {
                        break;
                    }
                }
                if !self.sign(")") {
                    return Err("A ) is missing.".into());
                }
                list.join(", ")
            }
            _ => self.value()?,
        };
        Ok(Node::One(scope, Clause { or: false, grouped: false, field: known(name), op, value }))
    }

    fn op(&mut self) -> Result<Op, String> {
        let not = self.word("not");
        let found = if self.word("contains") {
            let words = self.word("words");
            if words {
                return Err("CONTAINS WORDS cannot show as a row.".into());
            }
            if not { Op::NotContains } else { Op::Contains }
        } else if self.word("under") {
            if not { Op::NotUnder } else { Op::Under }
        } else if self.word("in") {
            if self.word("group") {
                return Err("IN GROUP cannot show as a row.".into());
            }
            if not { Op::NotIn } else { Op::In }
        } else if not {
            return Err("The operator after NOT is not known.".into());
        } else if self.word("is") {
            let not = self.word("not");
            if !self.word("empty") {
                return Err("IS needs EMPTY or NOT EMPTY.".into());
            }
            if not { Op::NotEmpty } else { Op::Empty }
        } else {
            match self.next() {
                Some(Token::Sign(s)) => match s.as_str() {
                    "=" => Op::Is,
                    "<>" | "!=" => Op::IsNot,
                    ">" => Op::Greater,
                    ">=" => Op::AtLeast,
                    "<" => Op::Less,
                    "<=" => Op::AtMost,
                    _ => return Err("An operator is missing.".into()),
                },
                Some(Token::Word(w)) => return Err(format!("The operator {} cannot show as a row.", w.to_uppercase())),
                _ => return Err("An operator is missing.".into()),
            }
        };
        Ok(found)
    }

    fn value(&mut self) -> Result<String, String> {
        match self.next() {
            Some(Token::Text(value) | Token::Word(value) | Token::Macro(value)) => Ok(value),
            Some(Token::Name(_)) => Err("A comparison of two fields cannot show as a row.".into()),
            _ => Err("A value is missing.".into()),
        }
    }
}

fn known(name: String) -> String {
    field(&name).map_or(name, |f| f.reference.to_owned())
}

fn source(nodes: Vec<(bool, Node)>) -> Result<Vec<(bool, Node)>, String> {
    let mut out = Vec::new();
    for (or, node) in nodes {
        if or {
            return Err("Links joined with OR cannot show as rows.".into());
        }
        let mut scopes = Vec::new();
        collect(&node, &mut scopes);
        if scopes.iter().all(|(scope, _)| *scope == "source") {
            match node {
                Node::Many(inner) if out.is_empty() => out.extend(inner),
                node => out.push((false, node)),
            }
        } else if scopes.iter().all(|(scope, clause)| scope.is_empty() && clause.field.eq_ignore_ascii_case("System.Links.LinkType")) {
            if !scopes.iter().all(|(_, clause)| clause.op == Op::Is && clause.value.eq_ignore_ascii_case(CHILDREN)) {
                return Err("Only parent and child links can show as rows.".into());
            }
        } else if !scopes.iter().all(|(scope, clause)| *scope == "target" && clause.op == Op::IsNot && clause.value.is_empty()) {
            return Err("Conditions on linked items cannot show as rows.".into());
        }
    }
    if let [(_, Node::One(_, only))] = out.as_slice()
        && only.op == Op::IsNot
        && only.value.is_empty()
    {
        out.clear();
    }
    Ok(out)
}

fn collect<'n>(node: &'n Node, out: &mut Vec<(&'n str, &'n Clause)>) {
    match node {
        Node::One(scope, clause) => out.push((scope, clause)),
        Node::Many(inner) => inner.iter().for_each(|(_, node)| collect(node, out)),
    }
}

fn single(node: Node) -> Node {
    match node {
        Node::Many(mut inner) if inner.len() == 1 => single(inner.remove(0).1),
        node => node,
    }
}

fn flat(nodes: Vec<(bool, Node)>) -> Result<Vec<Clause>, String> {
    if nodes.len() == 1 && matches!(nodes[0].1, Node::Many(_)) {
        let Some((_, Node::Many(inner))) = nodes.into_iter().next() else { return Ok(Vec::new()) };
        return flat(inner);
    }
    let mut out = Vec::new();
    for (or, node) in nodes {
        match single(node) {
            Node::One(_, clause) => out.push(Clause { or, ..clause }),
            Node::Many(inner) => {
                for (i, (joined, node)) in inner.into_iter().enumerate() {
                    let Node::One(_, clause) = single(node) else { return Err("A group inside a group cannot show as rows.".into()) };
                    out.push(Clause { or: if i == 0 { or } else { joined }, grouped: i > 0, ..clause });
                }
            }
        }
    }
    Ok(out)
}

pub struct Context {
    pub me: Vec<String>,
    pub project: String,
    pub iteration: String,
    pub today: Day,
}

pub fn value(item: &WorkItem, reference: &str) -> String {
    let hours = |h: Option<crate::model::Hours>| h.map(|h| h.to_string()).unwrap_or_default();
    let day = |d: &Option<String>| d.as_deref().map(|d| d.get(..10).unwrap_or(d).to_owned()).unwrap_or_default();
    match reference {
        "System.Id" => item.id.to_string(),
        "System.WorkItemType" => item.kind.clone(),
        "System.Title" => item.title.clone(),
        "System.State" => item.state.clone(),
        "System.AssignedTo" => item.assigned_to.clone(),
        "System.TeamProject" => item.project.clone(),
        "System.IterationPath" => item.iteration.clone(),
        "System.AreaPath" => item.area.clone(),
        "System.Tags" => item.tags.clone(),
        "Microsoft.VSTS.Common.Priority" => item.priority.map(|p| p.to_string()).unwrap_or_default(),
        "Microsoft.VSTS.Scheduling.RemainingWork" => hours(item.remaining_work),
        "Microsoft.VSTS.Scheduling.OriginalEstimate" => hours(item.original_estimate),
        "Microsoft.VSTS.Scheduling.StartDate" => day(&item.start_date),
        "Microsoft.VSTS.Scheduling.FinishDate" => day(&item.finish_date),
        "System.ChangedDate" => item.changed.clone(),
        "System.CreatedDate" => item.created.clone(),
        _ => String::new(),
    }
}

pub fn compare(a: &WorkItem, b: &WorkItem, reference: &str) -> Ordering {
    let (x, y) = (value(a, reference), value(b, reference));
    if field(reference).is_some_and(|f| f.kind == Kind::Number) {
        let number = |v: &str| v.parse::<f64>().unwrap_or(-1.0);
        return number(&x).total_cmp(&number(&y));
    }
    x.to_lowercase().cmp(&y.to_lowercase())
}

fn holds(clause: &Clause, item: &WorkItem, about: &Context) -> Result<bool, String> {
    let kind = field(&clause.field).ok_or_else(|| format!("The demo has no field {}.", clause.field))?.kind;
    let have = value(item, &clause.field).to_lowercase();
    let mine = |have: &str| about.me.iter().any(|m| m.eq_ignore_ascii_case(have));
    let wanted = |text: &str| -> Result<String, String> {
        let lower = text.trim().to_lowercase();
        if !lower.starts_with('@') {
            return Ok(lower);
        }
        let (name, shift) = match lower.split_once([' ', '+', '-']) {
            Some((name, _)) => {
                let shift: String = lower[name.len()..].chars().filter(|c| !c.is_whitespace()).collect();
                (name.to_owned(), shift.trim_start_matches('+').parse::<i64>().map_err(|_| format!("The value {text} is not known."))?)
            }
            None => (lower.clone(), 0),
        };
        match name.as_str() {
            "@project" => Ok(about.project.to_lowercase()),
            "@today" => Ok(about.today.plus(shift).to_string()),
            "@currentiteration" if shift == 0 => Ok(about.iteration.to_lowercase()),
            _ => Err(format!("The demo does not know {text}.")),
        }
    };
    let equal = |text: &str| -> Result<bool, String> {
        if text.trim().eq_ignore_ascii_case("@me") {
            return Ok(mine(&have));
        }
        let want = wanted(text)?;
        Ok(match kind {
            Kind::Date => have.get(..10).unwrap_or(&have) == want,
            Kind::Number => match (have.parse::<f64>(), want.parse::<f64>()) {
                (Ok(a), Ok(b)) => a == b,
                _ => have == want,
            },
            _ => have == want,
        })
    };
    let ordered = |ok: fn(Ordering) -> bool| -> Result<bool, String> {
        let want = wanted(&clause.value)?;
        if have.is_empty() {
            return Ok(false);
        }
        Ok(ok(match kind {
            Kind::Number => have
                .parse::<f64>()
                .unwrap_or_default()
                .total_cmp(&want.parse::<f64>().map_err(|_| format!("{} is not a number.", clause.value))?),
            Kind::Date => have.get(..10).unwrap_or(&have).cmp(want.as_str()),
            _ => have.cmp(&want),
        }))
    };
    let under = || -> Result<bool, String> {
        let want = wanted(&clause.value)?;
        Ok(have == want || have.strip_prefix(&want).is_some_and(|rest| rest.starts_with('\\')))
    };
    let any = || clause.value.split(',').try_fold(false, |found, one| Ok::<bool, String>(found || equal(one)?));
    match clause.op {
        Op::Is => equal(&clause.value),
        Op::IsNot => equal(&clause.value).map(|found| !found),
        Op::Contains => Ok(have.contains(&wanted(&clause.value)?)),
        Op::NotContains => Ok(!have.contains(&wanted(&clause.value)?)),
        Op::Under => under(),
        Op::NotUnder => under().map(|found| !found),
        Op::In => any(),
        Op::NotIn => any().map(|found| !found),
        Op::Greater => ordered(Ordering::is_gt),
        Op::AtLeast => ordered(Ordering::is_ge),
        Op::Less => ordered(Ordering::is_lt),
        Op::AtMost => ordered(Ordering::is_le),
        Op::Empty => Ok(have.is_empty()),
        Op::NotEmpty => Ok(!have.is_empty()),
    }
}

fn joined(parts: &[(bool, bool)]) -> bool {
    let mut all = false;
    let mut run = true;
    for (i, (or, holds)) in parts.iter().enumerate() {
        if i > 0 && *or {
            all |= run;
            run = true;
        }
        run &= holds;
    }
    all | run
}

pub fn matches(query: &Query, item: &WorkItem, about: &Context) -> Result<bool, String> {
    let mut outer: Vec<(bool, bool)> = Vec::new();
    let mut group: Vec<(bool, bool)> = Vec::new();
    let mut lead = false;
    for clause in &query.clauses {
        let found = holds(clause, item, about)?;
        if !clause.grouped && !group.is_empty() {
            outer.push((lead, joined(&group)));
            group.clear();
        }
        if group.is_empty() {
            lead = clause.or;
        }
        group.push((clause.or, found));
    }
    if !group.is_empty() {
        outer.push((lead, joined(&group)));
    }
    Ok(joined(&outer))
}
