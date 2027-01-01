//! Rich text of Jira. Jira keeps the Atlassian Document Format (ADF), the app edits HTML.
//!
//! A block that HTML cannot hold without a loss (a panel, a table, a picture) shows with the attribute
//! `data-adf` and its place in the document. The editor of the app keeps such a block as it is, and on
//! the way back the original block is put there again. So a change never loses what it did not touch.

use std::cell::RefCell;

use html5ever::tendril::StrTendril;
use html5ever::tokenizer::{BufferQueue, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts};
use serde_json::{Map, Value, json};

use crate::ado_http::read_helpers::{list, number, text};
use crate::html::{can_write, escape, mention};

const KEPT: &str = "data-adf";
const MENTION: &str = "data-vss-mention";
const MENTION_START: &str = "version:2.0,";

const COLORS: [(&str, &str); 18] = [
    ("aqua", "#00ffff"),
    ("black", "#000000"),
    ("blue", "#0000ff"),
    ("fuchsia", "#ff00ff"),
    ("gray", "#808080"),
    ("green", "#008000"),
    ("grey", "#808080"),
    ("lime", "#00ff00"),
    ("maroon", "#800000"),
    ("navy", "#000080"),
    ("olive", "#808000"),
    ("orange", "#ffa500"),
    ("purple", "#800080"),
    ("red", "#ff0000"),
    ("silver", "#c0c0c0"),
    ("teal", "#008080"),
    ("white", "#ffffff"),
    ("yellow", "#ffff00"),
];

fn kind(node: &Value) -> &str {
    node.get("type").and_then(Value::as_str).unwrap_or_default()
}

fn inside(node: &Value) -> &[Value] {
    list(node, "content")
}

/// The document as HTML. Text that is not a document shows as it is.
pub(crate) fn to_html(doc: &Value) -> String {
    match doc {
        Value::String(plain) if !plain.trim().is_empty() => {
            plain.lines().map(|line| format!("<p>{}</p>", if line.trim().is_empty() { "<br>".into() } else { escape(line) })).collect()
        }
        Value::Object(_) => inside(doc).iter().enumerate().map(|(at, node)| top(at, node)).collect(),
        _ => String::new(),
    }
}

/// If the app can change all of this text.
pub(crate) fn editable(html: &str) -> bool {
    can_write(html)
}

fn top(at: usize, node: &Value) -> String {
    let html = block(node);
    let same = || from_html(&html, None).is_ok_and(|back| normal(&back) == normal(&json!({"type": "doc", "content": [node]})));
    if can_write(&html) && same() {
        return html;
    }
    // The attribute goes into the first tag, which holds the whole block.
    let end = html.find(['>', ' ']).unwrap_or_default();
    format!("{} {KEPT}=\"{at}\"{}", &html[..end], &html[end..])
}

fn blocks(nodes: &[Value]) -> String {
    nodes.iter().map(block).collect()
}

fn block(node: &Value) -> String {
    let content = inside(node);
    match kind(node) {
        "paragraph" if content.is_empty() => "<p><br></p>".into(),
        "paragraph" => format!("<p>{}</p>", inline(content)),
        "heading" => {
            let level = number(node, "/attrs/level").unwrap_or(1).clamp(1, 6);
            format!("<h{level}>{}</h{level}>", inline(content))
        }
        "bulletList" | "decisionList" => format!("<ul>{}</ul>", items(content)),
        "orderedList" => format!("<ol>{}</ol>", items(content)),
        "taskList" => format!("<ul>{}</ul>", items(content)),
        "codeBlock" => format!("<pre><code>{}</code></pre>", escape(&words(node))),
        "blockquote" | "panel" | "layoutSection" | "layoutColumn" | "bodiedExtension" | "bodiedSyncBlock" => {
            format!("<blockquote>{}</blockquote>", blocks(content))
        }
        "expand" | "nestedExpand" => {
            format!("<blockquote><p><strong>{}</strong></p>{}</blockquote>", escape(&text(node, "/attrs/title")), blocks(content))
        }
        "rule" => "<hr>".into(),
        "table" => format!("<table>{}</table>", content.iter().map(row).collect::<String>()),
        "mediaSingle" | "mediaGroup" => {
            let shown = content.iter().map(|n| if kind(n) == "caption" { inline(inside(n)) } else { inline_node(n) });
            format!("<p>{}</p>", shown.collect::<Vec<_>>().join(" "))
        }
        "blockCard" | "embedCard" => format!("<p>{}</p>", card(node)),
        _ => {
            let said = words(node);
            format!("<p>{}</p>", if said.trim().is_empty() { "[Only Jira can show this part]".into() } else { escape(&said) })
        }
    }
}

fn items(nodes: &[Value]) -> String {
    let item = |node: &Value| match (kind(node), inside(node)) {
        ("listItem", [first, rest @ ..]) if kind(first) == "paragraph" => format!("<li>{}{}</li>", inline(inside(first)), blocks(rest)),
        ("listItem", content) => format!("<li>{}</li>", blocks(content)),
        ("taskItem", content) => {
            format!("<li>{} {}</li>", if text(node, "/attrs/state") == "DONE" { "[x]" } else { "[ ]" }, inline(content))
        }
        ("decisionItem", content) => format!("<li>{}</li>", inline(content)),
        _ => format!("<li>{}</li>", block(node)),
    };
    nodes.iter().map(item).collect()
}

fn row(node: &Value) -> String {
    let cell = |cell: &Value| {
        let tag = if kind(cell) == "tableHeader" { "th" } else { "td" };
        format!("<{tag}>{}</{tag}>", blocks(inside(cell)))
    };
    format!("<tr>{}</tr>", inside(node).iter().map(cell).collect::<String>())
}

fn card(node: &Value) -> String {
    let url = text(node, "/attrs/url");
    if url.is_empty() { "[A link that only Jira can show]".into() } else { format!("<a href=\"{0}\">{0}</a>", escape(&url)) }
}

fn inline(nodes: &[Value]) -> String {
    nodes.iter().map(inline_node).collect()
}

fn inline_node(node: &Value) -> String {
    match kind(node) {
        "text" => marked(node),
        "hardBreak" => "<br>".into(),
        "mention" => mention(&text(node, "/attrs/id"), name_of(node).trim_start_matches('@')),
        "emoji" => escape(&emoji(node)),
        "date" => {
            let at = text(node, "/attrs/timestamp").parse::<i64>().map(crate::dates::iso).unwrap_or_default();
            escape(at.get(..10).unwrap_or("[date]"))
        }
        "status" => format!("<strong>{}</strong>", escape(&text(node, "/attrs/text"))),
        "inlineCard" => card(node),
        "media" | "mediaInline" => match (text(node, "/attrs/url"), text(node, "/attrs/alt")) {
            (url, alt) if !url.is_empty() => {
                format!("<a href=\"{}\">{}</a>", escape(&url), escape(if alt.is_empty() { &url } else { &alt }))
            }
            (_, alt) if !alt.is_empty() => format!("[File: {}]", escape(&alt)),
            _ => "[A file. Open the issue in Jira to see it]".into(),
        },
        _ => {
            let said = words(node);
            if said.is_empty() { "[Only Jira can show this part]".into() } else { escape(&said) }
        }
    }
}

fn name_of(node: &Value) -> String {
    let name = text(node, "/attrs/text");
    if name.is_empty() { "someone".into() } else { name }
}

fn emoji(node: &Value) -> String {
    let shown = text(node, "/attrs/text");
    if shown.is_empty() { text(node, "/attrs/shortName") } else { shown }
}

fn marked(node: &Value) -> String {
    let mut html = escape(node.get("text").and_then(Value::as_str).unwrap_or_default());
    for mark in list(node, "marks").iter().rev() {
        let (open, close) = match kind(mark) {
            "strong" => ("<strong>".to_owned(), "</strong>"),
            "em" => ("<em>".to_owned(), "</em>"),
            "underline" => ("<u>".to_owned(), "</u>"),
            "strike" => ("<s>".to_owned(), "</s>"),
            "code" => ("<code>".to_owned(), "</code>"),
            "link" => (format!("<a href=\"{}\">", escape(&text(mark, "/attrs/href"))), "</a>"),
            "textColor" => (format!("<span style=\"color:{}\">", escape(&text(mark, "/attrs/color"))), "</span>"),
            _ => continue,
        };
        html = format!("{open}{html}{close}");
    }
    html
}

/// All words in a node, for what has no HTML of its own and for search.
fn words(node: &Value) -> String {
    match kind(node) {
        "text" => node.get("text").and_then(Value::as_str).unwrap_or_default().to_owned(),
        "hardBreak" => "\n".into(),
        "mention" => name_of(node),
        "emoji" => emoji(node),
        _ => inside(node).iter().map(words).collect(),
    }
}

/// If somebody mentions this account in the document.
pub(crate) fn mentions(doc: &Value, id: &str) -> bool {
    kind(doc) == "mention" && text(doc, "/attrs/id") == id || inside(doc).iter().any(|node| mentions(node, id))
}

/// If two documents say the same with the same formatting.
pub(crate) fn same(a: &Value, b: &Value) -> bool {
    normal(a) == normal(b)
}

/// A document without what makes no difference to a reader: ids of the editor, the order of marks, double spaces.
fn normal(node: &Value) -> Value {
    let mut out = Map::new();
    out.insert("type".into(), json!(kind(node)));
    match kind(node) {
        "text" => {
            let said = node.get("text").and_then(Value::as_str).unwrap_or_default();
            let mut marks: Vec<Value> = list(node, "marks").to_vec();
            marks.iter_mut().filter(|m| kind(m) == "textColor").for_each(|m| {
                m["attrs"]["color"] = json!(text(m, "/attrs/color").to_lowercase());
            });
            marks.sort_by_key(|m| kind(m).to_owned());
            out.insert("text".into(), json!(said));
            out.insert("marks".into(), Value::Array(marks));
            return Value::Object(out);
        }
        // Jira shows the character itself in the same way.
        "emoji" if !emoji(node).starts_with(':') => return json!({"type": "text", "text": emoji(node), "marks": []}),
        "mention" => {
            out.insert("id".into(), json!(text(node, "/attrs/id")));
            return Value::Object(out);
        }
        "inlineCard" if !text(node, "/attrs/url").is_empty() => {
            let url = text(node, "/attrs/url");
            return json!({"type": "text", "text": url, "marks": [{"type": "link", "attrs": {"href": url}}]});
        }
        _ => {}
    }
    let mut attrs = node.get("attrs").and_then(Value::as_object).cloned().unwrap_or_default();
    attrs.retain(|name, value| name != "localId" && !value.is_null());
    if kind(node) == "orderedList" && attrs.get("order") == Some(&json!(1)) {
        attrs.remove("order");
    }
    if !attrs.is_empty() {
        out.insert("attrs".into(), Value::Object(attrs));
    }
    if !list(node, "marks").is_empty() {
        out.insert("marks".into(), node["marks"].clone());
    }
    let code = kind(node) == "codeBlock";
    let mut content: Vec<Value> = Vec::new();
    for child in inside(node).iter().map(normal) {
        if let Some(last) = content.last_mut()
            && kind(last) == "text"
            && kind(&child) == "text"
            && last["marks"] == child["marks"]
        {
            last["text"] = json!(format!("{}{}", text(last, "/text"), text(&child, "/text")));
            continue;
        }
        content.push(child);
    }
    if !code {
        tidy(&mut content);
    }
    if !content.is_empty() {
        out.insert("content".into(), Value::Array(content));
    }
    Value::Object(out)
}

/// White space as HTML shows it: one space, and none at the start or the end of a line.
fn tidy(content: &mut Vec<Value>) {
    let mut space = true;
    for node in content.iter_mut() {
        match kind(node) {
            "text" => {
                let mut said = String::new();
                for c in text(node, "/text").chars() {
                    let white = c.is_ascii_whitespace();
                    if !(white && space) {
                        said.push(if white { ' ' } else { c });
                    }
                    space = white;
                }
                node["text"] = json!(said);
            }
            other => space = other == "hardBreak",
        }
    }
    for at in 0..content.len() {
        if kind(&content[at]) == "text" && content.get(at + 1).is_none_or(|next| kind(next) == "hardBreak") {
            let said = text(&content[at], "/text");
            content[at]["text"] = json!(said.trim_end_matches(' '));
        }
    }
    content.retain(|node| kind(node) != "text" || !text(node, "/text").is_empty());
    while content.last().is_some_and(|node| kind(node) == "hardBreak") {
        content.pop();
    }
}

enum Dom {
    Tag { name: String, attrs: Vec<(String, String)>, inside: Vec<Dom> },
    Words(String),
}

type Open = (String, Vec<(String, String)>, Vec<Dom>);

struct Builder(RefCell<Vec<Open>>);

impl Builder {
    fn close(open: &mut Vec<Open>, name: &str) {
        let Some(at) = open.iter().rposition(|o| o.0 == name).filter(|at| *at > 0) else { return };
        while open.len() > at {
            let Some((name, attrs, inside)) = open.pop() else { return };
            if let Some(above) = open.last_mut() {
                above.2.push(Dom::Tag { name, attrs, inside });
            }
        }
    }
}

impl TokenSink for Builder {
    type Handle = ();

    fn process_token(&self, token: Token, _line: u64) -> TokenSinkResult<()> {
        let mut open = self.0.borrow_mut();
        match token {
            Token::CharacterTokens(said) => {
                if let Some(last) = open.last_mut() {
                    last.2.push(Dom::Words(said.to_string()));
                }
            }
            Token::TagToken(tag) => {
                let name = tag.name.to_string();
                if tag.kind == TagKind::EndTag {
                    Self::close(&mut open, &name);
                    return TokenSinkResult::Continue;
                }
                let list = open.iter().rposition(|o| o.0 == "ul" || o.0 == "ol").unwrap_or_default();
                if name == "li" && open[list..].iter().any(|o| o.0 == "li") {
                    Self::close(&mut open, "li");
                }
                if is_block(&name) && open.last().is_some_and(|o| o.0 == "p") {
                    Self::close(&mut open, "p");
                }
                let attrs = tag.attrs.iter().map(|a| (a.name.local.to_string(), a.value.to_string())).collect();
                if ["br", "hr", "img"].contains(&name.as_str()) {
                    if let Some(last) = open.last_mut() {
                        last.2.push(Dom::Tag { name, attrs, inside: Vec::new() });
                    }
                } else {
                    open.push((name, attrs, Vec::new()));
                }
            }
            _ => {}
        }
        TokenSinkResult::Continue
    }
}

fn tree(html: &str) -> Vec<Dom> {
    let tokenizer = Tokenizer::new(Builder(RefCell::new(vec![Open::default()])), TokenizerOpts::default());
    let input = BufferQueue::default();
    input.push_back(StrTendril::from(html));
    let _ = tokenizer.feed(&input);
    tokenizer.end();
    let mut open = tokenizer.sink.0.take();
    while open.len() > 1 {
        let name = open[open.len() - 1].0.clone();
        Builder::close(&mut open, &name);
    }
    open.pop().map(|o| o.2).unwrap_or_default()
}

fn is_block(name: &str) -> bool {
    ["p", "div", "ul", "ol", "li", "blockquote", "pre", "hr", "table"].contains(&name) || level(name).is_some()
}

fn level(name: &str) -> Option<u8> {
    let digit = name.strip_prefix('h')?.parse().ok()?;
    (name.len() == 2 && (1..=6).contains(&digit)).then_some(digit)
}

fn attr<'d>(attrs: &'d [(String, String)], name: &str) -> Option<&'d str> {
    attrs.iter().find(|a| a.0 == name).map(|a| a.1.as_str())
}

/// The document for this HTML. `before` is the document that the user changed: its kept blocks come back from there.
/// An error says what Jira could not save, so nothing is lost without a word.
pub(crate) fn from_html(html: &str, before: Option<&Value>) -> Result<Value, String> {
    let mut content = Vec::new();
    for part in Blocks::of(&tree(html), before.map(inside))? {
        content.push(part);
    }
    let mut doc = json!({"type": "doc", "version": 1, "content": content});
    if let Some(before) = before {
        let mut cards = Vec::new();
        find_cards(before, &mut cards);
        put_cards(&mut doc, &cards);
    }
    Ok(doc)
}

fn find_cards(node: &Value, out: &mut Vec<Value>) {
    if kind(node) == "inlineCard" {
        out.push(node.clone());
    }
    inside(node).iter().for_each(|n| find_cards(n, out));
}

/// The editor shows a card of Jira as a link. It is a card again after the change.
fn put_cards(node: &mut Value, cards: &[Value]) {
    if kind(node) == "text" && !cards.is_empty() {
        let shown = normal(node);
        if let Some(card) = cards.iter().find(|card| normal(card) == shown) {
            *node = card.clone();
        }
        return;
    }
    if let Some(content) = node.get_mut("content").and_then(Value::as_array_mut) {
        content.iter_mut().for_each(|n| put_cards(n, cards));
    }
}

struct Blocks<'v> {
    kept: Option<&'v [Value]>,
    out: Vec<Value>,
    line: Vec<Value>,
}

impl Blocks<'_> {
    fn of(nodes: &[Dom], kept: Option<&[Value]>) -> Result<Vec<Value>, String> {
        let mut blocks = Blocks { kept, out: Vec::new(), line: Vec::new() };
        nodes.iter().try_for_each(|node| blocks.add(node))?;
        blocks.flush();
        Ok(blocks.out)
    }

    fn flush(&mut self) {
        let mut line = std::mem::take(&mut self.line);
        tidy(&mut line);
        if !line.is_empty() {
            self.out.push(json!({"type": "paragraph", "content": line}));
        }
    }

    fn add(&mut self, node: &Dom) -> Result<(), String> {
        let Dom::Tag { name, attrs, inside } = node else { return run(node, &[], &mut self.line) };
        if let Some(at) = attr(attrs, KEPT) {
            self.flush();
            let kept = at.parse::<usize>().ok().and_then(|at| self.kept?.get(at));
            self.out.push(kept.cloned().ok_or("a part of the text belongs to another issue and cannot be copied here")?);
            return Ok(());
        }
        if !is_block(name) {
            return run(node, &[], &mut self.line);
        }
        self.flush();
        match name.as_str() {
            "p" | "div" if inside.iter().any(|n| matches!(n, Dom::Tag { name, .. } if is_block(name))) => {
                self.out.extend(Blocks::of(inside, self.kept)?);
            }
            "p" | "div" => self.out.push(with_line("paragraph", None, inside)?),
            "ul" | "ol" => {
                let mut items: Vec<Value> = Vec::new();
                for child in inside {
                    match child {
                        Dom::Words(said) if said.trim().is_empty() => {}
                        Dom::Tag { name, inside, .. } if name == "li" => {
                            let mut content = Blocks::of(inside, None)?;
                            if content.first().is_none_or(|first| kind(first) != "paragraph") {
                                content.insert(0, json!({"type": "paragraph"}));
                            }
                            items.push(json!({"type": "listItem", "content": content}));
                        }
                        // Some editors put a list inside a list without an item.
                        other => {
                            let more = Blocks::of(std::slice::from_ref(other), None)?;
                            match items.last_mut().and_then(|item| item["content"].as_array_mut()) {
                                Some(content) => content.extend(more),
                                None => items.push(json!({"type": "listItem", "content": more})),
                            }
                        }
                    }
                }
                if !items.is_empty() {
                    self.out.push(json!({"type": if name == "ul" { "bulletList" } else { "orderedList" }, "content": items}));
                }
            }
            "blockquote" => {
                let mut content = Blocks::of(inside, None)?;
                if content.is_empty() {
                    content.push(json!({"type": "paragraph"}));
                }
                self.out.push(json!({"type": "blockquote", "content": content}));
            }
            "pre" => {
                let mut code = String::new();
                inside.iter().for_each(|n| raw(n, &mut code));
                let code = code.strip_suffix('\n').unwrap_or(&code);
                let content = if code.is_empty() { json!([]) } else { json!([{"type": "text", "text": code}]) };
                self.out.push(json!({"type": "codeBlock", "content": content}));
            }
            "hr" => self.out.push(json!({"type": "rule"})),
            _ => match level(name) {
                Some(level) => self.out.push(with_line("heading", Some(json!({"level": level})), inside)?),
                None => return Err(format!("Jira cannot save the element {name} from XTStack")),
            },
        }
        Ok(())
    }
}

fn with_line(kind: &str, attrs: Option<Value>, nodes: &[Dom]) -> Result<Value, String> {
    let mut line = Vec::new();
    nodes.iter().try_for_each(|node| run(node, &[], &mut line))?;
    tidy(&mut line);
    let mut out = json!({"type": kind});
    if let Some(attrs) = attrs {
        out["attrs"] = attrs;
    }
    if !line.is_empty() {
        out["content"] = Value::Array(line);
    }
    Ok(out)
}

fn raw(node: &Dom, out: &mut String) {
    match node {
        Dom::Words(said) => out.push_str(said),
        Dom::Tag { name, .. } if name == "br" => out.push('\n'),
        Dom::Tag { inside, .. } => inside.iter().for_each(|n| raw(n, out)),
    }
}

/// One piece of a line, with the marks of the tags around it.
fn run(node: &Dom, marks: &[Value], out: &mut Vec<Value>) -> Result<(), String> {
    let (name, attrs, inside) = match node {
        Dom::Words(said) => {
            if marks.iter().any(|m| kind(m) == "code") && marks.iter().any(|m| !["code", "link"].contains(&kind(m))) {
                return Err("Jira cannot save code that is also bold, italic or in a color. Remove that formatting".into());
            }
            // The reader of HTML splits a text at each escaped character.
            if let Some(last) = out.last_mut().filter(|last| kind(last) == "text" && list(last, "marks") == marks) {
                last["text"] = json!(text(last, "/text") + said);
                return Ok(());
            }
            let mut node = json!({"type": "text", "text": said});
            if !marks.is_empty() {
                node["marks"] = json!(marks);
            }
            out.push(node);
            return Ok(());
        }
        Dom::Tag { name, attrs, inside } => (name.as_str(), attrs, inside),
    };
    let mut marks = marks.to_vec();
    let mut mark = |new: Value| {
        marks.retain(|old| kind(old) != kind(&new));
        marks.push(new);
    };
    match name {
        "br" => {
            out.push(json!({"type": "hardBreak"}));
            return Ok(());
        }
        "img" => return Err("Jira cannot save a picture in a text from XTStack. Add the picture in Jira".into()),
        "a" => {
            if let Some(id) = attr(attrs, MENTION).and_then(|m| m.strip_prefix(MENTION_START)) {
                let mut name = String::new();
                inside.iter().for_each(|n| raw(n, &mut name));
                out.push(json!({"type": "mention", "attrs": {"id": id, "text": name}}));
                return Ok(());
            }
            if let Some(href) = attr(attrs, "href").map(str::trim).filter(|href| !href.is_empty()) {
                mark(json!({"type": "link", "attrs": {"href": href}}));
            }
        }
        "b" | "strong" => mark(json!({"type": "strong"})),
        "i" | "em" => mark(json!({"type": "em"})),
        "u" | "ins" => mark(json!({"type": "underline"})),
        "s" | "strike" | "del" => mark(json!({"type": "strike"})),
        "code" => mark(json!({"type": "code"})),
        "span" | "font" => {}
        other => return Err(format!("Jira cannot save the element {other} from XTStack")),
    }
    if let Some(color) = attr(attrs, "color").filter(|_| name == "font") {
        mark(json!({"type": "textColor", "attrs": {"color": hex(color)?}}));
    }
    for (property, value) in attr(attrs, "style").unwrap_or_default().split(';').filter_map(|d| d.split_once(':')) {
        let (property, value) = (property.trim().to_ascii_lowercase(), value.trim().to_ascii_lowercase());
        match property.as_str() {
            "color" => mark(json!({"type": "textColor", "attrs": {"color": hex(&value)?}})),
            "font-weight" if value.starts_with("bold") || value.parse::<u16>().is_ok_and(|w| w >= 600) => mark(json!({"type": "strong"})),
            "font-style" if value != "normal" => mark(json!({"type": "em"})),
            "text-decoration" | "text-decoration-line" => {
                if value.contains("underline") {
                    mark(json!({"type": "underline"}));
                }
                if value.contains("line-through") {
                    mark(json!({"type": "strike"}));
                }
            }
            _ => {}
        }
    }
    inside.iter().try_for_each(|child| run(child, &marks, out))
}

fn hex(color: &str) -> Result<String, String> {
    let color = color.trim().to_ascii_lowercase();
    let known = COLORS.iter().find(|c| c.0 == color).map(|c| c.1.to_owned());
    let digits = color.strip_prefix('#').filter(|d| d.bytes().all(|b| b.is_ascii_hexdigit()));
    let channels = || {
        let inner = color.strip_prefix("rgba(").or_else(|| color.strip_prefix("rgb("))?.strip_suffix(')')?;
        let all: Vec<u8> = inner.split(',').take(3).filter_map(|p| p.trim().parse().ok()).collect();
        (all.len() == 3).then(|| format!("#{:02x}{:02x}{:02x}", all[0], all[1], all[2]))
    };
    known
        .or_else(|| match digits?.len() {
            6 => Some(color.clone()),
            3 => Some(digits?.chars().fold("#".to_owned(), |all, c| format!("{all}{c}{c}"))),
            _ => None,
        })
        .or_else(channels)
        .ok_or_else(|| format!("Jira cannot save the color {color}"))
}
