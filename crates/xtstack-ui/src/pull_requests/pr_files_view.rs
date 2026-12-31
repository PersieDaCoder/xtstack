use rune::{El, Tx, col, el, row};
use rune_kit::diff::DiffView;
use rune_kit::syntax::{Syntax, SyntaxTheme};
use rune_kit::{FileNode, Kit, Tree, TreeItem, TreeStyle};

use crate::app::{App, short_time};
use crate::pull_requests::pr_review_state::{FileMark, Target};
use crate::shell::split_panes_state::Pane;
use crate::widgets::buttons::quiet;
use crate::widgets::controls::{Look, Picker, label, picker, pill, section_title, words};
use crate::widgets::theme::{diff_look, space, tone};
use crate::widgets::type_styles::{body_small_style, body_style, code_style, data_style};
use crate::widgets::{split_panes, theme, type_styles};

pub(crate) fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

pub(crate) fn tree(s: &App, k: &Kit, width: f32) -> El {
    let t = tone(k.dark);
    let read = s.reviewed.clone();
    let new = s.since.clone();
    let mut style = TreeStyle::from_kit(k);
    style.selected = t.chosen;
    style.row_height = theme::ROW_H;
    style = style.hover(t.ink.alpha(if t.dark { 0.06 } else { 0.05 }));
    let tree = Tree::new(|s: &App| &s.tree, |s: &mut App| &mut s.tree, |n: &FileNode<FileMark>| n.name.as_str())
        .name("Changed files")
        .row(move |n, r| {
            let item = TreeItem::file(n, r);
            match n.data {
                Some(mark) if read.contains(&mark.index) => {
                    item.label_color(t.second).trailing(words("Read", data_style(), t.second).key("read"))
                }
                Some(mark) if new.contains(&mark.index) => item.trailing(words("NEW", data_style(), t.marker).key("new")),
                Some(mark) => item.changes(mark.added as u32, mark.removed as u32),
                None => item,
            }
        })
        .on_select(|s: &mut App, id, tx| {
            let Some(index) = s.tree.get(id).and_then(|n| n.data).map(|m| m.index) else {
                return;
            };
            s.diff.set_collapsed(index, false);
            s.diff.scroll_to_file(index, tx);
        })
        .style(style)
        .row_el(move |s: &App, n, r, el| {
            let new = n.data.is_some_and(|mark| s.since.contains(&mark.index) && !s.reviewed.contains(&mark.index));
            let mut el = if new { el.label(format!("{} NEW", n.name)) } else { el };
            if r.selected {
                // The selected file carries the same 2px marker rule as the active tab and row.
                el = el.border_sides([0.0, 0.0, 0.0, 2.0], t.marker);
            }
            el
        })
        .scroll_bar(true)
        .build(s, k)
        .grow(1.0)
        .min_h(0.0);
    let total = s.diff.files().len();
    // The header must stay on one row inside the narrow (220pt) tree at 125% text. Measure the
    // candidates and drop the count wording, then the Unread label, before anything can overflow;
    // the keys (`read-count`, `unread-only`, `hide-files`) and their behaviour stay the same.
    // Zoom lays the view out in fewer (or more) points rather than scaling the point sizes, so
    // the header fit is decided from the 1x text measure and the layout width the tree receives.
    let measure = |text: &str, style: rune::TextStyle| rune::text::measure(text, &[], style, None).0;
    let inner = (width - 24.0).max(0.0);
    let gap = 5.0;
    let hide_w = 24.0;
    let read_full = format!("{} of {} read", s.reviewed.len(), total);
    let read_compact = format!("{}/{total}", s.reviewed.len());
    let read_full_w = measure(&read_full, data_style());
    let read_compact_w = measure(&read_compact, data_style());
    let title_w = measure("Files", type_styles::section_title_style());
    let unread_w = |name: &str| 12.0 + 5.0 + measure(name, body_small_style()) + 4.0;
    let fits = |read_w: f32, unread: f32| title_w + read_w + unread + hide_w + gap * 4.0 + 1.5 <= inner;
    let (read_text, unread_label, unread_icon_only) = if fits(read_full_w, unread_w("Unread only")) {
        (read_full, "Unread only", false)
    } else if fits(read_full_w, unread_w("Unread")) {
        (read_full, "Unread", false)
    } else if fits(read_compact_w, unread_w("Unread")) {
        (read_compact, "Unread", false)
    } else {
        (read_compact, "Unread", true)
    };
    let unread_mark = row()
        .size(12.0, 12.0)
        .items_center()
        .justify_center()
        .radius(2.0)
        .border(1.0, if s.unread_only { t.marker } else { t.outline })
        .children(s.unread_only.then(|| el().size(6.0, 6.0).fill(t.marker)));
    col()
        .key("tree-pane")
        .h_full()
        .min_w(0.0)
        .fill(t.panel)
        .child(
            row()
                .w_full()
                .h(34.0)
                .px(space::LG)
                .gap(gap)
                .items_center()
                .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
                .child(section_title("Files", t.ink))
                .child(row().grow(1.0))
                .child(words(read_text, data_style(), t.second).key("read-count"))
                .child(
                    row()
                        .key("unread-only")
                        .h(28.0)
                        .min_w(28.0)
                        .px(space::XS)
                        .gap(space::SM)
                        .items_center()
                        .radius(2.0)
                        .hover_fill(t.ink.alpha(0.05))
                        .role("checkbox")
                        .checked(s.unread_only)
                        .label("Unread only")
                        .help("Show unread files only")
                        .focusable(true)
                        .on_press(|s: &mut App| s.set_unread_only(!s.unread_only))
                        .child(unread_mark)
                        .children(
                            (!unread_icon_only)
                                .then(|| words(unread_label.to_owned(), body_small_style(), if s.unread_only { t.ink } else { t.second })),
                        ),
                )
                .child(split_panes::hide(k, Pane::Files)),
        )
        .child(tree)
}

pub fn syntax(dark: bool) -> SyntaxTheme {
    let t = tone(dark);
    let quiet = t.second;
    SyntaxTheme::neutral(dark)
        .with(Syntax::Keyword, t.code)
        .with(Syntax::Function, t.ink)
        .with(Syntax::Type, t.ink)
        .with(Syntax::Property, t.ink)
        .with(Syntax::Variable, t.ink)
        .with(Syntax::String, quiet)
        .with(Syntax::Number, t.code)
        .with(Syntax::Comment, quiet)
        .with(Syntax::Punctuation, quiet)
        .with(Syntax::Operator, quiet)
        .with(Syntax::Attribute, quiet)
        .with(Syntax::Heading, t.ink)
        .with(Syntax::Link, t.code)
        .with(Syntax::Regex, quiet)
        .with(Syntax::Inserted, t.code)
        .with(Syntax::Deleted, t.ink)
}

pub(crate) fn diff(s: &App, k: &Kit) -> El {
    let heads = k.clone();
    let view = DiffView::new(|s: &App| &s.diff, |s: &mut App| &mut s.diff)
        .on_comment(|s: &mut App, range, tx| s.start_compose(Target::Lines(range), tx))
        .on_visible_file(|s: &mut App, index| {
            if let Some(path) = s.diff.files().get(index).map(|f| f.path().to_owned()) {
                s.tree.select(&path);
            }
        })
        .header_actions(move |s: &App, file| {
            let on = s.reviewed.contains(&file);
            let mark = pill(&heads, if on { "Read" } else { "Mark read" }, Look::Outline)
                .help(if on { "Remove the mark (Shift+V)" } else { "Mark as read and go to the next unread file (V)" })
                .on_press(move |s: &mut App, tx: &mut Tx| if on { s.toggle_reviewed(file) } else { s.read_on(file, tx) })
                .build(&heads)
                .key("mark-read");
            row().child(mark)
        })
        .header_height(36.0)
        .focusable(true)
        .look(diff_look(k))
        .syntax_theme(syntax(k.dark))
        .code_font(code_style())
        .scroll_bar(true)
        .build(s, k);
    col().key("diff-pane").h_full().child(view)
}

pub(crate) fn compare_bar(s: &App, k: &Kit, layer: &mut Vec<El>) -> Option<El> {
    let t = tone(k.dark);
    let detail = s.detail.as_ref()?;
    let iterations = s.iterations();
    if iterations.len() < 2 {
        return None;
    }
    let latest = iterations.iter().map(|i| i.id).max().unwrap_or(detail.seen);
    let name = |id: u32| {
        iterations
            .iter()
            .find(|i| i.id == id)
            .map_or_else(|| format!("Push {id}"), |i| format!("Push {id} \u{00B7} {}", short_time(&i.when)))
    };
    let olds: Vec<u32> = std::iter::once(0).chain(iterations.iter().map(|i| i.id).filter(|id| *id < latest)).collect();
    let caption = if detail.from == 0 { "All changes".to_owned() } else { format!("Since {}", name(detail.from).to_lowercase()) };
    let options = olds
        .iter()
        .map(|&id| (if id == 0 { "All changes".to_owned() } else { format!("Since {}", name(id).to_lowercase()) }, id == detail.from))
        .collect();
    let choice = Picker { key: "compare", name: "Compare", caption, options, choose: |s, i| s.compare_since(i) };
    let news: Vec<u32> = iterations.iter().map(|i| i.id).filter(|id| *id > detail.from).collect();
    let until = Picker {
        key: "compare-to",
        name: "Compare to",
        caption: format!("Push {} of {latest}", detail.seen),
        options: news.iter().map(|&id| (name(id), id == detail.seen)).collect(),
        choose: |s, i| s.compare_until(i),
    };
    let mut bar = row()
        .key("compare-bar")
        .w_full()
        .h(40.0)
        .px(space::XL)
        .gap(space::LG)
        .items_center()
        .child(label("Changes", t.second))
        .child(picker(s, k, choice, layer))
        .child(words("to", body_style(), t.second))
        .child(picker(s, k, until, layer));
    if let Some((seen, latest)) = s.is_new_push() {
        bar = bar
            .child(
                words(
                    format!(
                        "{} newer not shown.",
                        if latest - seen == 1 { "1 push is".to_owned() } else { format!("{} pushes are", latest - seen) }
                    ),
                    body_style(),
                    t.danger,
                )
                .key("behind"),
            )
            .child(quiet(k, "show-new", "Show the new changes", "", move |s, _| s.compare(seen, latest)));
    } else if let Some(reviewed) = s.pulls.overview.as_ref().and_then(|o| o.reviewed).filter(|r| *r < latest && *r != detail.from) {
        bar = bar.child(quiet(k, "since-mine", "Changes since my last comment", "", move |s, _| s.compare(reviewed, latest)));
    }
    Some(bar)
}
