//! The other way of `gitlab_text.rs`: HTML of the editor becomes the Markdown of GitLab.

use crate::connectors::gitlab_text::{Block, Inline, Item, Start, bare_address, heading_level, is_underline, item_mark, start, tidy};
use crate::html::{Event, tokens};

pub(crate) type Attributes = [(String, String)];

pub(crate) fn value(attributes: &Attributes, name: &str) -> String {
    attributes.iter().find(|a| a.0 == name).map(|a| a.1.clone()).unwrap_or_default()
}

/// Reads HTML of the editor. An error says what Markdown cannot hold.
pub(crate) struct Page<'a> {
    events: Vec<Event>,
    at: usize,
    /// The username behind the id of a mention.
    who: &'a dyn Fn(&str) -> Option<String>,
}

pub(crate) const NO_PLACE: &str = "a part of it has no form in Markdown";

impl Page<'_> {
    pub(crate) fn read(html: &str, who: &dyn Fn(&str) -> Option<String>) -> Result<Vec<Block>, String> {
        Page { events: tokens(html), at: 0, who }.blocks("")
    }

    fn next(&mut self) -> Option<Event> {
        let event = self.events.get_mut(self.at).map(|e| std::mem::replace(e, Event::Text(String::new())));
        self.at += 1;
        event
    }

    fn blocks(&mut self, until: &str) -> Result<Vec<Block>, String> {
        fn flush(out: &mut Vec<Block>, line: &mut Vec<Inline>) {
            let line = tidy(std::mem::take(line), true);
            if !line.is_empty() {
                out.push(Block::Text(line));
            }
        }
        let (mut out, mut line) = (Vec::new(), Vec::new());
        while let Some(event) = self.next() {
            let name = match &event {
                Event::End(name) if name == until => break,
                Event::End(_) => continue,
                Event::Start(name, _) => name.clone(),
                Event::Text(_) => String::new(),
            };
            let block = match name.as_str() {
                "p" | "div" => {
                    flush(&mut out, &mut line);
                    out.extend(self.blocks(&name)?);
                    continue;
                }
                "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                    let text = tidy(self.inlines(&name)?, true);
                    if text.contains(&Inline::Break) {
                        return Err("a heading has one line".into());
                    }
                    if text.is_empty() {
                        continue;
                    }
                    Block::Heading(name[1..].parse().unwrap_or(1), text)
                }
                "ul" | "ol" => {
                    flush(&mut out, &mut line);
                    let items = self.items(&name)?;
                    match out.last_mut() {
                        Some(Block::List(ordered, old)) if *ordered == (name == "ol") => old.extend(items),
                        _ => out.push(Block::List(name == "ol", items)),
                    }
                    continue;
                }
                "blockquote" => Block::Quote(self.blocks(&name)?),
                "pre" => Block::Code(self.raw(&name)),
                "hr" => Block::Rule,
                _ => {
                    line.extend(self.inline(event)?);
                    continue;
                }
            };
            flush(&mut out, &mut line);
            out.push(block);
        }
        flush(&mut out, &mut line);
        Ok(out)
    }

    fn items(&mut self, until: &str) -> Result<Vec<Item>, String> {
        let mut out: Vec<Item> = Vec::new();
        while let Some(event) = self.next() {
            match event {
                Event::End(name) if name == until => break,
                Event::Start(name, _) if name == "li" => {
                    let mut item = Item::default();
                    for block in self.blocks("li")? {
                        match block {
                            Block::Text(text) if item.lists.is_empty() => {
                                if !item.text.is_empty() {
                                    item.text.push(Inline::Break);
                                }
                                item.text.extend(text);
                            }
                            list @ Block::List(..) => item.lists.push(list),
                            _ => return Err(NO_PLACE.into()),
                        }
                    }
                    out.push(item);
                }
                // A list right inside a list belongs to the item before it.
                Event::Start(name, _) if name == "ul" || name == "ol" => {
                    let inner = Block::List(name == "ol", self.items(&name)?);
                    if out.is_empty() {
                        out.push(Item::default());
                    }
                    out.last_mut().ok_or(NO_PLACE)?.lists.push(inner);
                }
                Event::Text(text) if text.trim().is_empty() => {}
                Event::End(_) => {}
                _ => return Err(NO_PLACE.into()),
            }
        }
        Ok(out)
    }

    fn raw(&mut self, until: &str) -> String {
        let mut out = String::new();
        while let Some(event) = self.next() {
            match event {
                Event::End(name) if name == until => break,
                Event::Start(name, _) if name == "br" => out.push('\n'),
                Event::Text(text) => out.push_str(&text),
                _ => {}
            }
        }
        out
    }

    fn inlines(&mut self, until: &str) -> Result<Vec<Inline>, String> {
        let mut out = Vec::new();
        while let Some(event) = self.next() {
            match event {
                Event::End(name) if name == until => break,
                Event::End(_) => {}
                other => out.extend(self.inline(other)?),
            }
        }
        Ok(out)
    }

    fn inline(&mut self, event: Event) -> Result<Vec<Inline>, String> {
        let (name, attributes) = match event {
            Event::Text(text) => return Ok(vec![Inline::Text(text)]),
            Event::End(_) => return Ok(Vec::new()),
            Event::Start(name, attributes) => (name, attributes),
        };
        Ok(match name.as_str() {
            "br" => vec![Inline::Break],
            "img" => vec![Inline::Image(value(&attributes, "src"), value(&attributes, "alt"))],
            "b" | "strong" => vec![Inline::Strong(self.inlines(&name)?)],
            "i" | "em" => vec![Inline::Slanted(self.inlines(&name)?)],
            "s" | "strike" | "del" => vec![Inline::Struck(self.inlines(&name)?)],
            "code" => vec![Inline::Code(self.raw(&name))],
            "a" => {
                let named = value(&attributes, "data-vss-mention");
                let inner = self.inlines("a")?;
                if named.is_empty() {
                    return Ok(vec![Inline::Link(value(&attributes, "href"), inner)]);
                }
                let id = named.rsplit(',').next().unwrap_or_default().trim();
                let user = (self.who)(id).ok_or("the person in a mention was not found")?;
                vec![Inline::Text(format!("@{user}"))]
            }
            "span" => {
                let style = value(&attributes, "style").to_lowercase();
                let mut inner = self.inlines("span")?;
                for rule in style.split(';').filter(|r| !r.trim().is_empty()) {
                    let (name, value) = rule.split_once(':').unwrap_or_default();
                    let heavy = value.trim().parse::<u16>().map_or(value.contains("bold"), |n| n >= 600);
                    inner = match name.trim() {
                        "font-weight" if heavy => vec![Inline::Strong(inner)],
                        "font-style" if !value.contains("normal") => vec![Inline::Slanted(inner)],
                        "text-decoration" | "text-decoration-line" if value.contains("line-through") => vec![Inline::Struck(inner)],
                        "font-weight" | "font-style" => inner,
                        _ => return Err("it has no underline and no text color".into()),
                    };
                }
                inner
            }
            "u" | "ins" | "font" => return Err("it has no underline and no text color".into()),
            _ => return Err(NO_PLACE.into()),
        })
    }
}

fn entity(text: &str) -> bool {
    text.find(';').is_some_and(|end| (2..10).contains(&end) && text[..end].bytes().all(|b| b.is_ascii_alphanumeric() || b == b'#'))
}

/// Text that must stay text. `starts`: it stands at the start of a line.
fn plain(text: &str, starts: bool) -> String {
    let mut out = String::with_capacity(text.len());
    if starts {
        let digits = text.bytes().take_while(u8::is_ascii_digit).count();
        if item_mark(text).is_some_and(|m| m.1) {
            let (number, rest) = text.split_at(digits);
            return format!("{number}\\{}", plain(rest, false));
        }
        let command = text.starts_with('/') && text[1..].starts_with(|c: char| c.is_ascii_alphabetic());
        let mark = item_mark(text).is_some() || heading_level(text) > 0 || text.starts_with('>') || start(text) == Start::Rule;
        if command || (mark && !text.starts_with(['*', '_'])) || is_underline(text) {
            out.push('\\');
        }
    }
    let mut before = ' ';
    for (at, c) in text.char_indices() {
        let rest = &text[at + c.len_utf8()..];
        let next = rest.chars().next().unwrap_or(' ');
        let special = match c {
            '*' | '`' | '[' | ']' => true,
            '<' => next.is_ascii_alphabetic() || "/!".contains(next),
            '\\' => next.is_ascii_punctuation(),
            '_' => !(before.is_alphanumeric() && next.is_alphanumeric()),
            '~' => before == '~' || next == '~',
            '&' => entity(rest),
            _ => false,
        };
        if special {
            out.push('\\');
        }
        out.push(c);
        before = c;
    }
    out
}

fn address_md(address: &str, base: &str) -> String {
    let own = address.strip_prefix(base).filter(|rest| !base.is_empty() && rest.starts_with("/uploads/")).unwrap_or(address);
    if own.is_empty() || own.contains([' ', '(', ')']) { format!("<{own}>") } else { own.to_owned() }
}

fn line_md(line: &[Inline], base: &str, starts: bool) -> String {
    let mut out = String::new();
    let mut starts = starts;
    for one in line {
        match one {
            Inline::Text(text) => out.push_str(&plain(text, starts)),
            Inline::Code(text) => {
                let longest = text.split(|c| c != '`').map(str::len).max().unwrap_or_default();
                let mark = "`".repeat(longest + 1);
                let pad = if text.starts_with(['`', ' ']) || text.ends_with(['`', ' ']) { " " } else { "" };
                out.push_str(&format!("{mark}{pad}{text}{pad}{mark}"));
            }
            Inline::Strong(inner) => out.push_str(&format!("**{}**", line_md(inner, base, false))),
            Inline::Slanted(inner) => out.push_str(&format!("*{}*", line_md(inner, base, false))),
            Inline::Struck(inner) => out.push_str(&format!("~~{}~~", line_md(inner, base, false))),
            Inline::Link(address, inner) => {
                let bare: Vec<char> = address.chars().collect();
                let same = inner.as_slice() == [Inline::Text(address.clone())] && bare_address(&bare, 0) == Some(bare.len());
                if same {
                    out.push_str(address);
                } else {
                    out.push_str(&format!("[{}]({})", line_md(inner, base, false), address_md(address, base)));
                }
            }
            Inline::Image(address, name) => out.push_str(&format!("![{}]({})", name.replace([']', '['], ""), address_md(address, base))),
            Inline::Break => out.push_str("\\\n"),
        }
        starts = matches!(one, Inline::Break);
    }
    out
}

pub(crate) fn block_md(block: &Block, base: &str) -> String {
    let all = |blocks: &[Block]| blocks.iter().map(|b| block_md(b, base)).collect::<Vec<_>>().join("\n\n");
    match block {
        Block::Text(line) => line_md(line, base, true),
        Block::Heading(level, line) => format!("{} {}", "#".repeat(*level), line_md(line, base, false)),
        Block::Code(text) => {
            let longest = text.lines().map(|l| l.trim_start().bytes().take_while(|b| *b == b'`').count()).max().unwrap_or_default();
            let mark = "`".repeat(longest.max(2) + 1);
            format!("{mark}\n{text}\n{mark}")
        }
        Block::Quote(inner) => {
            all(inner).lines().map(|l| if l.is_empty() { ">".to_owned() } else { format!("> {l}") }).collect::<Vec<_>>().join("\n")
        }
        Block::List(ordered, items) => {
            let row = |(at, item): (usize, &Item)| {
                let mark = if *ordered { format!("{}. ", at + 1) } else { "- ".to_owned() };
                let gap = " ".repeat(mark.len());
                let mut lines = vec![line_md(&item.text, base, true)];
                lines.extend(item.lists.iter().map(|l| block_md(l, base)));
                format!("{mark}{}", lines.join("\n").replace('\n', &format!("\n{gap}")))
            };
            items.iter().enumerate().map(row).collect::<Vec<_>>().join("\n")
        }
        Block::Table(_) => String::new(),
        Block::Rule => "---".to_owned(),
    }
}
