use std::cell::RefCell;
use std::collections::BTreeSet;

use html5ever::tendril::StrTendril;
use html5ever::tokenizer::{BufferQueue, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts};
use rune::{HtmlImage, HtmlOptions, HtmlPill, TextEdit};

pub fn through_rune(html: &str) -> String {
    let import = HtmlOptions::default()
        .allow_color(true)
        .import_images(|src, alt| Some(HtmlPill::from_alt(src, alt)));
    let export = HtmlOptions::default().export_images(|id, label| Some(HtmlImage::new(id).pill_alt(label)));
    TextEdit::from_html_with(html, import).to_html_with(export)
}

#[derive(Default)]
struct Sink(RefCell<Fingerprint>);

#[derive(Default)]
struct Fingerprint {
    stack: Vec<(String, Vec<String>)>,
    out: Vec<String>,
    broken: bool,
    space: bool,
}

fn marks(name: &str, attributes: &[(String, String)]) -> Vec<String> {
    let mut found = Vec::new();
    match name {
        "b" | "strong" => found.push("bold".to_string()),
        "i" | "em" => found.push("italic".into()),
        "u" | "ins" => found.push("underline".into()),
        "s" | "del" | "strike" => found.push("strike".into()),
        "code" => found.push("code".into()),
        _ => {}
    }
    for (key, value) in attributes {
        match (name, key.as_str()) {
            ("a", "href") => found.push(format!("link {}", value.trim())),
            ("font", "color") => found.push(format!("color {}", color(value))),
            (_, "style") => {
                for declaration in value.split(';') {
                    let Some((property, value)) = declaration.split_once(':') else { continue };
                    let (property, value) = (property.trim().to_lowercase(), value.trim().to_lowercase());
                    match property.as_str() {
                        "font-weight" if value == "normal" || value == "lighter" || value.parse::<u16>().is_ok_and(|w| w < 600) => {
                            found.push("-bold".into());
                        }
                        "font-style" if value == "normal" => found.push("-italic".into()),
                        "font-weight" if value.starts_with("bold") || value.parse::<u16>().is_ok_and(|w| w >= 600) => {
                            found.push("bold".into());
                        }
                        "font-style" if value == "italic" || value == "oblique" => found.push("italic".into()),
                        "text-decoration" | "text-decoration-line" => {
                            if value.contains("underline") {
                                found.push("underline".into());
                            }
                            if value.contains("line-through") {
                                found.push("strike".into());
                            }
                        }
                        "color" => found.push(format!("color {}", color(&value))),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    found
}

fn color(value: &str) -> String {
    let value = value.trim().to_lowercase();
    if let Some(inner) = value.strip_prefix("rgb(").or_else(|| value.strip_prefix("rgba(")) {
        let c: Vec<u8> = inner.trim_end_matches(')').split(',').take(3).filter_map(|p| p.trim().parse().ok()).collect();
        if c.len() == 3 {
            return format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]);
        }
    }
    let named = [("red", "#ff0000"), ("black", "#000000"), ("white", "#ffffff"), ("blue", "#0000ff")];
    named.iter().find(|n| n.0 == value).map_or(value.clone(), |n| n.1.to_string())
}

fn is_block(name: &str) -> bool {
    ["p", "div", "br", "li", "ul", "ol", "blockquote", "pre", "hr", "table", "tr", "td"].contains(&name)
        || name.len() == 2 && name.starts_with('h')
}

impl Fingerprint {
    fn close_block(&mut self, index: usize) {
        let inline: Vec<(String, Vec<String>)> =
            self.stack.split_off(index).into_iter().filter(|f| !is_block(&f.0)).collect();
        self.stack.extend(inline);
    }

    fn text(&mut self, text: &str) {
        let context = self.context();
        let preformatted = self.stack.iter().any(|f| f.0 == "pre");
        for c in text.chars() {
            if preformatted && c == '\n' {
                self.broken = true;
                continue;
            }
            if c.is_ascii_whitespace() {
                self.space = true;
                continue;
            }
            let space = std::mem::take(&mut self.space);
            if std::mem::take(&mut self.broken) {
                self.out.push("break".into());
            } else if space && !self.out.is_empty() {
                self.out.push("space".into());
            }
            self.out.push(format!("{c} {context}"));
        }
    }

    fn context(&self) -> String {
        let has = |n: &str| self.stack.iter().any(|f| f.0 == n);
        let lists: Vec<&str> =
            self.stack.iter().filter(|f| f.0 == "ul" || f.0 == "ol").map(|f| f.0.as_str()).collect();
        let mut marks: BTreeSet<&str> = BTreeSet::new();
        for mark in self.stack.iter().flat_map(|f| f.1.iter()) {
            match mark.strip_prefix('-') {
                Some(removed) => {
                    marks.remove(removed);
                }
                None => {
                    marks.insert(mark);
                }
            }
        }
        if has("pre") {
            marks.remove("code");
        }
        let item = if has("li") { format!("item {} {:?}", lists.len(), lists.last()) } else { String::new() };
        let heading = self.stack.iter().find(|f| f.0.len() == 2 && f.0.starts_with('h') && f.0 != "hr");
        let quotes = self.stack.iter().filter(|f| f.0 == "blockquote").count();
        format!("{item}|{quotes}|{}|{}|{marks:?}", has("pre"), heading.map_or("", |h| h.0.as_str()))
    }
}

impl TokenSink for Sink {
    type Handle = ();

    fn process_token(&self, token: Token, _: u64) -> TokenSinkResult<()> {
        let mut state = self.0.borrow_mut();
        match token {
            Token::TagToken(tag) => {
                let name = tag.name.to_string();
                let block = is_block(&name);
                state.broken |= block;
                let attributes: Vec<(String, String)> =
                    tag.attrs.iter().map(|a| (a.name.local.to_string(), a.value.to_string())).collect();
                if tag.kind == TagKind::EndTag {
                    if let Some(index) = state.stack.iter().rposition(|f| f.0 == name) {
                        if block {
                            state.close_block(index);
                        } else {
                            state.stack.remove(index);
                        }
                    }
                } else if name == "img" {
                    let value = |key: &str| {
                        attributes.iter().find(|a| a.0 == key).map_or(String::new(), |a| a.1.clone())
                    };
                    let context = state.context();
                    let size = format!("{} {}", value("width"), value("height"));
                    state.out.push(format!("image {} {} {size} {context}", value("src"), value("alt")));
                } else if name == "hr" {
                    state.out.push("rule".into());
                } else if name != "br" {
                    if name == "li" {
                        let list = state.stack.iter().rposition(|f| f.0 == "ul" || f.0 == "ol").map_or(0, |i| i + 1);
                        if let Some(index) = state.stack[list..].iter().position(|f| f.0 == "li") {
                            state.close_block(list + index);
                        }
                    }
                    if block && let Some(index) = state.stack.iter().rposition(|f| f.0 == "p") {
                        state.stack.remove(index);
                    }
                    let found = marks(&name, &attributes);
                    state.stack.push((name, found));
                }
            }
            Token::CharacterTokens(text) => state.text(&text),
            _ => {}
        }
        TokenSinkResult::Continue
    }
}

pub fn fingerprint(html: &str) -> Vec<String> {
    let tokenizer = Tokenizer::new(Sink::default(), TokenizerOpts::default());
    let input = BufferQueue::default();
    input.push_back(StrTendril::from(html));
    let _ = tokenizer.feed(&input);
    tokenizer.end();
    let mut out = tokenizer.sink.0.take().out;
    if out.first().is_some_and(|entry| entry == "break") {
        out.remove(0);
    }
    out
}
