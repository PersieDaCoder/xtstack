use std::collections::HashMap;
use xtstack_core::html::is_blank;

use rune::{Block, ClipboardContent, El, InlineImage, Mark, TextEdit, Tx, col, row};
use rune_kit::{ComboboxState, Kit, Markdown, MarkdownStyle, TextArea, TextInput};

use crate::app::{App, Body, Pad, Slot};
use crate::choose::chooser;
use crate::html;
use crate::parts::{Look, chip, field, note, pill, section_title, words};
use crate::theme::{
    body_long_style, body_medium_style, body_semibold_style, code_style, section_title_style,
    space, tone,
};
use crate::work::blocks;

/// A formatting control in the composer toolbar: a quiet Host Grotesk text action, flat on the
/// canvas, with a 2px marker rule under the mark it turns on. No outline, no pill.
fn tool(
    k: &Kit,
    key: String,
    face: &'static str,
    name: &'static str,
    on: bool,
    act: impl Fn(&mut App, &mut Tx) + 'static,
) -> El {
    let t = tone(k.dark);
    let mark = words(
        face,
        if on {
            body_semibold_style()
        } else {
            body_medium_style()
        },
        if on { t.ink } else { t.second },
    );
    let mut cell = row()
        .key(key)
        .h(24.0)
        .min_w(24.0)
        .px(space::SM)
        .items_center()
        .justify_center()
        .radius(2.0)
        .hover_fill(t.ink.alpha(0.06))
        .role("button")
        .label(name)
        .help(name)
        .focusable(true)
        .on_press(act)
        .child(mark);
    if on {
        cell = cell.border_sides([0.0, 0.0, 2.0, 0.0], t.marker);
    }
    cell
}

pub fn tools(s: &App, k: &Kit, pad: Pad, key: &str, edit: &TextEdit, layer: &mut Vec<El>) -> El {
    let change = |apply: fn(&mut TextEdit), focus: String| {
        move |s: &mut App, tx: &mut Tx| {
            if let Some(edit) = s.pad_mut(pad) {
                apply(edit);
            }
            tx.focus(focus.clone(), false);
        }
    };
    let on = |mark: &Mark| edit.has_mark(mark);
    let here = edit.selection_in_list();
    let mut bar = row()
        .key(format!("{key}-tools"))
        .w_full()
        .gap(space::XXS)
        .items_center()
        .child(tool(
            k,
            format!("{key}-bold"),
            "B",
            "Bold",
            on(&Mark::Bold),
            change(|e| e.toggle_mark(Mark::Bold), key.to_owned()),
        ))
        .child(tool(
            k,
            format!("{key}-italic"),
            "I",
            "Italic",
            on(&Mark::Italic),
            change(|e| e.toggle_mark(Mark::Italic), key.to_owned()),
        ))
        .child(tool(
            k,
            format!("{key}-code"),
            "Code",
            "Code",
            on(&Mark::Code),
            change(|e| e.toggle_mark(Mark::Code), key.to_owned()),
        ))
        .child(tool(
            k,
            format!("{key}-heading"),
            "Heading",
            "Heading",
            false,
            change(|e| e.toggle_block(Block::Heading(3)), key.to_owned()),
        ))
        .child(tool(
            k,
            format!("{key}-list"),
            "List",
            "Bullet list",
            here,
            change(|e| e.toggle_block(Block::Bullet(0)), key.to_owned()),
        ))
        .child(tool(
            k,
            format!("{key}-numbers"),
            "1. 2.",
            "Numbered list",
            false,
            change(|e| e.toggle_block(Block::Numbered(0)), key.to_owned()),
        ));
    let linking = s.linking.as_ref().filter(|l| l.0 == pad);
    bar = bar
        .child(tool(
            k,
            format!("{key}-link"),
            "Link",
            "Link the selected text",
            linking.is_some(),
            move |s: &mut App, tx: &mut Tx| {
                s.linking = if s.linking.as_ref().is_some_and(|l| l.0 == pad) {
                    None
                } else {
                    Some((pad, TextEdit::new("")))
                };
                if s.linking.is_some() {
                    tx.focus_when_shown("link-url", true);
                }
            },
        ))
        .child(chooser(s, k, Slot::Mention(pad), layer));
    let Some((_, url)) = linking else { return bar };
    let focus = key.to_owned();
    let (go, enter) = (focus.clone(), focus);
    let input = TextInput::new(url)
        .plain()
        .width(None)
        .label("Address of the link")
        .placeholder("https://")
        .on_edit_opt(|s: &mut App| s.linking.as_mut().map(|l| &mut l.1))
        .on_key(move |s: &mut App, ev, tx: &mut Tx| {
            if ev.key == rune::Key::Enter && !ev.mods.cmd {
                s.set_link(&enter, tx);
                return true;
            }
            false
        })
        .build(k)
        .key("link-url");
    let add = pill(k, "Set link", Look::Outline)
        .on_press(move |s: &mut App, tx: &mut Tx| s.set_link(&go, tx))
        .build(k)
        .key("link-set");
    col().w_full().gap(space::SM).child(bar).child(
        row()
            .w_full()
            .gap(space::MD)
            .items_center()
            .child(
                col()
                    .w(0.0)
                    .grow(1.0)
                    .min_w(0.0)
                    .child(field(k, url.focused, input)),
            )
            .child(add),
    )
}

pub fn pad(
    s: &App,
    k: &Kit,
    which: Pad,
    key: String,
    name: &'static str,
    hint: &'static str,
    edit: &TextEdit,
    rows: (usize, usize),
    layer: &mut Vec<El>,
) -> El {
    let shots = if edit.pills().next().is_some() {
        s.pictures()
    } else {
        HashMap::new()
    };
    let input = TextArea::new(edit)
        .plain()
        .width(None)
        .auto_grow(rows.0, rows.1)
        .return_inserts_newline(true)
        .label(name)
        .placeholder(hint)
        .on_edit_opt(move |s: &mut App| s.pad_mut(which))
        .on_key(App::on_confirm_key)
        .on_input_paste(move |s: &mut App, content: &ClipboardContent, _: &mut Tx| {
            s.paste_into(which, content)
        })
        .pill_inline_image(move |id| {
            let image = shots.get(id)?;
            let [w, h] = image.size()?.map(|v| v as f32);
            let scale = (320.0 / w).min(200.0 / h).min(1.0);
            Some(InlineImage::new(
                image.pixels().clone(),
                w * scale,
                h * scale,
                0.0,
            ))
        })
        .build(k)
        .key(key.clone());
    let shell = field(k, edit.focused, input);
    let open = edit.focused
        || s.linking.as_ref().is_some_and(|l| l.0 == which)
        || s.choosers
            .get(&Slot::Mention(which))
            .is_some_and(ComboboxState::is_open);
    if open {
        col()
            .w_full()
            .gap(space::XS)
            .child(tools(s, k, which, &key, edit, layer))
            .child(shell)
    } else {
        shell
    }
}

/// Markdown section heads take the same Saira uppercase voice as the screen's section titles.
/// Only the displayed copy is uppercased: code spans, links, images, autolinks, inline HTML and
/// entities stay exactly as authored, and the stored Markdown is never changed.
fn headlined(source: &str) -> String {
    let mut out = String::with_capacity(source.len() + 32);
    let mut fence: Option<char> = None;
    let lines: Vec<&str> = source.split_inclusive('\n').collect();
    for (i, line) in lines.iter().enumerate() {
        let ending = if line.ends_with('\n') { "\n" } else { "" };
        let body = line.strip_suffix('\n').unwrap_or(line);
        let body = body.strip_suffix('\r').unwrap_or(body);
        let indent = body
            .chars()
            .take_while(|c| *c == ' ')
            .count()
            .min(body.len());
        let trimmed = &body[indent..];
        if let Some(open) = fence {
            if trimmed.chars().take_while(|c| *c == open).count() >= 3
                && trimmed.chars().all(|c| c == open || c == ' ' || c == '\t')
            {
                fence = None;
            }
            out.push_str(line);
            continue;
        }
        if indent <= 3 && (trimmed.starts_with("```") || trimmed.starts_with("~~~")) {
            fence = trimmed.chars().next();
            out.push_str(line);
            continue;
        }
        if indent > 3 || trimmed.is_empty() {
            out.push_str(line);
            continue;
        }
        let hashes = trimmed
            .chars()
            .take_while(|c| *c == '#')
            .count()
            .min(trimmed.len());
        let after_hash = &trimmed[hashes..];
        let atx = (1..=6).contains(&hashes)
            && after_hash
                .chars()
                .next()
                .is_some_and(|c| c == ' ' || c == '\t');
        let setext = i + 1 < lines.len() && {
            let next = lines[i + 1].trim_end_matches(['\n', '\r']);
            let next_indent = next
                .chars()
                .take_while(|c| *c == ' ')
                .count()
                .min(next.len());
            let marker = next[next_indent..].trim_end();
            next_indent <= 3
                && !marker.is_empty()
                && (marker.chars().all(|c| c == '=') || marker.chars().all(|c| c == '-'))
        };
        if atx {
            out.push_str(&body[..indent]);
            out.push_str(&"#".repeat(hashes));
            out.push_str(&uppercase_heading(after_hash));
            out.push_str(ending);
        } else if setext {
            out.push_str(&uppercase_heading(body));
            out.push_str(ending);
        } else {
            out.push_str(line);
        }
    }
    out
}

/// Uppercases heading copy without touching what the Markdown parser follows literally.
fn uppercase_heading(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() + 8);
    let starts_with = |at: usize, pat: &str| {
        let mut j = at;
        for c in pat.chars() {
            if chars.get(j).copied() != Some(c) {
                return false;
            }
            j += 1;
        }
        true
    };
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '`' {
            out.push(c);
            i += 1;
            while i < chars.len() {
                let d = chars[i];
                out.push(d);
                i += 1;
                if d == '`' {
                    break;
                }
            }
            continue;
        }
        if c == '\\' {
            out.push(c);
            i += 1;
            if i < chars.len() {
                out.push(chars[i]);
                i += 1;
            }
            continue;
        }
        if c == '<' {
            out.push(c);
            i += 1;
            while i < chars.len() {
                let d = chars[i];
                out.push(d);
                i += 1;
                if d == '>' {
                    break;
                }
            }
            continue;
        }
        if c == '&' {
            out.push(c);
            i += 1;
            let mut j = i;
            while j < chars.len() && j - i < 10 && chars[j] != ';' && chars[j] != ' ' {
                j += 1;
            }
            if j < chars.len() && chars[j] == ';' {
                while i <= j {
                    out.push(chars[i]);
                    i += 1;
                }
            }
            continue;
        }
        if c == ']' && chars.get(i + 1) == Some(&'(') {
            out.push(']');
            out.push('(');
            i += 2;
            let mut depth = 1usize;
            while i < chars.len() {
                let d = chars[i];
                out.push(d);
                i += 1;
                if d == '(' {
                    depth += 1;
                } else if d == ')' {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
            }
            continue;
        }
        if c == ']' && chars.get(i + 1) == Some(&'[') {
            out.push(']');
            out.push('[');
            i += 2;
            while i < chars.len() {
                let d = chars[i];
                out.push(d);
                i += 1;
                if d == ']' {
                    break;
                }
            }
            continue;
        }
        let boundary =
            i == 0 || chars[i - 1].is_whitespace() || matches!(chars[i - 1], '(' | '[' | '{');
        if boundary
            && (starts_with(i, "http://") || starts_with(i, "https://") || starts_with(i, "www."))
        {
            while i < chars.len() && !chars[i].is_whitespace() && chars[i] != ')' && chars[i] != '>'
            {
                out.push(chars[i]);
                i += 1;
            }
            continue;
        }
        for upper in c.to_uppercase() {
            out.push(upper);
        }
        i += 1;
    }
    out
}

/// Prose and review comments: Host Grotesk body, Saira uppercase section heads, Martian Mono code,
/// hairlines, square flat code blocks and tables. The reading column keeps the full width the
/// screen gives it.
pub fn prose(s: &App, k: &Kit, source: &str, font: rune::TextStyle) -> El {
    let t = tone(k.dark);
    let shown = headlined(&s.name_mentions(source));
    let mut style = MarkdownStyle::from_kit(k)
        .body_font(font)
        .text(t.ink)
        .muted(t.second)
        .link(t.active)
        .heading_color(t.ink)
        .code_block_font(code_style())
        .code_block_padding(10.0, 8.0)
        .code_block_radius(0.0)
        .code_block(t.panel, t.hairline)
        .table_radius(0.0)
        .paragraph_margin(0.0, 12.0)
        .rule(t.hairline)
        .quote(t.hairline, 2.0, 10.0, t.second)
        .list(20.0, 4.0)
        .list_markers_outside(true)
        .strong_weight(600.0)
        .inline_code_bg(t.panel)
        .inline_code_text(t.code);
    for level in 1..=3 {
        style = style
            .heading_font(level, section_title_style())
            .heading_rule(level, t.hairline, 6.0);
    }
    style = style
        .heading_margin(1, 16.0, 6.0)
        .heading_margin(2, 14.0, 6.0)
        .heading_margin(3, 12.0, 6.0);
    let mut view = Markdown::new(shown)
        .selectable(true)
        .hard_breaks(true)
        .html_as_text(true)
        .autolink(true)
        .on_link_tx(|s: &mut App, url: &str, tx: &mut rune::Tx| crate::item::browse(s, tx, url));
    let pictures = s.pictures();
    if source.contains("![") {
        view = view.images(move |src| pictures.get(src).cloned());
    }
    view.render(&style).w_full()
}

pub fn body(
    s: &App,
    k: &Kit,
    which: Body,
    key: &'static str,
    source: &str,
    rows: usize,
    layer: &mut Vec<El>,
) -> El {
    let t = tone(k.dark);
    let markdown = s
        .selected_index()
        .and_then(|i| s.form_of(i))
        .is_some_and(|f| f.is_markdown(which.field()));
    let rich = s
        .draft
        .as_ref()
        .and_then(|d| d.body(which))
        .filter(|_| s.can_write() && !markdown);
    let head = row()
        .w_full()
        .min_h(28.0)
        .items_center()
        .gap(space::MD)
        .child(section_title(which.name(), t.ink))
        .child(row().grow(1.0));
    let out = col().key(key).w_full().gap(space::DENSE);
    let empty_source = source.trim().is_empty() || (!markdown && html::blocks(source).is_empty());
    let Some(rich) = rich else {
        if empty_source {
            return row()
                .key(key)
                .w_full()
                .min_h(28.0)
                .gap(space::MD)
                .items_center()
                .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
                .child(section_title(which.name(), t.ink))
                .child(note(k, "No text."));
        }
        let shown = if markdown {
            prose(s, k, source, body_long_style())
        } else {
            blocks(s, k, source)
        };
        // Reading-only prose closes on the same hairline an editable field draws under its text,
        // so every body section ends on one rule and the screen can space sections without doubles.
        let lined = col()
            .w_full()
            .pb(space::CARD)
            .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
            .child(shown);
        if !markdown {
            return out.child(head).child(lined);
        }
        let note_line = note(
            k,
            "This text is stored as Markdown. Edit it in Azure DevOps.",
        )
        .w_full();
        return out
            .child(head.child(chip(k, "Read-only")))
            .child(note_line)
            .child(lined);
    };
    let locked = rich.is_locked();
    let blank = rich.pieces.iter().all(|p| {
        p.edit
            .as_ref()
            .is_some_and(|e| e.text.trim().is_empty() && e.pills().next().is_none())
    });
    let out = if blank {
        col().key(key).w_full().gap(space::XXS)
    } else {
        out
    };
    let mut out = out.child(if locked {
        head.child(chip(k, "Part read-only"))
    } else {
        head
    });
    if locked {
        out = out.child(note(k, "The marked parts have formatting that this app cannot keep, so they stay as they are. You can edit the text around them.").w_full());
    }
    let mut first = true;
    for (i, piece) in rich.pieces.iter().enumerate() {
        match &piece.edit {
            Some(edit) => {
                let name = if first {
                    format!("{key}-edit")
                } else {
                    format!("{key}-edit-{i}")
                };
                first = false;
                let min_rows = if blank { 1 } else { 2 };
                out = out.child(pad(
                    s,
                    k,
                    Pad::Body(which, i),
                    name,
                    which.name(),
                    "No text",
                    edit,
                    (min_rows, rows),
                    layer,
                ));
            }
            None if is_blank(piece.source()) => {}
            None => {
                out = out.child(
                    col()
                        .key(format!("{key}-locked-{i}"))
                        .w_full()
                        .pl(space::LG)
                        .border_sides([0.0, 0.0, 0.0, 2.0], t.outline)
                        .child(blocks(s, k, piece.source())),
                )
            }
        }
    }
    out
}
