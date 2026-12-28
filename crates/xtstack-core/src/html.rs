use std::cell::RefCell;
use std::collections::BTreeSet;

use html5ever::tendril::StrTendril;
use html5ever::tokenizer::states::RawKind;
use html5ever::tokenizer::{
    BufferQueue, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts,
};
use url::Url;

const SUPPORTED: [&str; 29] = [
    "a", "b", "blockquote", "br", "code", "del", "div", "em", "font", "h1", "h2", "h3", "h4", "h5", "h6", "hr", "i",
    "img", "ins", "li", "ol", "p", "pre", "s", "span", "strike", "strong", "u", "ul",
];
const VOID: [&str; 13] =
    ["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr"];
const HEADINGS: [&str; 6] = ["h1", "h2", "h3", "h4", "h5", "h6"];
const MAX_LIST_DEPTH: usize = 4;

const STANDARD_ELEMENTS: &str = "a abbr acronym address area article aside audio b base bdi bdo big blockquote body br \
button canvas caption center cite code col colgroup data datalist dd del details dfn dialog dir div dl dt em embed \
fieldset figcaption figure font footer form h1 h2 h3 h4 h5 h6 head header hgroup hr html i iframe img input ins kbd \
label legend li link main map mark menu meta meter nav nobr noscript object ol optgroup option output p param picture \
pre progress q rp rt ruby s samp script section select slot small source span strike strong style sub summary sup svg \
table tbody td template textarea tfoot th thead time title tr track tt u ul var video wbr path o:p v:shape v:imagedata";
const STANDARD_ATTRIBUTES: &str = "abbr accept action align alink alt aria-hidden aria-label aria-level bgcolor border \
cellpadding cellspacing charset cite class color cols colspan content contenteditable controls coords data-hveid \
data-ved data-vss-mention data-teams data-tid data-ccp-props data-contrast data-olk-copy-source datetime dir disabled \
download draggable face for headers height hidden href hreflang hspace id itemid itemprop itemscope itemtype lang \
loading method name nowrap rel role rows rowspan rules scope shape size span spellcheck src srcset start style \
summary tabindex target title translate type usemap valign value vspace width xmlns";

enum Event {
    Start(String, Vec<(String, String)>),
    End(String),
    Text(String),
}

#[derive(Default)]
struct Sink {
    events: RefCell<Vec<Event>>,
}

impl TokenSink for Sink {
    type Handle = ();

    fn process_token(&self, token: Token, _line: u64) -> TokenSinkResult<()> {
        match token {
            Token::CharacterTokens(text) => self.events.borrow_mut().push(Event::Text(text.to_string())),
            Token::TagToken(tag) => {
                let name = tag.name.to_string();
                if tag.kind == TagKind::EndTag {
                    self.events.borrow_mut().push(Event::End(name));
                } else {
                    let attributes =
                        tag.attrs.iter().map(|a| (a.name.local.to_string(), a.value.to_string())).collect();
                    let raw = match name.as_str() {
                        "script" => Some(RawKind::ScriptData),
                        "style" | "iframe" | "xmp" | "noembed" | "noframes" => Some(RawKind::Rawtext),
                        "title" | "textarea" => Some(RawKind::Rcdata),
                        _ => None,
                    };
                    self.events.borrow_mut().push(Event::Start(name, attributes));
                    if let Some(kind) = raw {
                        return TokenSinkResult::RawData(kind);
                    }
                }
            }
            _ => {}
        }
        TokenSinkResult::Continue
    }
}

fn tokens(html: &str) -> Vec<Event> {
    let tokenizer = Tokenizer::new(Sink::default(), TokenizerOpts::default());
    let input = BufferQueue::default();
    input.push_back(StrTendril::from(html));
    let _ = tokenizer.feed(&input);
    tokenizer.end();
    tokenizer.sink.events.take()
}

fn is_block(name: &str) -> bool {
    ["p", "div", "ul", "ol", "li", "blockquote", "pre", "hr", "table", "tr"].contains(&name) || HEADINGS.contains(&name)
}

#[derive(Default)]
struct Frame {
    name: String,
    has_text: bool,
    closed_list: bool,
    format: Format,
}

#[derive(Clone, Copy, Default)]
struct Format {
    any: bool,
    bold: bool,
    decorated: bool,
}

const INLINE_FORMATS: [&str; 12] =
    ["a", "b", "code", "del", "em", "font", "i", "ins", "s", "strike", "strong", "u"];

fn style_value(attributes: &[(String, String)], property: &str) -> Option<String> {
    let style = &attributes.iter().find(|a| a.0 == "style")?.1;
    style.split(';').rev().find_map(|declaration| {
        let (name, value) = declaration.split_once(':')?;
        name.trim().to_ascii_lowercase().starts_with(property).then(|| value.trim().to_ascii_lowercase())
    })
}

fn format_of(name: &str, attributes: &[(String, String)]) -> Format {
    let weight = style_value(attributes, "font-weight");
    let heavy = weight.is_some_and(|w| w.starts_with("bold") || w.parse::<u16>().is_ok_and(|n| n >= 600));
    let line = style_value(attributes, "text-decoration").is_some_and(|d| d != "none");
    Format {
        any: INLINE_FORMATS.contains(&name) || attributes.iter().any(|a| a.0 == "style"),
        bold: name == "b" || name == "strong" || heavy,
        decorated: ["u", "ins", "s", "del", "strike", "a"].contains(&name) || line,
    }
}

#[derive(Default)]
struct Check {
    stack: Vec<Frame>,
    issues: BTreeSet<String>,
    stray_break: bool,
}

impl Check {
    fn open(&self, name: &str) -> bool {
        self.stack.iter().any(|f| f.name == name)
    }

    fn report(&mut self, issue: impl Into<String>) {
        self.issues.insert(issue.into());
    }

    fn close(&mut self, index: usize) {
        let closed_list = self.stack[index..].iter().any(|f| f.name == "ul" || f.name == "ol");
        self.stack.truncate(index);
        if closed_list
            && let Some(item) = self.stack.iter_mut().rev().find(|f| f.name == "li")
        {
            item.closed_list = true;
        }
    }

    fn implied_close(&mut self, name: &str) {
        if name == "li" {
            let list = self.stack.iter().rposition(|f| f.name == "ul" || f.name == "ol").map_or(0, |i| i + 1);
            if let Some(index) = self.stack[list..].iter().position(|f| f.name == "li") {
                let inline: Vec<Frame> =
                    self.stack.split_off(list + index).into_iter().filter(|f| !is_block(&f.name)).collect();
                self.stack.extend(inline);
            }
        }
        if is_block(name)
            && let Some(index) = self.stack.iter().rposition(|f| f.name == "p")
        {
            self.stack.remove(index);
        }
    }

    fn end(&mut self, name: &str) {
        let Some(index) = self.stack.iter().rposition(|f| f.name == name) else {
            if name == "br" {
                self.report("stray-end-tag");
            }
            self.stray_break |= name == "p";
            return;
        };
        let block = is_block(name);
        let crossed = self.stack[index + 1..]
            .iter()
            .find(|f| if is_block(&f.name) { !block } else { f.format.any })
            .map(|f| f.name.clone());
        if let Some(crossed) = crossed {
            self.report(format!("{name}>{crossed}"));
        }
        self.close(index);
    }

    fn after_list(&mut self) {
        if self.stack.iter().rev().find(|f| f.name == "li").is_some_and(|item| item.closed_list) {
            self.report("li>text-after-list");
        }
    }

    fn start(&mut self, name: String, attributes: &[(String, String)]) {
        self.implied_close(&name);
        self.stray_break &= !is_block(&name);
        if name == "li" && !self.open("ul") && !self.open("ol") {
            self.report("li-without-list");
        }
        let supported = SUPPORTED.contains(&name.as_str());
        let heading = HEADINGS.contains(&name.as_str());
        if !supported {
            self.report(name.clone());
        }
        if self.open("blockquote") && (heading || ["blockquote", "ul", "ol", "li", "pre", "hr", "table"].contains(&name.as_str())) {
            self.report(format!("blockquote>{name}"));
        }
        if self.open("li") && (heading || ["blockquote", "pre", "hr"].contains(&name.as_str())) {
            self.report(format!("li>{name}"));
        }
        if name != "li" && name != "ul" && name != "ol" {
            self.after_list();
        }
        self.formatting(&name, attributes);
        if (name == "p" || name == "div")
            && self.stack.iter().rev().find(|f| f.name == "li").is_some_and(|item| item.has_text)
        {
            self.report("li>multiple-blocks");
        }
        if (name == "ul" || name == "ol")
            && self.stack.iter().filter(|f| f.name == "ul" || f.name == "ol").count() >= MAX_LIST_DEPTH
        {
            self.report("list-depth");
        }
        let in_pre = self.open("pre");
        if in_pre && !["code", "br", "span"].contains(&name.as_str()) {
            self.report(format!("pre>{name}"));
        }
        if supported {
            for (attribute, value) in attributes {
                if in_pre && name == "span" {
                    self.report(format!("pre>span@{attribute}"));
                } else if !keeps(&name, attribute, value) {
                    self.report(format!("{name}@{attribute}"));
                }
            }
        }
        if !VOID.contains(&name.as_str()) {
            let format = format_of(&name, attributes);
            self.stack.push(Frame { name, format, ..Frame::default() });
        }
    }

    fn formatting(&mut self, name: &str, attributes: &[(String, String)]) {
        let heading = self.stack.iter().find(|f| HEADINGS.contains(&f.name.as_str())).map(|f| f.name.clone());
        if let Some(heading) = &heading
            && (is_block(name) || name == "b" || name == "strong")
        {
            self.report(format!("{heading}>{name}"));
        }
        let ancestor = |wanted: fn(&Format) -> bool| {
            self.stack.iter().find(|f| wanted(&f.format)).map(|f| f.name.clone())
        };
        let formatted = if name == "pre" {
            ancestor(|f| f.any)
        } else if HEADINGS.contains(&name) {
            ancestor(|f| f.bold)
        } else {
            None
        };
        if let Some(outer) = formatted {
            self.report(format!("{outer}>{name}"));
        }
        let weighted_heading = (heading.is_some() || HEADINGS.contains(&name))
            && style_value(attributes, "font-weight").is_some();
        let cancels_line = style_value(attributes, "text-decoration").is_some_and(|d| d == "none")
            && (name == "a" || self.stack.iter().any(|f| f.format.decorated));
        if weighted_heading || cancels_line {
            self.report(format!("{name}@style"));
        }
    }

    fn text(&mut self, text: &str) {
        if text.chars().all(|c| c.is_ascii_whitespace()) {
            return;
        }
        self.after_list();
        if std::mem::take(&mut self.stray_break) {
            self.report("stray-end-tag");
        }
        for frame in &mut self.stack {
            frame.has_text = true;
        }
    }
}

fn keeps(element: &str, attribute: &str, value: &str) -> bool {
    match (element, attribute) {
        ("br" | "hr" | "img", "style") => false,
        (_, "style") => keeps_style(value),
        (_, "dir") => value.eq_ignore_ascii_case("ltr") || value.eq_ignore_ascii_case("auto"),
        ("a", "href") => scheme(value).is_none_or(|s| ["http", "https", "mailto", "tel"].contains(&s.as_str())),
        ("img", "src") => scheme(value).is_none_or(|s| s != "javascript" && s != "vbscript"),
        ("img", "alt") => true,
        ("font", "color") => keeps_color(value),
        _ => false,
    }
}

fn scheme(url: &str) -> Option<String> {
    let compact: String = url.chars().filter(|c| !c.is_control() && !c.is_whitespace()).collect();
    let end = compact.find(|c: char| !(c.is_ascii_alphanumeric() || "+-.".contains(c)))?;
    compact[end..].starts_with(':').then(|| compact[..end].to_ascii_lowercase())
}

fn keeps_style(style: &str) -> bool {
    style.split(';').map(str::trim).filter(|d| !d.is_empty()).all(|declaration| {
        let Some((property, value)) = declaration.split_once(':') else { return false };
        let value = value.trim().to_ascii_lowercase();
        match property.trim().to_ascii_lowercase().as_str() {
            "font-weight" => {
                ["bold", "bolder", "normal", "lighter"].contains(&value.as_str()) || value.parse::<u16>().is_ok()
            }
            "font-style" => ["italic", "oblique", "normal"].contains(&value.as_str()),
            "text-decoration" | "text-decoration-line" => {
                value.split_whitespace().all(|t| ["underline", "line-through", "none"].contains(&t))
            }
            "color" => keeps_color(&value),
            _ => false,
        }
    })
}

fn keeps_color(value: &str) -> bool {
    let value = value.trim().to_ascii_lowercase();
    if let Some(hex) = value.strip_prefix('#') {
        return matches!(hex.len(), 3 | 6) && hex.chars().all(|c| c.is_ascii_hexdigit());
    }
    let channels = |prefix: &str| {
        value.strip_prefix(prefix)?.strip_suffix(')').map(|inner| inner.split(',').map(str::trim).collect::<Vec<_>>())
    };
    if let Some(parts) = channels("rgb(") {
        return parts.len() == 3 && parts.iter().all(|p| p.parse::<u8>().is_ok());
    }
    if let Some(parts) = channels("rgba(") {
        return parts.len() == 4 && parts[..3].iter().all(|p| p.parse::<u8>().is_ok()) && parts[3] == "1";
    }
    [
        "aqua", "black", "blue", "fuchsia", "gray", "green", "grey", "lime", "maroon", "navy", "olive", "orange",
        "purple", "red", "silver", "teal", "white", "yellow",
    ]
    .contains(&value.as_str())
}

pub fn round_trip_issues(html: &str) -> Vec<String> {
    let mut check = Check::default();
    for event in tokens(html) {
        match event {
            Event::Start(name, attributes) => check.start(name, &attributes),
            Event::End(name) => check.end(&name),
            Event::Text(text) => check.text(&text),
        }
    }
    check.issues.into_iter().collect()
}

pub fn round_trip_safe(html: &str) -> bool {
    round_trip_issues(html).is_empty()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub html: String,
    pub editable: bool,
}

struct Tag {
    start: usize,
    end: usize,
    name: String,
    closes: bool,
}

const PART_DEPTH: usize = 8;

fn tags(html: &str) -> Option<Vec<Tag>> {
    let bytes = html.as_bytes();
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(start) = html[at..].find('<').map(|i| at + i) {
        if html[start..].starts_with("<!--") {
            at = start + 4 + html[start + 4..].find("-->")? + 3;
            continue;
        }
        let closes = bytes.get(start + 1) == Some(&b'/');
        let from = start + 1 + usize::from(closes);
        if !bytes.get(from).is_some_and(u8::is_ascii_alphabetic) {
            if closes || matches!(bytes.get(from), Some(b'!' | b'?')) {
                return None;
            }
            at = start + 1;
            continue;
        }
        let mut quote = None;
        let end = (from..bytes.len()).find(|&i| match (quote, bytes[i]) {
            (None, b'>') => true,
            (None, q @ (b'"' | b'\'')) if bytes[i - 1] == b'=' => {
                quote = Some(q);
                false
            }
            (Some(q), c) if q == c => {
                quote = None;
                false
            }
            _ => false,
        })? + 1;
        let name: String = html[from..end].chars().take_while(|c| !c.is_whitespace() && *c != '>' && *c != '/').collect::<String>().to_ascii_lowercase();
        if ["script", "style", "textarea", "title", "xmp", "iframe", "noembed", "noframes"].contains(&name.as_str()) {
            return None;
        }
        out.push(Tag { start, end, name, closes });
        at = end;
    }
    Some(out)
}

fn split(html: &str) -> Option<Vec<&str>> {
    let mut cuts = vec![0];
    let mut open: Vec<String> = Vec::new();
    for tag in tags(html)? {
        if tag.closes {
            if open.pop()? != tag.name {
                return None;
            }
            if open.is_empty() && is_block(&tag.name) {
                cuts.push(tag.end);
            }
        } else {
            if open.is_empty() && is_block(&tag.name) {
                cuts.push(tag.start);
            }
            if !VOID.contains(&tag.name.as_str()) {
                open.push(tag.name);
            } else if open.is_empty() && tag.name == "hr" {
                cuts.push(tag.end);
            }
        }
    }
    if !open.is_empty() {
        return None;
    }
    cuts.push(html.len());
    Some(cuts.windows(2).map(|w| &html[w[0]..w[1]]).filter(|p| !p.is_empty()).collect())
}

fn add_part(out: &mut Vec<Part>, html: &str, editable: bool) {
    if let Some(last) = out.last_mut()
        && last.editable == editable
        && (!editable || can_write(&format!("{}{html}", last.html)))
    {
        last.html.push_str(html);
        return;
    }
    out.push(Part { html: html.to_string(), editable });
}

fn collect_parts(html: &str, depth: usize, out: &mut Vec<Part>) {
    if can_write(html) {
        return add_part(out, html, true);
    }
    let Some(pieces) = split(html).filter(|_| depth < PART_DEPTH) else { return add_part(out, html, false) };
    for piece in pieces {
        if can_write(piece) {
            add_part(out, piece, true);
            continue;
        }
        let inside = tags(piece).filter(|t| t.len() > 1 && t[0].start == 0 && t[0].name == "div");
        match inside {
            Some(found) if found[found.len() - 1].end == piece.len() => {
                let (first, last) = (&found[0], &found[found.len() - 1]);
                add_part(out, &piece[..first.end], false);
                collect_parts(&piece[first.end..last.start], depth + 1, out);
                add_part(out, &piece[last.start..], false);
            }
            _ => add_part(out, piece, false),
        }
    }
}

pub fn parts(html: &str) -> Vec<Part> {
    let mut out = Vec::new();
    if !html.is_empty() {
        collect_parts(html, 0, &mut out);
    }
    out
}

pub fn join(parts: &[Part]) -> String {
    parts.iter().map(|p| p.html.as_str()).collect()
}

pub fn edit_loses(before: &str, after: &str) -> bool {
    let mut rest = after;
    for locked in parts(before).iter().filter(|p| !p.editable) {
        let Some(at) = rest.find(&locked.html) else { return true };
        if !can_write(&rest[..at]) {
            return true;
        }
        rest = &rest[at + locked.html.len()..];
    }
    !can_write(rest)
}

pub fn can_write(html: &str) -> bool {
    round_trip_issues(html).iter().all(|issue| issue == "a@data-vss-mention")
}

pub fn mention(id: &str, name: &str) -> String {
    format!("<a href=\"#\" data-vss-mention=\"version:2.0,{}\">@{}</a>", escape(id), escape(name))
}

pub fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

pub fn is_blank(html: &str) -> bool {
    to_text(html).trim().is_empty() && !tokens(html).iter().any(|e| matches!(e, Event::Start(name, _) if name == "img"))
}

pub fn is_standard_issue(issue: &str) -> bool {
    let element = |name: &str| STANDARD_ELEMENTS.split_whitespace().any(|n| n == name);
    let attribute = |name: &str| STANDARD_ATTRIBUTES.split_whitespace().any(|n| n == name);
    let structural =
        ["list-depth", "li>text-after-list", "li>multiple-blocks", "li-without-list", "stray-end-tag"];
    if structural.contains(&issue) {
        return true;
    }
    let (path, name) = match issue.split_once('@') {
        Some((path, name)) => (path, Some(name)),
        None => (issue, None),
    };
    path.split('>').all(element) && name.is_none_or(attribute)
}

struct Text {
    out: String,
}

impl Text {
    fn line(&self) -> &str {
        &self.out[self.out.rfind('\n').map_or(0, |i| i + 1)..]
    }

    fn newline(&mut self) {
        let line = self.line();
        if !line.is_empty() && line != "- " {
            self.out.truncate(self.out.trim_end_matches(' ').len());
            self.out.push('\n');
        }
    }

    fn flow(&mut self, text: &str) {
        for c in text.chars() {
            if c.is_whitespace() {
                if !self.line().is_empty() && !self.out.ends_with([' ', '\t']) {
                    self.out.push(' ');
                }
            } else {
                self.out.push(c);
            }
        }
    }
}

pub fn to_text(html: &str) -> String {
    let mut text = Text { out: String::new() };
    let (mut skipped, mut pre) = (0usize, 0usize);
    for event in tokens(html) {
        match event {
            Event::Start(name, _) => match name.as_str() {
                "script" | "style" | "head" => skipped += 1,
                "br" => {
                    text.out.truncate(text.out.trim_end_matches(' ').len());
                    text.out.push('\n');
                }
                "li" => {
                    text.newline();
                    text.out.push_str("- ");
                }
                "td" | "th" => {
                    if !text.line().is_empty() {
                        text.out.push('\t');
                    }
                }
                other => {
                    if is_block(other) {
                        text.newline();
                    }
                    pre += usize::from(other == "pre");
                }
            },
            Event::End(name) => match name.as_str() {
                "script" | "style" | "head" => skipped = skipped.saturating_sub(1),
                other => {
                    if is_block(other) {
                        text.newline();
                    }
                    if other == "pre" {
                        pre = pre.saturating_sub(1);
                    }
                }
            },
            Event::Text(_) if skipped > 0 => {}
            Event::Text(value) if pre > 0 => text.out.push_str(&value),
            Event::Text(value) => text.flow(&value),
        }
    }
    let mut out = text.out;
    while out.contains("\n\n\n") {
        out = out.replace("\n\n\n", "\n\n");
    }
    out.trim().to_string()
}

fn is_ado_image(src: &str) -> bool {
    Url::parse(src).is_ok_and(|url| {
        url.scheme() == "https"
            && url.host_str().is_some_and(|host| host == "dev.azure.com" || host.ends_with(".visualstudio.com"))
    })
}

/// Azure DevOps renders work item comment pictures with a `\u{0006}/` placeholder
/// instead of the attachment URL. Put back the organization and project path so
/// the image can be fetched like any other work item attachment.
pub fn resolve_attachments(html: &str, org: &str, project: &str) -> String {
    const PLACEHOLDER: &str = "\u{0006}/";
    if !html.contains(PLACEHOLDER) {
        return html.to_owned();
    }
    let base = format!(
        "https://dev.azure.com/{}/{}/_apis/wit/attachments/",
        crate::client::segment(org),
        crate::client::segment(project)
    );
    html.replace(PLACEHOLDER, &base)
}

pub fn sanitize(html: &str) -> String {
    ammonia::Builder::default()
        .url_schemes(["http", "https", "mailto"].into_iter().collect())
        .url_relative(ammonia::UrlRelative::Deny)
        .attribute_filter(|element, attribute, value| {
            (element != "img" || attribute != "src" || is_ado_image(value)).then(|| value.into())
        })
        .clean(html)
        .to_string()
}
