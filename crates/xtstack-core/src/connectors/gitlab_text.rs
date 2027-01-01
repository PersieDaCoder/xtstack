//! GitLab keeps text as Markdown, and XTStack shows and edits HTML.
//!
//! Text is cut into its top parts. A part that HTML can hold and give back is open to edits. Any other
//! part, such as a table, carries its number in `data-md`, so the editor locks it and the Markdown of it
//! comes back unchanged.

use crate::connectors::gitlab_markdown::{NO_PLACE, Page, block_md, value};
use crate::html::{Event, can_write, escape, tokens};

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Inline {
    Text(String),
    Code(String),
    Strong(Vec<Inline>),
    Slanted(Vec<Inline>),
    Struck(Vec<Inline>),
    Link(String, Vec<Inline>),
    Image(String, String),
    Break,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Item {
    pub(crate) text: Vec<Inline>,
    pub(crate) lists: Vec<Block>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Block {
    Text(Vec<Inline>),
    Heading(usize, Vec<Inline>),
    Code(String),
    Quote(Vec<Block>),
    List(bool, Vec<Item>),
    Table(Vec<Vec<Vec<Inline>>>),
    Rule,
}

struct Part {
    source: String,
    html: String,
    /// `None`: locked.
    open: Option<Block>,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Start {
    Blank,
    Fence,
    Heading,
    Rule,
    Quote,
    Item,
    Indented,
    Text,
}

/// The number of spaces before the text.
fn indent(line: &str) -> usize {
    line.chars().take_while(|c| c.is_whitespace()).map(|c| if c == '\t' { 4 } else { 1 }).sum()
}

/// The length of the mark of a list item, with the space after it, and whether the list has numbers.
pub(crate) fn item_mark(line: &str) -> Option<(usize, bool)> {
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    let (mark, ordered) = match line.as_bytes().get(digits)? {
        b'-' | b'*' | b'+' if digits == 0 => (1, false),
        b'.' | b')' if (1..=9).contains(&digits) => (digits + 1, true),
        _ => return None,
    };
    let rest = &line[mark..];
    (rest.is_empty() || rest.starts_with([' ', '\t'])).then_some((mark + 1, ordered))
}

pub(crate) fn heading_level(line: &str) -> usize {
    let level = line.bytes().take_while(|b| *b == b'#').count();
    let ends = line[level..].is_empty() || line[level..].starts_with([' ', '\t']);
    if ends && level <= 6 { level } else { 0 }
}

pub(crate) fn start(line: &str) -> Start {
    let text = line.trim();
    let same = |c: char| text.starts_with(c) && text.chars().all(|x| x == c || x == ' ') && text.matches(c).count() >= 3;
    if text.is_empty() {
        Start::Blank
    } else if indent(line) >= 4 {
        Start::Indented
    } else if text.starts_with("```") || text.starts_with("~~~") {
        Start::Fence
    } else if heading_level(text) > 0 {
        Start::Heading
    } else if ['-', '*', '_'].into_iter().any(same) {
        Start::Rule
    } else if text.starts_with('>') {
        Start::Quote
    } else if item_mark(text).is_some() {
        Start::Item
    } else {
        Start::Text
    }
}

fn fence(line: &str) -> (char, usize) {
    let text = line.trim_start();
    let mark = text.chars().next().unwrap_or_default();
    (mark, text.chars().take_while(|c| *c == mark).count())
}

fn closes(line: &str, (mark, length): (char, usize)) -> bool {
    let text = line.trim();
    text.chars().count() >= length && text.chars().all(|c| c == mark)
}

pub(crate) fn is_underline(line: &str) -> bool {
    let text = line.trim();
    !text.is_empty() && (text.chars().all(|c| c == '=') || text.chars().all(|c| c == '-'))
}

/// Where the part that begins at `from` ends.
fn end_of(lines: &[&str], from: usize) -> usize {
    let first = start(lines[from]);
    let mut at = from + 1;
    match first {
        Start::Heading | Start::Rule => {}
        Start::Fence => {
            let open = fence(lines[from]);
            while at < lines.len() {
                at += 1;
                if closes(lines[at - 1], open) {
                    break;
                }
            }
        }
        Start::Item => {
            let ordered = item_mark(lines[from].trim()).is_some_and(|m| m.1);
            let same = |line: &str| indent(line) >= 2 || item_mark(line.trim()).is_some_and(|m| m.1 == ordered);
            while at < lines.len() {
                let goes_on = match start(lines[at]) {
                    Start::Blank => {
                        let next = lines[at..].iter().position(|l| start(l) != Start::Blank).map(|n| at + n);
                        next.is_some_and(|n| same(lines[n]) && start(lines[n]) != Start::Rule)
                    }
                    Start::Item => same(lines[at]),
                    Start::Indented | Start::Text => true,
                    _ => indent(lines[at]) >= 2,
                };
                if !goes_on {
                    break;
                }
                at += 1;
            }
        }
        Start::Indented => {
            while at < lines.len() && start(lines[at]) == Start::Indented {
                at += 1;
            }
        }
        Start::Blank | Start::Quote | Start::Text => {
            while at < lines.len() {
                match start(lines[at]) {
                    Start::Text | Start::Indented => at += 1,
                    Start::Quote if first == Start::Quote => at += 1,
                    Start::Rule if first == Start::Text && is_underline(lines[at]) => return at + 1,
                    _ => break,
                }
                if first == Start::Text && lines[at - 1].trim().chars().all(|c| c == '=') {
                    break;
                }
            }
        }
    }
    at
}

fn split(markdown: &str) -> Vec<String> {
    let text = markdown.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = text.split('\n').collect();
    let mut out = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        if start(lines[at]) == Start::Blank {
            at += 1;
            continue;
        }
        let end = end_of(&lines, at);
        out.push(lines[at..end].join("\n").trim_end().to_owned());
        at = end;
    }
    out
}

fn is_definition(line: &str) -> bool {
    line.trim_start().starts_with('[') && line.contains("]:")
}

struct Reader<'a> {
    base: &'a str,
    /// The text has link definitions, so a word in brackets can be a link.
    defined: bool,
    /// Something was found that HTML cannot give back.
    odd: bool,
}

fn table_cells(line: &str) -> Vec<String> {
    let line = line.trim().replace("\\|", "\u{1}");
    let line = line.strip_prefix('|').unwrap_or(&line);
    let line = line.strip_suffix('|').unwrap_or(line);
    line.split('|').map(|cell| cell.trim().replace('\u{1}', "|")).collect()
}

fn is_table(lines: &[&str]) -> bool {
    let line = |text: &str| text.contains('-') && text.contains('|') && text.chars().all(|c| "|-: \t".contains(c));
    lines.len() > 1 && lines[0].contains('|') && line(lines[1])
}

impl Reader<'_> {
    fn block(&mut self, source: &str) -> Block {
        let lines: Vec<&str> = source.split('\n').collect();
        let first = lines[0].trim();
        match start(lines[0]) {
            Start::Rule => Block::Rule,
            Start::Heading => {
                let level = heading_level(first);
                let text = first[level..].trim();
                let bare = text.trim_end_matches('#');
                let text = if bare.is_empty() || bare.ends_with(' ') { bare.trim_end() } else { text };
                Block::Heading(level, self.line(text))
            }
            Start::Fence => {
                let open = fence(first);
                let closed = lines.len() > 1 && closes(lines[lines.len() - 1], open);
                self.odd |= !closed || !first[open.1..].trim().is_empty() || indent(lines[0]) > 0;
                Block::Code(lines[1..lines.len() - usize::from(closed)].join("\n"))
            }
            Start::Indented => {
                self.odd = true;
                Block::Code(lines.iter().map(|l| l.get(4..).unwrap_or(l.trim_start())).collect::<Vec<_>>().join("\n"))
            }
            Start::Quote => {
                let strip = |line: &&str| {
                    let line = line.trim_start();
                    let line = line.strip_prefix('>').unwrap_or(line);
                    line.strip_prefix(' ').unwrap_or(line).to_owned()
                };
                let inner = lines.iter().map(strip).collect::<Vec<_>>().join("\n");
                Block::Quote(split(&inner).iter().map(|part| self.block(part)).collect())
            }
            Start::Item => self.list(&lines),
            Start::Blank | Start::Text => {
                if is_table(&lines) {
                    self.odd = true;
                    let rows = lines.iter().enumerate().filter(|(at, _)| *at != 1);
                    return Block::Table(rows.map(|(_, l)| table_cells(l).iter().map(|c| self.line(c)).collect()).collect());
                }
                if lines.len() > 1 && is_underline(lines[lines.len() - 1]) {
                    self.odd = true;
                    let level = if lines[lines.len() - 1].trim().starts_with('=') { 1 } else { 2 };
                    return Block::Heading(level, self.line(&lines[..lines.len() - 1].join("\n")));
                }
                self.odd |= lines.iter().any(|l| is_definition(l));
                let text = lines.iter().map(|l| l.trim_start()).collect::<Vec<_>>().join("\n");
                Block::Text(self.line(&text))
            }
        }
    }

    fn list(&mut self, lines: &[&str]) -> Block {
        let level = indent(lines[0]);
        let ordered = item_mark(lines[0].trim()).is_some_and(|m| m.1);
        self.odd |= ordered && !["1.", "1)"].iter().any(|one| lines[0].trim().starts_with(one));
        let mut items: Vec<(usize, Vec<String>)> = Vec::new();
        for line in lines {
            let mark = item_mark(line.trim_start()).filter(|m| m.1 == ordered);
            let deeper = items.last().is_some_and(|(width, _)| indent(line) >= level + (*width).min(4) || indent(line) > level + 1);
            match (mark, items.last_mut()) {
                (Some((width, _)), _) if !deeper => {
                    items.push((width, vec![line.trim_start().get(width..).unwrap_or_default().to_owned()]));
                }
                (_, Some((width, held))) => {
                    let cut = indent(line).min(level + *width);
                    held.push(line.chars().skip(cut).collect());
                }
                _ => {}
            }
        }
        let mut out = Vec::new();
        for (_, held) in items {
            let mut item = Item::default();
            for (at, part) in split(&held.join("\n")).iter().enumerate() {
                let (part, task) = match part.get(..4) {
                    Some("[ ] ") if at == 0 => (&part[4..], "☐ "),
                    Some("[x] " | "[X] ") if at == 0 => (&part[4..], "☑ "),
                    _ => (part.as_str(), ""),
                };
                self.odd |= !task.is_empty();
                match self.block(part) {
                    Block::Text(text) if at == 0 => {
                        item.text = tidy([vec![Inline::Text(task.into())], text].concat(), true);
                    }
                    list @ Block::List(..) => item.lists.push(list),
                    other => {
                        self.odd = true;
                        item.text.extend([Inline::Break, Inline::Text(crate::html::to_text(&block_html(&other, "")))]);
                        item.text = tidy(std::mem::take(&mut item.text), true);
                    }
                }
            }
            out.push(item);
        }
        Block::List(ordered, out)
    }

    fn line(&mut self, text: &str) -> Vec<Inline> {
        let chars: Vec<char> = text.chars().collect();
        tidy(self.run(&chars, false), true)
    }

    fn run(&mut self, c: &[char], in_link: bool) -> Vec<Inline> {
        let mut out: Vec<Inline> = Vec::new();
        let mut at = 0;
        while at < c.len() {
            let next = c.get(at + 1).copied();
            let word = at > 0 && c[at - 1].is_alphanumeric();
            match c[at] {
                '\\' if next == Some('\n') => {
                    out.push(Inline::Break);
                    at += 2;
                    continue;
                }
                '\\' if next.is_some_and(|n| n.is_ascii_punctuation()) => {
                    push(&mut out, next.unwrap_or_default());
                    at += 2;
                    continue;
                }
                '\n' => {
                    let hard = matches!(out.last(), Some(Inline::Text(text)) if text.ends_with("  "));
                    if hard { out.push(Inline::Break) } else { push(&mut out, ' ') }
                }
                '`' => {
                    let length = same(&c[at..]);
                    if let Some(end) = ticks(c, at + length, length) {
                        out.push(Inline::Code(code_text(&c[at + length..end])));
                        at = end + length;
                    } else {
                        (0..length).for_each(|_| push(&mut out, '`'));
                        at += length;
                    }
                    continue;
                }
                '!' if next == Some('[') => {
                    if let Some((label, address, end)) = self.target(c, at + 1) {
                        out.push(Inline::Image(self.absolute(&address), label.iter().collect()));
                        at = end;
                        continue;
                    }
                    push(&mut out, '!');
                }
                '[' => {
                    if let Some((label, address, end)) = self.target(c, at) {
                        let label = tidy(self.run(label, true), false);
                        out.push(Inline::Link(self.absolute(&address), label));
                        at = end;
                        continue;
                    }
                    let close = c[at..].iter().position(|x| *x == ']').map(|n| at + n);
                    self.odd |= self.defined || matches!(next, Some('[' | '^' | '_')) || close.is_some_and(|n| c.get(n + 1) == Some(&'['));
                    push(&mut out, '[');
                }
                '<' => {
                    if let Some(end) = self.angle(c, at, &mut out) {
                        at = end;
                        continue;
                    }
                    push(&mut out, '<');
                }
                '&' => {
                    let end = c[at..].iter().take(10).position(|x| *x == ';').map(|n| at + n);
                    let name: String = end.map(|end| c[at + 1..end].iter().collect()).unwrap_or_default();
                    let plain = match name.as_str() {
                        "amp" => '&',
                        "lt" => '<',
                        "gt" => '>',
                        "quot" => '"',
                        "nbsp" => ' ',
                        "#39" => '\'',
                        _ => '\0',
                    };
                    if let Some(end) = end.filter(|_| plain != '\0') {
                        self.odd = true;
                        push(&mut out, plain);
                        at = end + 1;
                        continue;
                    }
                    push(&mut out, '&');
                }
                mark @ ('*' | '_' | '~') => {
                    let length = same(&c[at..]);
                    let wanted = if mark == '~' { 2 } else { length.min(3) };
                    let opens = length == wanted && c.get(at + length).is_some_and(|n| !n.is_whitespace()) && !(mark == '_' && word);
                    if let Some(end) = opens.then(|| closing(c, at + length, mark, length)).flatten() {
                        let inner = self.run(&c[at + length..end], in_link);
                        out.push(match (mark, length) {
                            ('~', _) => Inline::Struck(inner),
                            (_, 1) => Inline::Slanted(inner),
                            (_, 2) => Inline::Strong(inner),
                            _ => Inline::Strong(vec![Inline::Slanted(inner)]),
                        });
                        at = end + length;
                    } else {
                        (0..length).for_each(|_| push(&mut out, mark));
                        at += length;
                    }
                    continue;
                }
                'h' if !in_link && !word => {
                    if let Some(end) = bare_address(c, at) {
                        let address: String = c[at..end].iter().collect();
                        out.push(Inline::Link(address.clone(), vec![Inline::Text(address)]));
                        at = end;
                        continue;
                    }
                    push(&mut out, 'h');
                }
                other => push(&mut out, other),
            }
            at += 1;
        }
        out
    }

    /// A tag or an address between angle brackets. Gives the place after it.
    fn angle(&mut self, c: &[char], at: usize, out: &mut Vec<Inline>) -> Option<usize> {
        let end = at + c[at..].iter().position(|x| *x == '>')?;
        let inner: String = c[at + 1..end].iter().collect();
        if inner.starts_with("!--") {
            self.odd = true;
            let rest: String = c[at..].iter().collect();
            let length = rest.find("-->").map_or(c.len() - at, |n| rest[..n + 3].chars().count());
            return Some(at + length);
        }
        if ["http://", "https://", "mailto:"].iter().any(|s| inner.starts_with(s)) && !inner.contains(char::is_whitespace) {
            out.push(Inline::Link(inner.clone(), vec![Inline::Text(inner)]));
            return Some(end + 1);
        }
        let name: String = inner.trim_start_matches('/').chars().take_while(char::is_ascii_alphanumeric).collect();
        if name.is_empty() || !name.starts_with(|n: char| n.is_ascii_alphabetic()) {
            return None;
        }
        if name.eq_ignore_ascii_case("br") {
            out.push(Inline::Break);
            return Some(end + 1);
        }
        self.odd = true;
        if name.eq_ignore_ascii_case("img")
            && let Some(Event::Start(_, attributes)) = tokens(&format!("<{inner}>")).first()
        {
            out.push(Inline::Image(self.absolute(&value(attributes, "src")), value(attributes, "alt")));
        }
        Some(end + 1)
    }

    /// `[label](address)`: the label, the address and the place after it.
    fn target<'c>(&mut self, c: &'c [char], at: usize) -> Option<(&'c [char], String, usize)> {
        let mut depth = 0;
        let mut close = at;
        loop {
            match c.get(close)? {
                '\\' => close += 1,
                '[' => depth += 1,
                ']' if depth == 1 => break,
                ']' => depth -= 1,
                _ => {}
            }
            close += 1;
        }
        if c.get(close + 1) != Some(&'(') {
            return None;
        }
        let mut end = close + 2;
        let mut address = String::new();
        if c.get(end) == Some(&'<') {
            let stop = end + c[end..].iter().position(|x| *x == '>')?;
            address.extend(&c[end + 1..stop]);
            end = stop + 1;
        } else {
            let mut open = 0;
            while let Some(x) = c.get(end).filter(|x| !x.is_whitespace()) {
                match x {
                    ')' if open == 0 => break,
                    ')' => open -= 1,
                    '(' => open += 1,
                    _ => {}
                }
                address.push(*x);
                end += 1;
            }
        }
        if c.get(end) != Some(&')') {
            // A title follows the address.
            let stop = end + c[end..].iter().position(|x| *x == ')')?;
            let title: String = c[end..stop].iter().collect();
            if !title.trim().starts_with(['"', '\'']) || !title.trim().ends_with(['"', '\'']) {
                return None;
            }
            self.odd = true;
            end = stop;
        }
        Some((&c[at + 1..close], address, end + 1))
    }

    /// An uploaded file is named without its project.
    fn absolute(&self, address: &str) -> String {
        if address.starts_with("/uploads/") { format!("{}{address}", self.base) } else { address.to_owned() }
    }
}

fn push(out: &mut Vec<Inline>, c: char) {
    match out.last_mut() {
        Some(Inline::Text(text)) => text.push(c),
        _ => out.push(Inline::Text(c.into())),
    }
}

/// How often the first character stands at the start.
fn same(c: &[char]) -> usize {
    c.iter().take_while(|x| **x == c[0]).count()
}

fn ticks(c: &[char], from: usize, length: usize) -> Option<usize> {
    let mut at = from;
    while at < c.len() {
        if c[at] != '`' {
            at += 1;
            continue;
        }
        let found = same(&c[at..]);
        if found == length {
            return Some(at);
        }
        at += found;
    }
    None
}

fn code_text(c: &[char]) -> String {
    let text: String = c.iter().map(|x| if *x == '\n' { ' ' } else { *x }).collect();
    let padded = text.starts_with(' ') && text.ends_with(' ') && !text.trim().is_empty();
    if padded { text[1..text.len() - 1].to_owned() } else { text }
}

fn closing(c: &[char], from: usize, mark: char, length: usize) -> Option<usize> {
    let mut at = from;
    while at < c.len() {
        match c[at] {
            '\\' => at += 2,
            '`' => {
                let found = same(&c[at..]);
                at = ticks(c, at + found, found).map_or(at + found, |end| end + found);
            }
            x if x == mark => {
                let found = same(&c[at..]);
                let end = at + found;
                let fits = found == length || found > length && found != 2;
                let ends_word = mark != '_' || c.get(end).is_none_or(|n| !n.is_alphanumeric());
                if at > from && fits && !c[at - 1].is_whitespace() && ends_word {
                    return Some(end - length);
                }
                at = end;
            }
            _ => at += 1,
        }
    }
    None
}

pub(crate) fn bare_address(c: &[char], at: usize) -> Option<usize> {
    let scheme: String = c[at..].iter().take(8).collect();
    let skip = ["https://", "http://"].iter().find(|s| scheme.starts_with(**s))?.len();
    let mut end = at + c[at..].iter().position(|x| x.is_whitespace() || "<>*`".contains(*x)).unwrap_or(c.len() - at);
    while end > at && ".,:;!?'\")]_~".contains(c[end - 1]) {
        end -= 1;
    }
    (end > at + skip).then_some(end)
}

/// Puts text together, gives each gap one space and takes spaces out of the ends of formatted words.
pub(crate) fn tidy(line: Vec<Inline>, whole: bool) -> Vec<Inline> {
    fn add(out: &mut Vec<Inline>, text: &str) {
        for c in text.chars() {
            let c = if c.is_whitespace() { ' ' } else { c };
            if c != ' ' || !matches!(out.last(), Some(Inline::Text(t)) if t.ends_with(' ')) {
                push(out, c);
            }
        }
    }
    let mut out: Vec<Inline> = Vec::new();
    for mut one in line {
        let inner = match &mut one {
            Inline::Text(text) => {
                add(&mut out, text);
                continue;
            }
            Inline::Strong(inner) | Inline::Slanted(inner) | Inline::Struck(inner) | Inline::Link(_, inner) => inner,
            _ => {
                out.push(one);
                continue;
            }
        };
        let words = tidy(std::mem::take(inner), false);
        let before = matches!(words.first(), Some(Inline::Text(t)) if t.starts_with(' '));
        let after = matches!(words.last(), Some(Inline::Text(t)) if t.ends_with(' '));
        *inner = trim(words);
        let empty = inner.is_empty();
        if before {
            add(&mut out, " ");
        }
        if !empty {
            out.push(one);
        }
        if after {
            add(&mut out, " ");
        }
    }
    if !whole {
        return out;
    }
    let mut lines: Vec<Vec<Inline>> = vec![Vec::new()];
    for one in out {
        match one {
            Inline::Break => lines.push(Vec::new()),
            other => lines.last_mut().expect("one line is always there").push(other),
        }
    }
    let mut lines: Vec<Vec<Inline>> = lines.into_iter().map(trim).collect();
    while lines.last().is_some_and(Vec::is_empty) {
        lines.pop();
    }
    let blank = lines.iter().take_while(|l| l.is_empty()).count();
    lines.drain(..blank);
    lines.join(&Inline::Break)
}

fn trim(mut line: Vec<Inline>) -> Vec<Inline> {
    if let Some(Inline::Text(text)) = line.first_mut() {
        *text = text.trim_start().to_owned();
    }
    if let Some(Inline::Text(text)) = line.last_mut() {
        *text = text.trim_end().to_owned();
    }
    line.retain(|one| !matches!(one, Inline::Text(text) if text.is_empty()));
    line
}

fn line_html(line: &[Inline]) -> String {
    let wrap = |tag: &str, inner: &[Inline]| format!("<{tag}>{}</{tag}>", line_html(inner));
    line.iter()
        .map(|one| match one {
            Inline::Text(text) => escape(text),
            Inline::Code(text) => format!("<code>{}</code>", escape(text)),
            Inline::Strong(inner) => wrap("strong", inner),
            Inline::Slanted(inner) => wrap("em", inner),
            Inline::Struck(inner) => wrap("del", inner),
            Inline::Link(address, inner) => format!("<a href=\"{}\">{}</a>", escape(address), line_html(inner)),
            Inline::Image(address, name) => format!("<img src=\"{}\" alt=\"{}\">", escape(address), escape(name)),
            Inline::Break => "<br>".to_owned(),
        })
        .collect()
}

fn block_html(block: &Block, mark: &str) -> String {
    let all = |blocks: &[Block]| blocks.iter().map(|b| block_html(b, "")).collect::<String>();
    match block {
        Block::Text(line) => format!("<p{mark}>{}</p>", line_html(line)),
        Block::Heading(level, line) => format!("<h{level}{mark}>{}</h{level}>", line_html(line)),
        Block::Code(text) => format!("<pre{mark}><code>{}</code></pre>", escape(text)),
        Block::Quote(inner) => format!("<blockquote{mark}>{}</blockquote>", all(inner)),
        Block::List(ordered, items) => {
            let tag = if *ordered { "ol" } else { "ul" };
            let rows: String = items.iter().map(|i| format!("<li>{}{}</li>", line_html(&i.text), all(&i.lists))).collect();
            format!("<{tag}{mark}>{rows}</{tag}>")
        }
        Block::Table(rows) => {
            let row = |cells: &Vec<Vec<Inline>>| cells.iter().map(|c| format!("<td>{}</td>", line_html(c))).collect::<String>();
            format!("<table{mark}>{}</table>", rows.iter().map(|r| format!("<tr>{}</tr>", row(r))).collect::<String>())
        }
        Block::Rule => format!("<hr{mark}>"),
    }
}

fn parts(markdown: &str, base: &str) -> Vec<Part> {
    let sources = split(markdown);
    let defined = markdown.lines().any(is_definition);
    let read = |(at, source): (usize, String)| {
        let mut reader = Reader { base, defined, odd: false };
        let block = reader.block(&source);
        let html = block_html(&block, "");
        let same = || Page::read(&html, &|_| None).is_ok_and(|blocks| blocks == [block.clone()]);
        if !reader.odd && can_write(&html) && same() {
            return Part { source, html, open: Some(block) };
        }
        Part { source, html: block_html(&block, &format!(" data-md=\"{}\"", at + 1)), open: None }
    };
    sources.into_iter().enumerate().map(read).collect()
}

/// `base` is the page of the project, where uploaded files are.
pub(crate) fn to_html(markdown: &str, base: &str) -> String {
    parts(markdown, base).into_iter().map(|p| p.html).collect()
}

/// The Markdown of edited HTML. Parts of `before` that did not change keep their own Markdown.
pub(crate) fn to_markdown(html: &str, before: &str, base: &str, who: &dyn Fn(&str) -> Option<String>) -> Result<String, String> {
    let why = |reason: String| format!("GitLab keeps this text as Markdown, and {reason}. Change it on the page of GitLab.");
    let old = parts(before, base);
    let mut out: Vec<String> = Vec::new();
    let mut wanted: Vec<Option<Block>> = Vec::new();
    let mut add = |html: &str, locked: Option<&Part>| -> Result<(), String> {
        for block in Page::read(html, who).map_err(why)? {
            let same = old.iter().find(|p| p.open.as_ref() == Some(&block));
            out.push(same.map_or_else(|| block_md(&block, base), |p| p.source.clone()));
            wanted.push(Some(block));
        }
        if let Some(part) = locked {
            out.push(part.source.clone());
            wanted.push(None);
        }
        Ok(())
    };
    let mut rest = html;
    for part in old.iter().filter(|p| p.open.is_none()) {
        let at = rest.find(&part.html).ok_or_else(|| why("this change would lose a part that is locked".into()))?;
        add(&rest[..at], Some(part))?;
        rest = &rest[at + part.html.len()..];
    }
    add(rest, None)?;
    let markdown = out.join("\n\n");
    // What GitLab will show is read back, so a formatting that got lost is seen before it is saved.
    let read: Vec<Option<Block>> = parts(&markdown, base).into_iter().map(|p| p.open).collect();
    if read != wanted {
        return Err(why(NO_PLACE.into()));
    }
    Ok(markdown)
}

/// GitLab runs a line such as `/close` as a command. Nobody reviewed that, so it stays text.
pub(crate) fn no_commands(markdown: &str) -> String {
    let mut open: Option<(char, usize)> = None;
    let line = |line: &str| {
        match open {
            Some(mark) if closes(line, mark) => open = None,
            Some(_) => {}
            None if start(line) == Start::Fence => open = Some(fence(line)),
            None => {
                let text = line.trim_start();
                let word: String = text.chars().skip(1).take_while(|c| !c.is_whitespace()).collect();
                let named = !word.is_empty() && word.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
                if text.starts_with('/') && named {
                    return format!("{}\\{text}", &line[..line.len() - text.len()]);
                }
            }
        }
        line.to_owned()
    };
    markdown.split('\n').map(line).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "https://git.example.org/team/web";

    fn back(html: &str, before: &str) -> Result<String, String> {
        to_markdown(html, before, BASE, &|id| (id == "7").then(|| "sam".to_owned()))
    }

    #[test]
    fn plain_markdown_becomes_html_and_comes_back_as_it_was() {
        for (markdown, html) in [
            ("One *two* __three__", "<p>One <em>two</em> <strong>three</strong></p>"),
            ("## Title ##\n\nText", "<h2>Title</h2><p>Text</p>"),
            ("* a\n* b\n  1. c", "<ul><li>a</li><li>b<ol><li>c</li></ol></li></ul>"),
            ("Use `a < b` in snake_case_name", "<p>Use <code>a &lt; b</code> in snake_case_name</p>"),
            ("a\nb  \nc", "<p>a b<br>c</p>"),
            ("```\nx *y*\n\n  z\n```", "<pre><code>x *y*\n\n  z</code></pre>"),
            ("> quote", "<blockquote><p>quote</p></blockquote>"),
            ("See https://example.org/a_b.", "<p>See <a href=\"https://example.org/a_b\">https://example.org/a_b</a>.</p>"),
            ("[Guide](https://example.org/x) and ~~old~~", "<p><a href=\"https://example.org/x\">Guide</a> and <del>old</del></p>"),
            ("![shot](/uploads/0a/shot.png)", "<p><img src=\"https://git.example.org/team/web/uploads/0a/shot.png\" alt=\"shot\"></p>"),
            ("#12 by @sam", "<p>#12 by @sam</p>"),
        ] {
            assert_eq!(to_html(markdown, BASE), html);
            assert_eq!(back(html, markdown).as_deref(), Ok(markdown));
        }
    }

    #[test]
    fn new_html_becomes_markdown() {
        for (html, markdown) in [
            ("<p>a <b> b</b> c</p><div><br></div><p>d</p>", "a **b** c\n\nd"),
            ("<ul><li>one</li><li><p>two</p><ul><li>three</li></ul></li></ul>", "- one\n- two\n  - three"),
            ("<ol><li>x</li><li>y</li></ol>", "1. x\n2. y"),
            ("<p>1. not a list, *no* [link]</p>", "1\\. not a list, \\*no\\* \\[link\\]"),
            ("<p># no title</p><p>- no item</p>", "\\# no title\n\n\\- no item"),
            ("<p>/close</p>", "\\/close"),
            ("<p>a &lt;b&gt; &amp;amp; c</p>", "a \\<b> \\&amp; c"),
            ("<p><span style=\"font-weight:bold\">x</span></p>", "**x**"),
            ("<p>Hi <a href=\"#\" data-vss-mention=\"version:2.0,7\">@Sam Sample</a></p>", "Hi @sam"),
            ("<p>a<br>b</p>", "a\\\nb"),
            ("<pre>a\n```\nb</pre>", "````\na\n```\nb\n````"),
        ] {
            assert_eq!(back(html, "").as_deref(), Ok(markdown), "{html}");
        }
        for html in ["<p><u>a</u></p>", "<table><tr><td>a</td></tr></table>", "<p><font color=\"red\">a</font></p>"] {
            assert!(back(html, "").is_err(), "{html}");
        }
        assert!(back("<p><a href=\"#\" data-vss-mention=\"version:2.0,9\">@X</a></p>", "").is_err());
    }

    #[test]
    fn what_html_cannot_hold_is_locked_and_kept() {
        let markdown = "Intro\n\n| a | b |\n|---|---|\n| 1 | **2** |\n\n- [ ] do it\n- [x] done\n\n```rust\nfn a() {}\n```\n\n<details>\nmore\n</details>\n\nEnd";
        let html = to_html(markdown, BASE);
        assert!(html.contains("<table data-md=\"2\"><tr><td>a</td><td>b</td></tr><tr><td>1</td><td><strong>2</strong></td></tr></table>"));
        assert!(html.contains("<li>☐ do it</li>") && html.contains("<pre data-md=\"4\">"));
        let parts = crate::html::parts(&html);
        assert_eq!(parts.iter().map(|p| p.editable).collect::<Vec<_>>(), [true, false, true]);
        let edited = html.replace("<p>Intro</p>", "<p>Start</p>").replace("<p>End</p>", "<p>End</p><p>New</p>");
        assert_eq!(back(&edited, markdown).unwrap(), format!("{}\n\nNew", markdown.replace("Intro", "Start")));
        assert!(back("<p>Start</p>", markdown).is_err());
    }

    #[test]
    fn odd_text_never_breaks() {
        for markdown in [
            "",
            "*",
            "**",
            "[",
            "![",
            "[a](",
            "`",
            "```",
            "<",
            "<a",
            "&",
            "\\",
            "- ",
            "1.",
            ">",
            "|",
            "***a** b*",
            "* * *",
            "~~",
            "é[ü](",
            "a\n===",
            "    x",
            "#",
            "[a]: b\n\n[a]",
        ] {
            let html = to_html(markdown, BASE);
            if !html.is_empty() {
                assert_eq!(back(&html, markdown).as_deref(), Ok(markdown.trim_end()), "{html}");
            }
        }
    }

    #[test]
    fn a_command_of_gitlab_stays_text() {
        assert_eq!(
            no_commands("/merge\n/etc/hosts\n  /assign @a\n```\n/close\n```"),
            "\\/merge\n/etc/hosts\n  \\/assign @a\n```\n/close\n```"
        );
    }
}
