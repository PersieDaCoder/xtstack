//! Markdown as reading text.

use std::collections::HashMap;

use rune::{El, Image, TextStyle, Tx};
use rune_kit::{Kit, Markdown, MarkdownStyle};

use crate::theme::{corner, tone};
use crate::type_styles::{code_style, section_title_style};

/// Prose and review comments: system sans body, semibold section heads, JetBrains Mono code,
/// hairlines, and rounded code blocks and tables. The text takes the full width it gets.
pub fn prose<S: 'static>(
    k: &Kit,
    source: String,
    font: TextStyle,
    pictures: HashMap<String, Image>,
    open_link: impl Fn(&mut S, &str, &mut Tx) + 'static,
) -> El {
    let t = tone(k.dark);
    let mut style = MarkdownStyle::from_kit(k)
        .body_font(font)
        .text(t.ink)
        .muted(t.second)
        .link(t.active)
        .heading_color(t.ink)
        .code_block_font(code_style())
        .code_block_padding(10.0, 8.0)
        .code_block_radius(corner::ROW)
        .code_block(t.panel, t.hairline)
        .table_radius(corner::ROW)
        .paragraph_margin(0.0, 12.0)
        .rule(t.hairline)
        .quote(t.hairline, 2.0, 10.0, t.second)
        .list(20.0, 4.0)
        .list_markers_outside(true)
        .strong_weight(600.0)
        .inline_code_bg(t.panel)
        .inline_code_text(t.code);
    for level in 1..=3 {
        style = style.heading_font(level, section_title_style()).heading_rule(level, t.hairline, 6.0);
    }
    style = style.heading_margin(1, 16.0, 6.0).heading_margin(2, 14.0, 6.0).heading_margin(3, 12.0, 6.0);
    let has_pictures = source.contains("![");
    let mut view = Markdown::new(source).selectable(true).hard_breaks(true).html_as_text(true).autolink(true).on_link_tx(open_link);
    if has_pictures {
        view = view.images(move |src| pictures.get(src).cloned());
    }
    view.render(&style).w_full()
}
