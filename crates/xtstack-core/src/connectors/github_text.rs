//! GitHub stores Markdown, and the editor of the app works with HTML. This turns one into the other.
//!
//! Only text that comes back the same is given to the editor ([`editable`]), so an edit never changes a
//! part that the user did not touch. Everything else is only shown.

use crate::html::{Event, can_write, escape, mention, tokens};

const MARKS: [(&str, &str); 6] = [("**", "strong"), ("__", "strong"), ("~~", "del"), ("*", "em"), ("_", "em"), ("***", "")];

#[derive(Default)]
struct Reader {
    /// Something was left out or simplified, so the Markdown cannot be made again from the HTML.
    lossy: bool,
}

fn unix(markdown: &str) -> String {
    markdown.replace("\r\n", "\n").replace('\r', "\n")
}

/// The HTML to show. It can leave out what the app does not know, such as tables.
pub fn shown(markdown: &str) -> String {
    Reader::default().blocks(&unix(markdown).lines().collect::<Vec<_>>())
}

/// The HTML for the editor. `None`: the text holds something that an edit would lose.
pub fn editable(markdown: &str) -> Option<String> {
    let markdown = unix(markdown);
    let mut reader = Reader::default();
    let html = reader.blocks(&markdown.lines().collect::<Vec<_>>());
    if reader.lossy || !can_write(&html) {
        return None;
    }
    let back = to_markdown(&html)?;
    (plain_form(&back) == plain_form(&markdown)).then_some(html)
}

/// Two ways to write the same Markdown look the same here: bullets, numbers, emphasis and empty lines.
fn plain_form(markdown: &str) -> Vec<String> {
    let mut out: Vec<(String, bool)> = Vec::new();
    for line in markdown.lines() {
        let (line, item) = match marker(line) {
            Some(m) => (format!("{} {}", if m.ordered { "1." } else { "-" }, m.rest.trim()), true),
            None => (line.trim_end().to_owned(), false),
        };
        let empty = |row: &(String, bool)| row.0.is_empty();
        if line.is_empty() && out.last().is_none_or(empty) {
            continue;
        }
        if item && out.len() > 1 && out.last().is_some_and(empty) && out[out.len() - 2].1 {
            out.pop();
        }
        out.push((line.replace("__", "**").replace('_', "*"), item));
    }
    while out.last().is_some_and(|row| row.0.is_empty()) {
        out.pop();
    }
    out.into_iter().map(|row| row.0).collect()
}

struct Marker<'l> {
    indent: usize,
    ordered: bool,
    /// Where the text of the item starts.
    text: usize,
    rest: &'l str,
}

fn marker(line: &str) -> Option<Marker<'_>> {
    let indent = line.len() - line.trim_start_matches(' ').len();
    let body = &line[indent..];
    let digits = body.len() - body.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let (sign, ordered) = if digits > 0 && digits < 10 && body[digits..].starts_with(['.', ')']) {
        (digits + 1, true)
    } else if body.starts_with(['-', '*', '+']) {
        (1, false)
    } else {
        return None;
    };
    let rest = &body[sign..];
    if rule(body) || !(rest.is_empty() || rest.starts_with(' ')) {
        return None;
    }
    let gap = (rest.len() - rest.trim_start_matches(' ').len()).clamp(1, 4);
    Some(Marker { indent, ordered, text: indent + sign + gap, rest: rest.trim_start_matches(' ') })
}

fn rule(line: &str) -> bool {
    let line: String = line.chars().filter(|c| !c.is_whitespace()).collect();
    line.len() > 2 && ["-", "*", "_"].iter().any(|c| line.replace(c, "").is_empty())
}

fn fence(line: &str) -> Option<&str> {
    let line = line.trim_start();
    let sign = ['`', '~'].into_iter().find(|c| line.starts_with(&c.to_string().repeat(3)))?;
    Some(&line[..line.len() - line.trim_start_matches(sign).len()])
}

fn heading(line: &str) -> Option<(usize, &str)> {
    let level = line.len() - line.trim_start_matches('#').len();
    let rest = line.get(level..).filter(|r| (1..=6).contains(&level) && (r.is_empty() || r.starts_with(' ')))?;
    Some((level, rest.trim()))
}

/// The line starts something else than more text of a paragraph.
fn starts_block(line: &str) -> bool {
    line.trim().is_empty()
        || fence(line).is_some()
        || heading(line).is_some()
        || rule(line)
        || line.trim_start().starts_with('>')
        || marker(line).is_some_and(|m| !m.rest.is_empty() && (!m.ordered || line.trim_start().starts_with("1.")))
}

impl Reader {
    fn blocks(&mut self, lines: &[&str]) -> String {
        let mut out = String::new();
        let mut at = 0;
        while let Some(line) = lines.get(at).copied() {
            if line.trim().is_empty() {
                at += 1;
            } else if let Some(open) = fence(line) {
                self.lossy |= !line.trim()[open.len()..].trim().is_empty();
                let end = (at + 1..lines.len()).find(|&i| lines[i].trim().starts_with(open) && fence(lines[i]) == Some(lines[i].trim()));
                self.lossy |= end.is_none();
                let end = end.unwrap_or(lines.len());
                out.push_str(&format!("<pre><code>{}</code></pre>", escape(&lines[at + 1..end].join("\n"))));
                at = end + 1;
            } else if let Some((level, text)) = heading(line) {
                out.push_str(&format!("<h{level}>{}</h{level}>", self.inline(text)));
                at += 1;
            } else if rule(line) {
                out.push_str("<hr>");
                at += 1;
            } else if line.trim_start().starts_with('>') {
                let end = (at..lines.len()).find(|&i| !lines[i].trim_start().starts_with('>')).unwrap_or(lines.len());
                let inner: Vec<&str> =
                    lines[at..end].iter().map(|l| &l.trim_start()[1..]).map(|l| l.strip_prefix(' ').unwrap_or(l)).collect();
                out.push_str(&format!("<blockquote>{}</blockquote>", self.blocks(&inner)));
                at = end;
            } else if let Some(first) = marker(line) {
                at = self.list(lines, at, &first, &mut out);
            } else if line.starts_with("    ") || line.starts_with('\t') {
                self.lossy = true;
                let end = (at..lines.len()).find(|&i| !lines[i].starts_with([' ', '\t'])).unwrap_or(lines.len());
                out.push_str(&format!("<pre><code>{}</code></pre>", escape(&lines[at..end].join("\n"))));
                at = end;
            } else if line.trim_start().starts_with("<!--") {
                self.lossy = true;
                at = (at..lines.len()).find(|&i| lines[i].contains("-->")).map_or(lines.len(), |i| i + 1);
            } else {
                let mut end = (at + 1..lines.len()).find(|&i| starts_block(lines[i])).unwrap_or(lines.len());
                let under =
                    lines.get(end).filter(|_| end == at + 1).is_some_and(|l| l.trim().len() > 2 && l.trim().replace('-', "").is_empty());
                // A table, or a heading with a line under it.
                self.lossy |= under || lines[at..end].iter().any(|l| l.trim().replace(['=', '-', '|', ':', ' '], "").is_empty());
                let text = lines[at..end].iter().map(|l| l.trim()).collect::<Vec<_>>().join("\n");
                let name = if under { "h2" } else { "p" };
                out.push_str(&format!("<{name}>{}</{name}>", self.inline(&text)));
                end += usize::from(under);
                at = end;
            }
        }
        out
    }

    fn list(&mut self, lines: &[&str], start: usize, first: &Marker, out: &mut String) -> usize {
        let name = if first.ordered { "ol" } else { "ul" };
        out.push_str(&format!("<{name}>"));
        let mut at = start;
        while let Some(own) = lines.get(at).and_then(|l| marker(l)).filter(|m| m.ordered == first.ordered && m.indent <= first.indent + 1) {
            let mut inside: Vec<&str> = vec![own.rest];
            at += 1;
            while let Some(line) = lines.get(at).copied() {
                let indent = line.len() - line.trim_start_matches(' ').len();
                if line.trim().is_empty() {
                    let next = lines[at..].iter().find(|l| !l.trim().is_empty());
                    let deeper = next.is_some_and(|l| l.len() - l.trim_start_matches(' ').len() >= own.text.min(own.indent + 2));
                    if !deeper {
                        break;
                    }
                    self.lossy |= next.is_some_and(|l| marker(l).is_none());
                    at += 1;
                    continue;
                }
                if indent >= own.text.min(own.indent + 2) {
                    inside.push(&line[indent.min(own.text)..]);
                } else if starts_block(line) || marker(line).is_some() {
                    break;
                } else {
                    inside.push(line.trim());
                }
                at += 1;
            }
            let split = (1..inside.len()).find(|&i| starts_block(inside[i])).unwrap_or(inside.len());
            let text = inside[..split].iter().map(|l| l.trim()).collect::<Vec<_>>().join("\n");
            out.push_str(&format!("<li>{}{}</li>", self.inline(&text), self.blocks(&inside[split..])));
            // An empty line between two items of one list.
            let next = (at..lines.len()).find(|&i| !lines[i].trim().is_empty());
            if let Some(next) =
                next.filter(|&n| marker(lines[n]).is_some_and(|m| m.ordered == first.ordered && m.indent <= first.indent + 1))
            {
                at = next;
            }
        }
        out.push_str(&format!("</{name}>"));
        at
    }

    fn inline(&mut self, text: &str) -> String {
        let mut out = String::new();
        let mut rest = text;
        let mut before = ' ';
        while let Some(c) = rest.chars().next() {
            let (html, len) = self.piece(rest, c, before);
            out.push_str(&html);
            before = rest[..len].chars().next_back().unwrap_or(' ');
            rest = &rest[len..];
        }
        out
    }

    /// The HTML of what stands at the start of `rest`, and how much of `rest` it took.
    fn piece(&mut self, rest: &str, c: char, before: char) -> (String, usize) {
        let word = before.is_alphanumeric();
        let found = match c {
            '\n' => Some(("<br>".to_owned(), 1)),
            '\\' => rest[1..].chars().next().filter(char::is_ascii_punctuation).map(|next| (escape(&next.to_string()), 2)),
            '`' => code(rest),
            '!' if rest.starts_with("![") => {
                self.link(&rest[1..]).map(|(alt, url, len)| (format!("<img src=\"{}\" alt=\"{}\">", escape(url), escape(alt)), len + 1))
            }
            '[' => self.link(rest).map(|(text, url, len)| (format!("<a href=\"{}\">{}</a>", escape(url), self.inline(text)), len)),
            '<' => self.angle(rest),
            '*' | '_' | '~' => self.emphasis(rest, before),
            '&' => {
                let end = rest.find(';').filter(|&e| e > 1 && e < 12 && rest[1..e].bytes().all(|b| b.is_ascii_alphanumeric() || b == b'#'));
                self.lossy |= end.is_some();
                end.map(|end| (rest[..=end].to_owned(), end + 1))
            }
            '@' if !word && !"_-./".contains(before) => login(&rest[1..]).map(|name| (mention(name, name), name.len() + 1)),
            'h' if !word => address(rest).map(|url| (format!("<a href=\"{0}\">{0}</a>", escape(url)), url.len())),
            _ => None,
        };
        found.unwrap_or_else(|| (escape(&c.to_string()), c.len_utf8()))
    }

    /// `[text](address)`: the text, the address and the length.
    fn link<'t>(&mut self, rest: &'t str) -> Option<(&'t str, &'t str, usize)> {
        let mut depth = 0;
        let close = rest.char_indices().find_map(|(at, c)| {
            depth += i32::from(c == '[') - i32::from(c == ']');
            (depth == 0).then_some(at)
        })?;
        let after = &rest[close + 1..];
        if after.starts_with(['[', ':']) {
            self.lossy = true;
        }
        let inside = after.strip_prefix('(')?;
        let mut depth = 1;
        let end = inside.char_indices().find_map(|(at, c)| {
            depth += i32::from(c == '(') - i32::from(c == ')');
            (depth == 0).then_some(at)
        })?;
        let mut parts = inside[..end].split_whitespace();
        let url = parts.next()?;
        // An address that runs something, such as `javascript:`, stays text.
        let scheme =
            url.split(['/', '?', '#']).next().and_then(|start| start.split_once(':')).map(|(scheme, _)| scheme.to_ascii_lowercase());
        if scheme.is_some_and(|s| !["http", "https", "mailto"].contains(&s.as_str())) {
            return None;
        }
        self.lossy |= parts.next().is_some() || url.starts_with('<');
        Some((&rest[1..close], url, close + end + 3))
    }

    fn angle(&mut self, rest: &str) -> Option<(String, usize)> {
        if let Some(inner) = rest.strip_prefix("<ins>")
            && let Some(end) = inner.find("</ins>")
        {
            return Some((format!("<u>{}</u>", self.inline(&inner[..end])), end + 11));
        }
        if rest.starts_with("<!--") {
            self.lossy = true;
            return rest.find("-->").map(|end| (String::new(), end + 3));
        }
        let end = rest.find('>')?;
        let inner = &rest[1..end];
        if address(inner) == Some(inner) {
            self.lossy = true;
            return Some((format!("<a href=\"{0}\">{0}</a>", escape(inner)), end + 1));
        }
        if !inner.starts_with(|c: char| c.is_ascii_alphabetic() || c == '/') {
            return None;
        }
        self.lossy = true;
        let line = inner.trim_end_matches(['/', ' ']).eq_ignore_ascii_case("br");
        Some((if line { "<br>".to_owned() } else { String::new() }, end + 1))
    }

    fn emphasis(&mut self, rest: &str, before: char) -> Option<(String, usize)> {
        if let Some(inner) = rest.strip_prefix("***")
            && let Some(end) = inner.find("***").filter(|&e| e > 0 && !inner.starts_with(' '))
        {
            return Some((format!("<strong><em>{}</em></strong>", self.inline(&inner[..end])), end + 6));
        }
        for (mark, name) in MARKS.iter().filter(|m| !m.1.is_empty()) {
            let Some(inner) = rest.strip_prefix(mark) else { continue };
            let sign = mark.chars().next()?;
            if inner.starts_with(char::is_whitespace) || inner.starts_with(sign) || sign == '_' && before.is_alphanumeric() {
                return None;
            }
            let end = inner.match_indices(mark).map(|(at, _)| at).find(|&at| {
                let (left, right) = (inner[..at].chars().next_back(), inner[at + mark.len()..].chars().next());
                left.is_some_and(|c| !c.is_whitespace() && (c != sign || mark.len() == 2) && c != '\\')
                    && right != Some(sign)
                    && !(sign == '_' && right.is_some_and(char::is_alphanumeric))
            })?;
            return Some((format!("<{name}>{}</{name}>", self.inline(&inner[..end])), end + 2 * mark.len()));
        }
        None
    }
}

fn code(rest: &str) -> Option<(String, usize)> {
    let count = rest.len() - rest.trim_start_matches('`').len();
    let (sign, inner) = rest.split_at(count);
    let end =
        inner.match_indices(sign).map(|(at, _)| at).find(|&at| !inner[at + count..].starts_with('`') && !inner[..at].ends_with('`'))?;
    let mut text = &inner[..end];
    if text.len() > 2 && text.starts_with(' ') && text.ends_with(' ') && !text.trim().is_empty() {
        text = &text[1..text.len() - 1];
    }
    Some((format!("<code>{}</code>", escape(&text.replace('\n', " "))), end + 2 * count))
}

/// The login at the start of the text.
fn login(text: &str) -> Option<&str> {
    let end = text.find(|c: char| !(c.is_ascii_alphanumeric() || c == '-')).unwrap_or(text.len());
    let name = text[..end].trim_end_matches('-');
    let whole = name.len() == end && !text[end..].starts_with(['/', '_', '@']);
    (whole && (1..40).contains(&name.len()) && !name.starts_with('-') && !name.contains("--")).then_some(name)
}

/// The web address at the start of the text, without the punctuation of the sentence.
fn address(text: &str) -> Option<&str> {
    if !text.starts_with("https://") && !text.starts_with("http://") {
        return None;
    }
    let end = text.find(|c: char| c.is_whitespace() || "<>\"`".contains(c)).unwrap_or(text.len());
    let mut url = &text[..end];
    loop {
        let shorter = url.trim_end_matches(['.', ',', ';', ':', '!', '?', '\'', '*', '_', '~', ']']);
        let shorter = if shorter.ends_with(')') && !shorter.contains('(') { &shorter[..shorter.len() - 1] } else { shorter };
        if shorter == url {
            break;
        }
        url = shorter;
    }
    (url.len() > 8).then_some(url)
}

/// Whether the text names this account, as in `@login`.
pub(crate) fn names(markdown: &str, account: &str) -> bool {
    let text = markdown.to_lowercase();
    let wanted = format!("@{}", account.to_lowercase());
    !account.is_empty()
        && text.match_indices(&wanted).any(|(at, _)| {
            let edge = |c: Option<char>| !c.is_some_and(|c| c.is_alphanumeric() || c == '-');
            edge(text[..at].chars().next_back()) && edge(text[at + wanted.len()..].chars().next())
        })
}

/// A mention from the editor of a pull request, `@<login>`, as GitHub writes it.
pub(crate) fn with_logins(markdown: &str) -> String {
    let mut out = String::new();
    let mut rest = markdown;
    while let Some(at) = rest.find("@<") {
        let after = &rest[at + 2..];
        let name = after.split('>').next().unwrap_or_default();
        out.push_str(&rest[..at]);
        if after.len() > name.len() && login(name) == Some(name) {
            out.push_str(&format!("@{name}"));
            rest = &after[name.len() + 1..];
        } else {
            out.push_str("@<");
            rest = after;
        }
    }
    out + rest
}

enum Node {
    Text(String),
    Tag(String, Vec<(String, String)>, Vec<Node>),
}

fn is_block(name: &str) -> bool {
    matches!(name, "p" | "div" | "ul" | "ol" | "li" | "blockquote" | "pre" | "hr" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6")
}

fn tree(html: &str) -> Vec<Node> {
    type Open = (String, Vec<(String, String)>, Vec<Node>);
    fn close(stack: &mut Vec<Open>, to: usize) {
        while stack.len() > to {
            if let Some((name, attributes, children)) = stack.pop()
                && let Some(parent) = stack.last_mut()
            {
                parent.2.push(Node::Tag(name, attributes, children));
            }
        }
    }
    let mut stack: Vec<Open> = vec![Default::default()];
    for event in tokens(html) {
        match event {
            Event::Text(text) => {
                if let Some(open) = stack.last_mut() {
                    open.2.push(Node::Text(text));
                }
            }
            Event::Start(name, attributes) => {
                // The end of a paragraph and of a list item may be left out.
                let list = stack.iter().rposition(|o| o.0 == "ul" || o.0 == "ol").unwrap_or_default();
                let ends = |o: &Open| o.0 == "p" && is_block(&name) || o.0 == "li" && name == "li";
                if let Some(at) = stack.iter().skip(list).position(ends) {
                    close(&mut stack, list + at);
                }
                let empty = ["br", "hr", "img"].contains(&name.as_str());
                stack.push((name, attributes, Vec::new()));
                if empty {
                    let to = stack.len() - 1;
                    close(&mut stack, to);
                }
            }
            Event::End(name) => {
                if let Some(at) = stack.iter().rposition(|o| o.0 == name).filter(|at| *at > 0) {
                    close(&mut stack, at);
                }
            }
        }
    }
    close(&mut stack, 1);
    stack.pop().map(|open| open.2).unwrap_or_default()
}

/// Writes Markdown. `None`: Markdown has nothing for a part, such as a text color.
pub fn to_markdown(html: &str) -> Option<String> {
    let nodes = tree(html);
    let safe = Writer { strict: true }.blocks(&nodes)?;
    // Most text needs no backslash. It stays away when both are read the same.
    let light = Writer { strict: false }.blocks(&nodes)?;
    Some(if shown(&light) == shown(&safe) { light } else { safe })
}

struct Writer {
    strict: bool,
}

impl Writer {
    fn blocks(&self, nodes: &[Node]) -> Option<String> {
        let mut out: Vec<String> = Vec::new();
        let mut run: Vec<&Node> = Vec::new();
        for node in nodes {
            match node {
                Node::Tag(name, _, children) if is_block(name) => {
                    self.flush(&mut run, &mut out)?;
                    out.push(self.block(name, children)?);
                }
                _ => run.push(node),
            }
        }
        self.flush(&mut run, &mut out)?;
        out.retain(|part| !part.trim().is_empty());
        Some(out.join("\n\n"))
    }

    fn flush(&self, run: &mut Vec<&Node>, out: &mut Vec<String>) -> Option<()> {
        let text = self.inline(&std::mem::take(run))?;
        let lines: Vec<String> = text.trim_matches([' ', '\n']).lines().map(|l| self.guarded(l.trim())).collect();
        out.push(lines.join("\n"));
        Some(())
    }

    /// A line of text that looks like a list, a heading or a quote stays text.
    fn guarded(&self, line: &str) -> String {
        if !self.strict || !(starts_block(line) || marker(line).is_some()) || line.is_empty() {
            return line.to_owned();
        }
        let digits = line.len() - line.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        format!("{}\\{}", &line[..digits], &line[digits..])
    }

    fn block(&self, name: &str, children: &[Node]) -> Option<String> {
        let all: Vec<&Node> = children.iter().collect();
        Some(match name {
            "hr" => "---".to_owned(),
            "pre" => {
                let text = raw(children);
                let mut sign = "```".to_owned();
                while text.contains(&sign) {
                    sign.push('`');
                }
                format!("{sign}\n{}\n{sign}", text.trim_end_matches('\n'))
            }
            "ul" | "ol" => self.list(name == "ol", children)?,
            "blockquote" => self.blocks(children)?.lines().map(|l| format!("> {l}").trim_end().to_owned()).collect::<Vec<_>>().join("\n"),
            _ => match name.strip_prefix('h').and_then(|level| level.parse::<usize>().ok()) {
                Some(level) => format!("{} {}", "#".repeat(level), self.inline(&all)?.replace('\n', " ").trim()),
                None => self.blocks(children)?,
            },
        })
    }

    fn list(&self, ordered: bool, items: &[Node]) -> Option<String> {
        let mut out = Vec::new();
        for item in items {
            let Node::Tag(name, _, children) = item else { continue };
            if name != "li" {
                // A list that stands directly in a list.
                out.push(self.block(name, children)?.lines().map(|l| format!("  {l}")).collect::<Vec<_>>().join("\n"));
                continue;
            }
            let sign = if ordered { format!("{}. ", out.len() + 1) } else { "- ".to_owned() };
            let indent = " ".repeat(sign.len());
            // The parts of an item stand below each other without an empty line.
            let text = self.blocks(children)?.replace("\n\n", "\n");
            out.push(format!("{sign}{}", text.replace('\n', &format!("\n{indent}"))));
        }
        Some(out.join("\n"))
    }

    fn inline(&self, nodes: &[&Node]) -> Option<String> {
        let mut out = String::new();
        for node in nodes {
            match node {
                Node::Text(text) => out.push_str(&self.text(text, &out)),
                Node::Tag(name, attributes, children) => out.push_str(&self.tag(name, attributes, children)?),
            }
        }
        Some(out)
    }

    fn text(&self, text: &str, before: &str) -> String {
        let mut flat = String::new();
        let mut skip = 0;
        for (at, c) in text.char_indices() {
            if at < skip {
                continue;
            }
            // The address of a page is a link in Markdown too.
            if let Some(url) = address(&text[at..]).filter(|_| !flat.ends_with(char::is_alphanumeric)) {
                flat.push_str(url);
                skip = at + url.len();
                continue;
            }
            let space = c.is_whitespace();
            let after_space = flat.chars().next_back().or(before.chars().next_back()).is_some_and(char::is_whitespace);
            match c {
                _ if space && after_space => {}
                _ if space => flat.push(' '),
                '\\' | '`' | '*' | '_' | '~' | '[' | ']' | '<' | '>' | '&' | '!' if self.strict => {
                    flat.push('\\');
                    flat.push(c);
                }
                _ => flat.push(c),
            }
        }
        flat
    }

    fn tag(&self, name: &str, attributes: &[(String, String)], children: &[Node]) -> Option<String> {
        let value = |wanted: &str| attributes.iter().find(|a| a.0 == wanted).map(|a| a.1.as_str());
        let all: Vec<&Node> = children.iter().collect();
        let mut marks: Vec<(&str, &str)> = Vec::new();
        for part in value("style").unwrap_or_default().split(';').filter(|p| !p.trim().is_empty()) {
            let (property, set) = part.split_once(':')?;
            match (property.trim(), set.trim()) {
                ("font-weight", w) if w.starts_with("bold") || w.parse::<u16>().is_ok_and(|w| w >= 600) => marks.push(("**", "**")),
                ("font-style", "italic" | "oblique") => marks.push(("*", "*")),
                ("text-decoration" | "text-decoration-line", "line-through") => marks.push(("~~", "~~")),
                ("text-decoration" | "text-decoration-line", "underline") => marks.push(("<ins>", "</ins>")),
                ("font-weight" | "font-style", _) | ("text-decoration" | "text-decoration-line", "none") => {}
                _ => return None,
            }
        }
        match name {
            "br" => return Some("\n".to_owned()),
            "img" => return Some(format!("![{}]({})", value("alt").unwrap_or_default(), value("src")?)),
            "code" => {
                let text = raw(children);
                let mut sign = "`".to_owned();
                while text.contains(&sign) {
                    sign.push('`');
                }
                let gap = if text.starts_with('`') || text.ends_with('`') { " " } else { "" };
                return Some(format!("{sign}{gap}{text}{gap}{sign}"));
            }
            "a" => {
                if let Some(id) = value("data-vss-mention").and_then(|v| v.rsplit(',').next()) {
                    return Some(format!("@{id}"));
                }
                let href = value("href").unwrap_or_default();
                let text = self.inline(&all)?;
                let bare = raw(children) == href && address(href) == Some(href);
                return Some(if href.is_empty() || bare && text.is_empty() {
                    text
                } else if bare {
                    href.to_owned()
                } else {
                    format!("[{text}]({})", href.replace(' ', "%20").replace('(', "%28").replace(')', "%29"))
                });
            }
            "b" | "strong" => marks.push(("**", "**")),
            "i" | "em" => marks.push(("*", "*")),
            "s" | "del" | "strike" => marks.push(("~~", "~~")),
            "u" | "ins" => marks.push(("<ins>", "</ins>")),
            "font" if value("color").is_some() => return None,
            _ => {}
        }
        let text = self.inline(&all)?;
        // The signs stand against the words, so the spaces go outside.
        let inner = text.trim();
        if inner.is_empty() || marks.is_empty() {
            return Some(text);
        }
        let start = text.len() - text.trim_start().len();
        let (open, end): (String, String) = (marks.iter().map(|m| m.0).collect(), marks.iter().rev().map(|m| m.1).collect());
        Some(format!("{}{open}{inner}{end}{}", &text[..start], &text[start + inner.len()..]))
    }
}

/// The text of code, where each space counts.
fn raw(nodes: &[Node]) -> String {
    nodes
        .iter()
        .map(|node| match node {
            Node::Text(text) => text.clone(),
            Node::Tag(name, _, _) if name == "br" => "\n".to_owned(),
            Node::Tag(_, _, children) => raw(children),
        })
        .collect()
}
