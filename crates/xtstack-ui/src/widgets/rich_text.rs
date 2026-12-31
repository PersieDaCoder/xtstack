use rune::{HtmlImage, HtmlOptions, HtmlPill, TextEdit};
use xtstack_core::html::{can_write, edit_loses, escape, is_blank, mention, parts, to_text};

use crate::widgets::html_blocks::{attribute, unescape};

#[derive(Clone)]
pub struct Piece {
    html: String,
    clean: TextEdit,
    pub edit: Option<TextEdit>,
}

#[derive(Clone)]
pub struct Rich {
    source: String,
    pub pieces: Vec<Piece>,
}

pub fn mentions_in(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(at) = rest.find("<a ") {
        let ends = rest[at..].find('>').map(|e| at + e).and_then(|e| rest[e..].find("</a>").map(|c| (e, e + c)));
        let Some((end, close)) = ends else { break };
        let id = attribute(&rest[at + 1..end], "data-vss-mention")
            .and_then(|m| m.rsplit(',').next().map(|g| g.trim().to_owned()))
            .filter(|g| !g.is_empty());
        match id {
            Some(id) => {
                out.push_str(&rest[..at]);
                out.push_str(&format!("<img src=\"mention:{}\" alt=\"{}\">", escape(&id), escape(&unescape(&rest[end + 1..close]))));
                rest = &rest[close + 4..];
            }
            None => {
                out.push_str(&rest[..=end]);
                rest = &rest[end + 1..];
            }
        }
    }
    out.push_str(rest);
    out
}

pub fn mentions_out(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(at) = rest.find("<img ") {
        let Some(end) = rest[at..].find('>').map(|e| at + e) else { break };
        let tag = &rest[at + 1..end];
        out.push_str(&rest[..at]);
        match attribute(tag, "src").as_deref().and_then(|s| s.strip_prefix("mention:")) {
            Some(id) => out.push_str(&mention(id, attribute(tag, "alt").unwrap_or_default().trim_start_matches('@'))),
            None => out.push_str(&rest[at..=end]),
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

pub fn can_edit(html: &str) -> bool {
    can_write(html)
}

pub fn read(html: &str) -> TextEdit {
    let html = &mentions_in(html);
    let options = HtmlOptions::default().allow_color(true).import_images(|src, alt| Some(HtmlPill::from_alt(src, alt)));
    TextEdit::from_html_with(html, options).rich()
}

pub fn export(edit: &TextEdit) -> String {
    if edit.text.trim().is_empty() && edit.pills().next().is_none() {
        return String::new();
    }
    mentions_out(&edit.to_html_with(HtmlOptions::default().export_images(|id, label| Some(HtmlImage::new(id).pill_alt(label)))))
}

fn same(a: &TextEdit, b: &TextEdit) -> bool {
    a.text == b.text && a.marks() == b.marks() && a.blocks() == b.blocks() && a.soft_breaks() == b.soft_breaks()
}

impl Piece {
    fn new(html: &str, editable: bool) -> Piece {
        let clean = if editable { read(html) } else { TextEdit::new("") };
        Piece { html: html.to_owned(), edit: editable.then(|| clean.clone()), clean }
    }

    pub fn source(&self) -> &str {
        &self.html
    }

    fn changed(&self) -> bool {
        self.edit.as_ref().is_some_and(|edit| !same(edit, &self.clean))
    }

    fn html(&self) -> String {
        match &self.edit {
            Some(edit) if self.changed() => export(edit),
            _ => self.html.clone(),
        }
    }
}

impl Rich {
    pub fn new(html: &str) -> Rich {
        let mut pieces: Vec<Piece> = parts(html).iter().map(|p| Piece::new(&p.html, p.editable)).collect();
        let blank = |p: &Piece| p.edit.is_some() && is_blank(&p.html);
        if pieces.len() > 1 {
            pieces.iter_mut().filter(|p| blank(p)).for_each(|p| p.edit = None);
        }
        if pieces.is_empty() {
            pieces.push(Piece::new("", true));
        }
        Rich { source: html.to_owned(), pieces }
    }

    pub fn changed(&self) -> bool {
        self.pieces.iter().any(Piece::changed)
    }

    pub fn html(&self) -> String {
        self.pieces.iter().map(Piece::html).collect()
    }

    pub fn text(&self) -> String {
        to_text(&self.html())
    }

    pub fn old_text(&self) -> String {
        to_text(&self.source)
    }

    pub fn loses(&self) -> bool {
        self.changed() && edit_loses(&self.source, &self.html())
    }

    pub fn is_locked(&self) -> bool {
        self.pieces.iter().any(|p| p.edit.is_none() && !is_blank(&p.html))
    }

    pub fn edit(&mut self, piece: usize) -> Option<&mut TextEdit> {
        self.pieces.get_mut(piece)?.edit.as_mut()
    }

    pub fn first(&mut self) -> Option<&mut TextEdit> {
        self.pieces.iter_mut().find_map(|p| p.edit.as_mut())
    }

    pub fn set(&mut self, html: &str) {
        if let Some(edit) = self.first() {
            *edit = read(html);
        }
    }

    pub fn set_whole(&mut self, html: &str) {
        let new = Rich::new(html);
        let fits = new.pieces.len() == self.pieces.len()
            && new
                .pieces
                .iter()
                .zip(&self.pieces)
                .all(|(a, b)| a.edit.is_some() == b.edit.is_some() && (a.edit.is_some() || a.html == b.html));
        if fits {
            for (mine, kept) in self.pieces.iter_mut().zip(new.pieces) {
                if mine.html != kept.html {
                    mine.edit = kept.edit;
                }
            }
            return;
        }
        self.pieces = vec![Piece { html: self.source.clone(), clean: read(&self.source), edit: Some(read(html)) }];
    }

    pub fn carry(&self, server: &str) -> Rich {
        let mut next = Rich::new(server);
        if !self.changed() {
            return next;
        }
        let mine: Vec<&Piece> = self.pieces.iter().filter(|p| p.edit.is_some()).collect();
        let theirs = next.pieces.iter().filter(|p| p.edit.is_some()).count();
        if mine.len() == theirs {
            for (piece, old) in next.pieces.iter_mut().filter(|p| p.edit.is_some()).zip(mine) {
                if old.changed() {
                    piece.edit.clone_from(&old.edit);
                }
            }
        }
        next
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    pub fn over(&self, server: &str) -> Option<Rich> {
        let next = self.carry(server);
        if !self.changed() || next.changed() {
            return Some(next);
        }
        let html = self.html();
        if edit_loses(server, &html) {
            return None;
        }
        let piece = Piece { html: server.to_owned(), clean: read(server), edit: Some(read(&html)) };
        Some(Rich { source: server.to_owned(), pieces: vec![piece] })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_that_is_not_edited_goes_back_as_it_was() {
        for html in ["", "<p>a</p>", "<div><b>a</b> &nbsp;b</div>", "<p>a</p><table><tr><td>1</td></tr></table><p>b</p>"] {
            let rich = Rich::new(html);
            assert!(!rich.changed(), "{html}");
            assert_eq!(rich.html(), html);
        }
    }

    #[test]
    fn a_table_stays_when_the_text_around_it_changes() {
        let table = "<table><tr><td>1</td></tr></table>";
        let mut rich = Rich::new(&format!("<p>a</p>{table}<p>b</p>"));
        assert!(rich.is_locked());
        rich.first().unwrap().insert_user("Z");
        let html = rich.html();
        assert!(html.contains(table) && html.contains('Z') && html.contains("<p>b</p>"), "{html}");
        assert!(!rich.loses());
    }

    #[test]
    fn mentions_and_pasted_pictures_survive_an_edit() {
        let person = mention("9b2f0c1e-0000-4000-8000-0123456789ab", "Kim Example");
        let mut rich = Rich::new(&format!("<p>Hi {person} please look</p><p><img src=\"local:3\" alt=\"shot.png\"></p>"));
        assert!(!rich.changed() && !rich.is_locked());
        rich.first().unwrap().insert_user("Z");
        let out = rich.html();
        assert!(out.contains(&person), "{out}");
        assert!(out.contains("src=\"local:3\"") && out.contains("shot.png"), "{out}");
        assert!(!rich.loses(), "{out}");
    }

    #[test]
    fn marks_lists_and_images_survive_an_edit() {
        let mut rich = Rich::new(
            "<p><b>bold</b> <a href=\"https://example.com/\">link</a></p><ul><li>one</li></ul><p><img src=\"https://dev.azure.com/o/_apis/wit/attachments/1\" alt=\"shot.png\"></p>",
        );
        rich.first().unwrap().insert_user("new ");
        let html = rich.html();
        for part in ["<b>", "href=\"https://example.com/\"", "<li>", "shot.png", "attachments/1"] {
            assert!(html.contains(part) || part == "<b>" && html.contains("<strong>"), "{part} is lost: {html}");
        }
        assert!(!rich.loses(), "{html}");
    }
}
