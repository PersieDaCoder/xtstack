#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Heading(String),
    Paragraph(String),
    Bullet(String),
    Row(Vec<String>),
    Image(String, String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fidelity {
    Editable,
    Formatted,
    Table,
}

fn entity(name: &str) -> Option<char> {
    match name {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" | "#39" => Some('\''),
        "nbsp" => Some(' '),
        _ => {
            let code = name.strip_prefix('#')?;
            let value = match code.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => code.parse().ok()?,
            };
            char::from_u32(value)
        }
    }
}

pub fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let found = rest.find(';').filter(|end| *end <= 10).and_then(|end| Some((entity(&rest[1..end])?, end)));
        match found {
            Some((ch, end)) => {
                out.push(ch);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

pub fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

pub fn attribute(tag: &str, name: &str) -> Option<String> {
    let low = tag.to_ascii_lowercase();
    let at = low
        .match_indices(name)
        .map(|(i, _)| i)
        .find(|&i| i > 0 && low.as_bytes()[i - 1].is_ascii_whitespace() && low[i + name.len()..].trim_start().starts_with('='))?;
    let rest = tag[at + name.len()..].trim_start().strip_prefix('=')?.trim_start();
    let value = match rest.chars().next()? {
        quote @ ('"' | '\'') => rest[1..].split(quote).next()?,
        _ => rest.split(char::is_whitespace).next()?,
    };
    Some(unescape(value))
}

pub fn images(html: &str) -> Vec<(String, String)> {
    let tag = |at: usize| html[at + 1..].split('>').next();
    html.match_indices("<img")
        .filter_map(|(at, _)| Some((attribute(tag(at)?, "src")?, attribute(tag(at)?, "alt").unwrap_or_default())))
        .collect()
}

pub fn blocks(html: &str) -> Vec<Block> {
    let mut out = Vec::new();
    let mut buffer = String::new();
    let mut cells: Option<Vec<String>> = None;
    let mut kind = 'p';
    let mut skip: Option<String> = None;
    let mut rest = html;
    let flush = |buffer: &mut String, kind: char, out: &mut Vec<Block>| {
        let line = buffer.split_whitespace().collect::<Vec<_>>().join(" ");
        buffer.clear();
        if !line.is_empty() {
            out.push(match kind {
                'h' => Block::Heading(line),
                'l' => Block::Bullet(line),
                _ => Block::Paragraph(line),
            });
        }
    };
    while !rest.is_empty() {
        let Some(open) = rest.find('<') else {
            if skip.is_none() {
                buffer.push_str(&unescape(rest));
            }
            break;
        };
        if skip.is_none() {
            buffer.push_str(&unescape(&rest[..open]));
        }
        rest = &rest[open..];
        if let Some(comment) = rest.strip_prefix("<!--") {
            rest = comment.find("-->").map_or("", |end| &comment[end + 3..]);
            continue;
        }
        let Some(close) = rest.find('>') else { break };
        let tag = &rest[1..close];
        rest = &rest[close + 1..];
        let closing = tag.starts_with('/');
        let name: String =
            tag.trim_start_matches('/').chars().take_while(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase();
        if let Some(waiting) = &skip {
            if closing && *waiting == name {
                skip = None;
            }
            continue;
        }
        match name.as_str() {
            "img" if cells.is_none() => {
                flush(&mut buffer, kind, &mut out);
                if let Some(src) = attribute(tag, "src") {
                    out.push(Block::Image(src, attribute(tag, "alt").unwrap_or_default()));
                }
            }
            "script" | "style" | "iframe" | "object" if !closing => skip = Some(name),
            "tr" if !closing => {
                flush(&mut buffer, kind, &mut out);
                cells = Some(Vec::new());
            }
            "tr" => {
                if let Some(row) = cells.take() {
                    out.push(Block::Row(row));
                }
                buffer.clear();
            }
            "td" | "th" if !closing => buffer.clear(),
            "td" | "th" => {
                let cell = buffer.split_whitespace().collect::<Vec<_>>().join(" ");
                buffer.clear();
                if let Some(row) = &mut cells {
                    row.push(cell);
                }
            }
            "p" | "div" | "br" | "ul" | "ol" | "table" | "blockquote" | "pre" if cells.is_none() => {
                flush(&mut buffer, kind, &mut out);
                kind = 'p';
            }
            "li" => {
                flush(&mut buffer, kind, &mut out);
                kind = if closing { 'p' } else { 'l' };
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                flush(&mut buffer, kind, &mut out);
                kind = if closing { 'p' } else { 'h' };
            }
            _ => {}
        }
    }
    flush(&mut buffer, kind, &mut out);
    out
}

pub fn from_plain(text: &str) -> String {
    text.split('\n').map(|line| format!("<p>{}</p>", escape(line))).collect()
}

pub fn to_plain(html: &str) -> String {
    blocks(html)
        .into_iter()
        .filter_map(|b| match b {
            Block::Heading(t) | Block::Paragraph(t) | Block::Bullet(t) => Some(t),
            Block::Row(cells) => Some(cells.join(" | ")),
            Block::Image(..) => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn fidelity(html: &str) -> Fidelity {
    if html.to_ascii_lowercase().contains("<table") {
        Fidelity::Table
    } else if html.is_empty() || (from_plain(&to_plain(html)) == html && xtstack_core::html::round_trip_safe(html)) {
        Fidelity::Editable
    } else {
        Fidelity::Formatted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_paragraphs_round_trip() {
        let html = "<p>One &amp; two</p><p>Three &lt;4&gt;</p>";
        assert_eq!(to_plain(html), "One & two\nThree <4>");
        assert_eq!(fidelity(html), Fidelity::Editable);
    }

    #[test]
    fn tables_and_formatting_are_not_editable() {
        assert_eq!(fidelity("<p>a</p><TABLE><tr><td>1</td></tr></TABLE>"), Fidelity::Table);
        assert_eq!(fidelity("<p><b>a</b></p>"), Fidelity::Formatted);
        assert_eq!(fidelity("<ul><li>a</li></ul>"), Fidelity::Formatted);
        assert_eq!(fidelity("<p>a  b</p>"), Fidelity::Formatted);
    }

    #[test]
    fn script_content_never_shows() {
        assert_eq!(blocks("<p>a</p><script>alert(1)</script><p>b</p>"), vec![Block::Paragraph("a".into()), Block::Paragraph("b".into())]);
    }

    #[test]
    fn table_rows_keep_cells() {
        assert_eq!(
            blocks("<table><tr><th>A</th><th>B</th></tr><tr><td><p>1</p></td><td>2</td></tr></table>"),
            vec![Block::Row(vec!["A".into(), "B".into()]), Block::Row(vec!["1".into(), "2".into()])]
        );
    }
}
