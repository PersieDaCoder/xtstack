//! Rows that a person can press or read: the sidebar, lists in a card, steps and key lines.

use rune::{El, Key, Mods, Tx, col, icon, row};
use rune_kit::{Keybind, Kit, glyphs};

use crate::badges::count_badge;
use crate::controls::words;
use crate::theme::{corner, space, tone};
use crate::type_styles::{body_medium_style, body_small_medium_style, body_small_style, body_style, code_style, data_style};

/// The height of a sidebar row.
pub const NAV_ROW_H: f32 = 32.0;

/// What a sidebar row shows.
pub struct NavRow {
    pub key: String,
    /// The sidebar is open. A closed sidebar shows only the mark.
    pub open: bool,
    pub on: bool,
    pub mark: El,
    pub name: String,
    pub label: String,
    pub help: String,
    pub fact: Option<String>,
    pub mono: bool,
    /// The fact is news, so it shows as a pill.
    pub badge: bool,
}

/// The label of a row says the text that shows, so voice control finds the row by that text.
fn spoken(label: String, name: &str, fact: Option<&str>) -> String {
    let Some(fact) = fact else { return label };
    match label.find(name) {
        Some(at) => {
            let (before, after) = label.split_at(at + name.len());
            format!("{before} {fact}{after}")
        }
        None => format!("{label}: {name} {fact}"),
    }
}

/// A row of the sidebar: a mark, a name and one fact.
pub fn nav_row<S: 'static>(k: &Kit, line: NavRow, act: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    let t = tone(k.dark);
    let NavRow { key, open, on, mark, name, label, help, fact, mono, badge } = line;
    let label = spoken(label, &name, fact.as_deref().filter(|_| open));
    let mut out = row()
        .key(key)
        .h(NAV_ROW_H)
        .items_center()
        .radius(corner::ROW)
        .role("button")
        .label(label)
        .help(help)
        .focusable(true)
        .focus_ring(2.0, -2.0, t.marker)
        .hover_fill(t.ink.alpha(0.04))
        .on_press(move |s: &mut S, tx: &mut Tx| act(s, tx))
        .child(row().size(20.0, 20.0).center().child(mark));
    if on {
        out = out.fill(t.ink.alpha(if k.dark { 0.10 } else { 0.06 })).a11y_selected(true);
    }
    if !open {
        return out.w(36.0).justify_center();
    }
    let font = match (mono, on) {
        (true, _) => code_style(),
        (_, true) => body_medium_style(),
        _ => body_style(),
    };
    out.w_full().px(space::MD).gap(space::DENSE).child(words(name, font, t.ink).w(0.0).grow(1.0).min_w(0.0).truncate()).children(fact.map(
        |fact| {
            if !badge {
                return words(fact, body_small_style(), t.second);
            }
            count_badge(k.dark, 20.0, fact)
        },
    ))
}

/// A group of sidebar rows under its name. An empty group does not show.
pub fn nav_group(k: &Kit, name: &'static str, rows: Vec<El>) -> Option<El> {
    let t = tone(k.dark);
    (!rows.is_empty()).then(|| {
        col()
            .key(format!("side-{}", name.to_lowercase()))
            .w_full()
            .role("group")
            .label(name)
            .child(row().h(28.0).px(space::MD).items_center().child(words(name, body_small_medium_style(), t.second).role("heading")))
            .children(rows)
    })
}

/// A row of a list in a card. Enter opens it, also when the list takes the other keys.
pub fn press_row<S: 'static>(k: &Kit, shell: El, label: String, open: impl Fn(&mut S, &mut Tx) + Clone + 'static) -> El {
    let t = tone(k.dark);
    let enter = open.clone();
    shell
        .w_full()
        .px(space::XL)
        .focus_ring(2.0, -2.0, t.marker)
        .role("button")
        .label(label)
        .focusable(true)
        .hover_fill(t.ink.alpha(0.04))
        .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
        .on_press(move |s: &mut S, tx: &mut Tx| open(s, tx))
        .on_key_preview(move |s: &mut S, ev, tx: &mut Tx| {
            let hit = ev.key == Key::Enter && ev.mods == Mods::default();
            if hit {
                enter(s, tx);
            }
            hit
        })
}

/// A flat row with a hairline below it: no box, and hover tints the row.
pub fn ruled_row(k: &Kit, key: String, name: String) -> El {
    let t = tone(k.dark);
    col()
        .key(key)
        .w_full()
        .py(space::DENSE)
        .gap(space::XS)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
        .hover_fill(t.ink.alpha(0.05))
        .role("button")
        .label(name.trim().to_owned())
        .focusable(true)
}

/// A setting that cannot change, with a lock in the place of the checkbox. It is not a disabled
/// checkbox, so assistive technology reads it in the normal flow.
pub fn locked_row(k: &Kit, key: String, name: &str, note: &str) -> El {
    let t = tone(k.dark);
    let mut line = row()
        .key(key)
        .min_h(28.0)
        .gap(space::MD)
        .items_center()
        .label(format!("{name}, always shown"))
        .child(row().size(16.0, 16.0).items_center().justify_center().child(icon(&glyphs::LOCK, 12.0).color(t.second)))
        .child(words(name.to_owned(), body_style(), t.ink))
        .child(words("Always shown", body_small_style(), t.second));
    if !note.is_empty() {
        line = line.help(note.to_owned());
    }
    line
}

/// The steps of a flow. The current step has a fill and the steps before it say "Done".
pub fn step_list<'a>(k: &Kit, key: &'static str, names: impl IntoIterator<Item = &'a str>, now: usize) -> El {
    let t = tone(k.dark);
    let mut out =
        col().key(key).w(220.0).h_full().px(space::XL).py(space::XL).gap(space::XXS).border_sides([0.0, 1.0, 0.0, 0.0], t.hairline);
    for (i, name) in names.into_iter().enumerate() {
        let ink = if i == now { t.ink } else { t.second };
        let mut line = row()
            .w_full()
            .h(30.0)
            .px(space::MD)
            .gap(space::DENSE)
            .items_center()
            .child(words(format!("{}", i + 1), data_style(), ink))
            .child(words(name.to_owned(), body_style(), ink));
        if i == now {
            line = line.fill(t.chosen).radius(corner::ROW);
        }
        if i < now {
            line = line.child(row().grow(1.0)).child(words("Done", body_style(), t.active));
        }
        out = out.child(line);
    }
    out
}

/// One line of the keys dialog: the key caps, then what they do.
pub fn key_line(k: &Kit, keys: &[&'static str], what: &'static str) -> El {
    row()
        .w_full()
        .gap(space::LG)
        .items_center()
        .child(row().w(96.0).child(Keybind::new(keys).build(k)))
        .child(col().w(0.0).grow(1.0).min_w(0.0).child(words(what, body_style(), tone(k.dark).ink).wrap()))
}
