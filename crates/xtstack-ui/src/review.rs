use rune::{El, Tx, col, el, icon, row};
use rune_kit::diff::{DiffMode, DiffView};
use rune_kit::syntax::{Syntax, SyntaxTheme};
use rune_kit::{Dialog, FileNode, Kit, Menu, MenuItem, TextArea, Tree, TreeItem, TreeStyle};
use xtstack_core::model::{Comment, PrStatus, Thread, ThreadStatus, Vote};

use crate::app::{
    App, COMPOSE_KEY, Compose, DraftComment, FileMark, Pane, PrPage, Submit, Target, is_open,
    short_time, thread_name, vote_label,
};
use crate::panes;
use crate::parts::{
    Look, Picker, PrPhase, avatar_at, chevron, chip, dot, field, icon_pill, label, never_enter,
    note, page_tab, person_avatar, picker, pill, pr_badge, rule, section_title, segmented,
    send_key, words,
};
use crate::pull;
use crate::send::{mark, snag, who};
use crate::theme::{
    self, PAGE_TAB_GAP, body_long_style, body_medium_style, body_semibold_style, body_small_style,
    body_style, code_style, data_style, diff_look, item_title_style, pr_route_narrow_style,
    pr_route_style, pr_title_narrow_style, pr_title_style, space, tone,
};
use crate::work::empty;

const VOTES: [Vote; 5] = [
    Vote::Approved,
    Vote::ApprovedWithSuggestions,
    Vote::NoVote,
    Vote::Waiting,
    Vote::Rejected,
];

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// A secondary text action with no pill padding: Host Grotesk sentence case, a cell tint on
/// hover, and a 28px row so the touch target stays comfortable while the ink lines up with the
/// column edge. Decision pills (Resolve, Comment, Submit, Complete) keep their pill outline.
pub(crate) fn quiet(
    k: &Kit,
    key: impl Into<String>,
    name: &str,
    help: &str,
    act: impl Fn(&mut App, &mut Tx) + 'static,
) -> El {
    let t = tone(k.dark);
    let action = row()
        .key(key.into())
        .min_w(28.0)
        .h(28.0)
        .px(space::XS)
        .items_center()
        .radius(2.0)
        .hover_fill(t.ink.alpha(if t.dark { 0.06 } else { 0.05 }))
        .role("button")
        .label(name.to_owned())
        .focusable(true)
        .on_press(act)
        .child(words(name.to_owned(), body_medium_style(), t.second));
    if help.is_empty() {
        action
    } else {
        action.help(help)
    }
}

/// A quiet action that may be unavailable; an unavailable action takes no focus and no press.
pub(crate) fn quiet_if(
    k: &Kit,
    key: impl Into<String>,
    name: &str,
    help: &str,
    enabled: bool,
    act: impl Fn(&mut App, &mut Tx) + 'static,
) -> El {
    if enabled {
        quiet(k, key, name, help, act)
    } else {
        let t = tone(k.dark);
        let action = row()
            .key(key.into())
            .min_w(28.0)
            .h(28.0)
            .px(space::XS)
            .items_center()
            .radius(2.0)
            .role("button")
            .label(name.to_owned())
            .disabled(true)
            .child(words(name.to_owned(), body_medium_style(), t.second));
        if help.is_empty() {
            action
        } else {
            action.help(help)
        }
    }
}

/// A filled Primary pill while it can act; when unavailable it becomes an outline pill with
/// readable Dim ink instead of a 45%-opacity wash, so a disabled action never looks like a
/// smudged button. Keys, labels and press behaviour stay the same.
pub(crate) fn primary_or_outline(k: &Kit, name: &str, enabled: bool) -> rune_kit::Button {
    pill(
        k,
        name,
        if enabled {
            Look::Primary
        } else {
            Look::Outline
        },
    )
}

fn composer(k: &Kit, compose: &Compose) -> El {
    let t = tone(k.dark);
    let name = match &compose.target {
        Target::Lines(range) if range.start.line != range.end.line => format!(
            "Comment on lines {} to {}",
            range.start.line, range.end.line
        ),
        Target::Lines(range) => format!("Comment on line {}", range.end.line),
        Target::Reply(_) => "Reply".into(),
        Target::Pr => "Comment on the pull request".into(),
    };
    let input = TextArea::new(&compose.body)
        .plain()
        .width(None)
        .auto_grow(2, 8)
        .return_inserts_newline(true)
        .label(name.clone())
        .placeholder("Write a comment. Paste a screenshot here.")
        .on_edit_opt(|s: &mut App| s.compose.as_mut().map(|c| &mut c.body))
        .on_input_paste(
            |s: &mut App, content: &rune::ClipboardContent, _: &mut Tx| s.paste_markdown(content),
        )
        .on_key(App::on_confirm_key)
        .build(k)
        .key(COMPOSE_KEY);
    col()
        .w_full()
        .gap(space::MD)
        .child(words(name, body_small_style(), t.second))
        .child(field(k, compose.body.focused, input))
        .child(
            row()
                .gap(space::MD)
                .child(
                    primary_or_outline(
                        k,
                        if compose.editing.is_some() {
                            "Save draft"
                        } else {
                            "Add to draft"
                        },
                        !compose.body.text.trim().is_empty(),
                    )
                    .disabled(compose.body.text.trim().is_empty())
                    .on_press(|s: &mut App| s.add_to_draft())
                    .build(k)
                    .key("compose-add"),
                )
                .child(quiet(
                    k,
                    "compose-cancel",
                    if compose.editing.is_some() {
                        "Undo edit"
                    } else {
                        "Discard"
                    },
                    "Esc keeps the text as a draft",
                    |s, _| s.cancel_compose(),
                )),
        )
}

fn draft_card(k: &Kit, draft: &DraftComment) -> El {
    let t = tone(k.dark);
    let id = draft.id;
    col()
        .w_full()
        .gap(space::XS)
        .child(
            row()
                .w_full()
                .gap(space::MD)
                .items_center()
                .child(chip(k, "Draft"))
                .child(
                    words(
                        if draft.lost {
                            "The line changed: check the text"
                        } else {
                            "Not sent"
                        },
                        if draft.lost {
                            body_small_style()
                        } else {
                            data_style()
                        },
                        if draft.lost { t.danger } else { t.second },
                    )
                    .key("draft-place"),
                )
                .child(row().grow(1.0))
                .child(quiet(
                    k,
                    format!("edit-draft-{id}"),
                    "Edit",
                    "",
                    move |s, tx| s.edit_draft(id, tx),
                ))
                .child(quiet(
                    k,
                    format!("remove-draft-{id}"),
                    "Remove",
                    "",
                    move |s, _| s.drop_draft(id),
                )),
        )
        .child(
            words(draft.body.clone(), body_long_style(), t.ink)
                .wrap()
                .selectable(true),
        )
}

const STATUSES: [ThreadStatus; 6] = [
    ThreadStatus::Active,
    ThreadStatus::Pending,
    ThreadStatus::Fixed,
    ThreadStatus::WontFix,
    ThreadStatus::Closed,
    ThreadStatus::ByDesign,
];

fn status_row(s: &App, k: &Kit, thread: &Thread) -> El {
    let t = tone(k.dark);
    let id = thread.id;
    let live = is_open(thread.status);
    let name = row()
        .gap(space::SM)
        .items_center()
        .child(dot(if live { t.active_dot } else { t.second }))
        .child(words(
            thread_name(thread.status),
            body_style(),
            if live { t.active } else { t.second },
        ));
    if !s.can_write() {
        return name;
    }
    let mut out = row().gap(space::SM).items_center().flex_wrap().child(name);
    if s.status_for == Some(id) {
        for status in STATUSES.into_iter().filter(|st| *st != thread.status) {
            out = out.child(
                pill(k, thread_name(status), Look::Outline)
                    .on_press(move |s: &mut App| s.plan_thread(id, status))
                    .build(k)
                    .key(format!(
                        "thread-{id}-{}",
                        thread_name(status).to_lowercase().replace([' ', '\''], "-")
                    )),
            );
        }
        return out;
    }
    let quick = if live {
        ThreadStatus::Fixed
    } else {
        ThreadStatus::Active
    };
    out.child(
        pill(
            k,
            if live { "Resolve" } else { "Reactivate" },
            Look::Outline,
        )
        .on_press(move |s: &mut App| s.plan_thread(id, quick))
        .build(k)
        .key(format!("thread-quick-{id}")),
    )
    .child(quiet(
        k,
        format!("thread-status-{id}"),
        "Status",
        "Choose another status",
        move |s, _| s.status_for = Some(id),
    ))
}

fn comment_head(s: &App, k: &Kit, author: &str, verb: &str, when: &str) -> El {
    let t = tone(k.dark);
    row()
        .w_full()
        .min_w(0.0)
        .gap(space::MD)
        .items_center()
        .child(person_avatar(
            s,
            k,
            author,
            body_semibold_style(),
            t.ink,
            24.0,
        ))
        .child(words(verb.to_owned(), body_small_style(), t.second))
        .child(row().grow(1.0))
        .child(words(short_time(when), data_style(), t.second))
}

fn root_comment(s: &App, k: &Kit, thread_id: u32, comment: &Comment) -> El {
    col()
        .key(format!("thread-{thread_id}-root"))
        .w_full()
        .min_w(0.0)
        .gap(space::XS)
        .child(comment_head(
            s,
            k,
            &comment.author,
            "opened this thread",
            &comment.when,
        ))
        .child(crate::text::prose(s, k, &comment.body, body_long_style()))
}

fn reply_comment(s: &App, k: &Kit, thread_id: u32, index: usize, comment: &Comment) -> El {
    col()
        .key(format!("thread-{thread_id}-reply-{index}"))
        .w_full()
        .min_w(0.0)
        .gap(space::XS)
        .child(comment_head(
            s,
            k,
            &comment.author,
            "replied",
            &comment.when,
        ))
        .child(crate::text::prose(s, k, &comment.body, body_long_style()))
}

/// The replies of one thread, nested in a tinted block with a left thread rule so a reply never
/// reads as another top-level comment. The group header and rule only appear when the thread has
/// replies, a reply draft, or a reply composer.
fn replies(s: &App, k: &Kit, thread: &Thread) -> Option<El> {
    let t = tone(k.dark);
    let id = thread.id;
    let count = thread.comments.len().saturating_sub(1);
    let drafts: Vec<&DraftComment> = s
        .drafts
        .iter()
        .filter(|d| d.target == Target::Reply(id))
        .collect();
    let composing = s
        .compose
        .as_ref()
        .is_some_and(|c| c.target == Target::Reply(id));
    if count == 0 && drafts.is_empty() && !composing {
        return None;
    }
    let mut group = col()
        .key(format!("thread-{id}-replies"))
        .w_full()
        .min_w(0.0)
        .gap(space::MD)
        .pl(space::LG)
        .pr(space::MD)
        .py(space::MD)
        .radius(2.0)
        .fill(t.ink.alpha(0.035))
        .border_sides([0.0, 0.0, 0.0, 2.0], t.outline);
    if count > 0 {
        let name = if count == 1 {
            "1 reply".to_owned()
        } else {
            format!("{count} replies")
        };
        group = group.child(
            row()
                .key(format!("thread-{id}-replies-head"))
                .w_full()
                .gap(space::SM)
                .items_center()
                .child(label(name, t.second)),
        );
    }
    for (index, comment) in thread.comments.iter().enumerate().skip(1) {
        group = group.child(reply_comment(s, k, id, index, comment));
    }
    for draft in drafts {
        group = group.child(draft_card(k, draft).key(format!("reply-{}", draft.id)));
    }
    if let Some(compose) = s.compose.as_ref().filter(|c| c.target == Target::Reply(id)) {
        group = group.child(composer(k, compose));
    }
    Some(group)
}

fn thread_card(s: &App, k: &Kit, thread: &Thread) -> El {
    let t = tone(k.dark);
    let id = thread.id;
    let composing = s
        .compose
        .as_ref()
        .is_some_and(|c| c.target == Target::Reply(id));
    let mut card = col()
        .key(format!("thread-{id}-card"))
        .w_full()
        .min_w(0.0)
        .gap(space::SM)
        .px(space::LG)
        .py(space::MD)
        .radius(2.0)
        .fill(t.panel)
        .border(1.0, t.hairline)
        .child(
            row()
                .w_full()
                .min_w(0.0)
                .gap(space::MD)
                .items_center()
                .flex_wrap()
                .child(
                    words(thread_place(thread), data_style(), t.second)
                        .truncate()
                        .key(format!("thread-{id}-place")),
                )
                .child(row().grow(1.0))
                .child(status_row(s, k, thread)),
        );
    if let Some(root) = thread.comments.first() {
        card = card.child(root_comment(s, k, id, root));
    }
    if let Some(group) = replies(s, k, thread) {
        card = card.child(group);
    }
    if !composing {
        card = card.child(row().w_full().child(quiet(
            k,
            format!("reply-{id}"),
            "Reply",
            "",
            move |s, tx| s.start_compose(Target::Reply(id), tx),
        )));
    }
    card
}

fn tree(s: &App, k: &Kit, width: f32) -> El {
    let t = tone(k.dark);
    let read = s.reviewed.clone();
    let new = s.since.clone();
    let mut style = TreeStyle::from_kit(k);
    style.selected = t.chosen;
    style.row_height = theme::ROW_H;
    style = style.hover(t.ink.alpha(if t.dark { 0.06 } else { 0.05 }));
    let tree = Tree::new(
        |s: &App| &s.tree,
        |s: &mut App| &mut s.tree,
        |n: &FileNode<FileMark>| n.name.as_str(),
    )
    .name("Changed files")
    .row(move |n, r| {
        let item = TreeItem::file(n, r);
        match n.data {
            Some(mark) if read.contains(&mark.index) => item
                .label_color(t.second)
                .trailing(words("Read", data_style(), t.second).key("read")),
            Some(mark) if new.contains(&mark.index) => {
                item.trailing(words("NEW", data_style(), t.marker).key("new"))
            }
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
        let new = n
            .data
            .is_some_and(|mark| s.since.contains(&mark.index) && !s.reviewed.contains(&mark.index));
        let mut el = if new {
            el.label(format!("{} NEW", n.name))
        } else {
            el
        };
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
    let measure =
        |text: &str, style: rune::TextStyle| rune::text::measure(text, &[], style, None).0;
    let inner = (width - 24.0).max(0.0);
    let gap = 5.0;
    let hide_w = 24.0;
    let read_full = format!("{} of {} read", s.reviewed.len(), total);
    let read_compact = format!("{}/{total}", s.reviewed.len());
    let read_full_w = measure(&read_full, data_style());
    let read_compact_w = measure(&read_compact, data_style());
    let title_w = measure("Files", theme::section_title_style());
    let unread_w = |name: &str| 12.0 + 5.0 + measure(name, body_small_style()) + 4.0;
    let fits =
        |read_w: f32, unread: f32| title_w + read_w + unread + hide_w + gap * 4.0 + 1.5 <= inner;
    let (read_text, unread_label, unread_icon_only) = if fits(read_full_w, unread_w("Unread only"))
    {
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
                        .children((!unread_icon_only).then(|| {
                            words(
                                unread_label.to_owned(),
                                body_small_style(),
                                if s.unread_only { t.ink } else { t.second },
                            )
                        })),
                )
                .child(panes::hide(k, Pane::Files)),
        )
        .child(tree)
}

fn thread_place(thread: &Thread) -> String {
    match (&thread.path, thread.line) {
        (Some(path), Some(line)) => format!("{}:{line}", file_name(path)),
        (Some(path), None) => file_name(path).to_owned(),
        _ => "Whole pull request".into(),
    }
}

fn draft_place(draft: &DraftComment) -> String {
    match &draft.target {
        Target::Pr => "Whole pull request".into(),
        Target::Reply(id) => format!("Reply to thread {id}"),
        Target::Lines(_) if draft.path.is_empty() => "Line comment".into(),
        Target::Lines(_) => draft.line.map_or_else(
            || file_name(&draft.path).to_owned(),
            |line| format!("{}:{line}", file_name(&draft.path)),
        ),
    }
}

fn compose_place(s: &App, compose: &Compose) -> String {
    match &compose.target {
        Target::Pr => "Whole pull request".into(),
        Target::Reply(id) => format!("Reply to thread {id}"),
        Target::Lines(range) => {
            let path = s
                .detail
                .as_ref()
                .and_then(|d| d.files.get(range.file))
                .map(|f| file_name(&f.path).to_owned())
                .unwrap_or_else(|| "Line".into());
            format!("{path}:{}", range.end.line)
        }
    }
}

fn thread_block(s: &App, k: &Kit, thread: &Thread) -> El {
    col()
        .key(format!("thread-{}", thread.id))
        .w_full()
        .min_w(0.0)
        .pt(0.0)
        .pb(0.0)
        .child(thread_card(s, k, thread))
}

pub(crate) fn comments(s: &App, k: &Kit, _layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let open = s.threads.iter().filter(|t| is_open(t.status)).count();
    let mut out = col().key("pr-comments").w_full().gap(space::LG).child(
        row()
            .key("pr-comments-head")
            .w_full()
            .min_h(28.0)
            .gap(space::MD)
            .items_center()
            .flex_wrap()
            .child(section_title("Comments", t.ink))
            .child(
                words(
                    format!("{} threads, {} open", s.threads.len(), open),
                    data_style(),
                    t.second,
                )
                .key("pr-comments-count"),
            )
            .child(row().grow(1.0))
            .children(s.can_write().then(|| {
                pill(k, "Comment on pull request", Look::Outline)
                    .on_press(|s: &mut App, tx: &mut Tx| s.start_compose(Target::Pr, tx))
                    .build(k)
                    .key("overview-comment")
            })),
    );
    if let Some(compose) = s
        .compose
        .as_ref()
        .filter(|c| !matches!(c.target, Target::Reply(_)))
    {
        out = out.child(
            col()
                .key("compose-pr")
                .w_full()
                .gap(space::SM)
                .py(space::MD)
                .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
                .child(words(compose_place(s, compose), data_style(), t.second))
                .child(composer(k, compose)),
        );
    }
    for draft in s
        .drafts
        .iter()
        .filter(|d| !matches!(d.target, Target::Reply(_)))
    {
        out = out.child(
            col()
                .key(format!("draft-{}", draft.id))
                .w_full()
                .gap(space::XS)
                .py(space::MD)
                .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
                .child(words(draft_place(draft), data_style(), t.second))
                .child(draft_card(k, draft)),
        );
    }
    for thread in &s.threads {
        out = out.child(thread_block(s, k, thread));
    }
    if s.threads.is_empty() && s.drafts.is_empty() && s.compose.is_none() {
        out = out.child(note(k, "No comments yet."));
    }
    out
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

fn diff(s: &App, k: &Kit) -> El {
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
                .help(if on {
                    "Remove the mark (Shift+V)"
                } else {
                    "Mark as read and go to the next unread file (V)"
                })
                .on_press(move |s: &mut App, tx: &mut Tx| {
                    if on {
                        s.toggle_reviewed(file)
                    } else {
                        s.read_on(file, tx)
                    }
                })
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

fn vote_menu(s: &App, k: &Kit, most: f32, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let open = s.open_menu == Some("vote");
    let trigger = row()
        .key("vote")
        .h(28.0)
        .px(space::CARD)
        .gap(space::MD)
        .items_center()
        .radius(999.0)
        .border(1.0, t.outline)
        .hover_fill(t.ink.alpha(0.08))
        .role("button")
        .label(format!("Vote: {}", vote_label(s.vote)))
        .focusable(true)
        .expanded(open)
        .on_press(|s: &mut App| {
            s.open_menu = if s.open_menu == Some("vote") {
                None
            } else {
                Some("vote")
            }
        })
        .max_w(most)
        .child(
            label(format!("Vote: {}", vote_label(s.vote)), t.ink)
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        )
        .child(chevron(t.second));
    let mut menu = Menu::new("vote-menu")
        .trigger(trigger)
        .open(open)
        .keybind_shortcuts(true)
        .on_close(|s: &mut App| s.open_menu = None);
    for (i, vote) in VOTES.into_iter().enumerate() {
        menu = menu.item(
            MenuItem::new(vote_label(vote))
                .key(format!("vote{i}"))
                .danger(vote == Vote::Rejected)
                .checked(s.vote == vote)
                .shortcut(format!("{}", i + 1))
                .access_key(char::from(b'1' + i as u8))
                .on_select_tx(move |s: &mut App, _: &mut Tx| s.set_vote(vote)),
        );
    }
    menu.build(k, layer)
}

fn compare_bar(s: &App, k: &Kit, layer: &mut Vec<El>) -> Option<El> {
    let t = tone(k.dark);
    let detail = s.detail.as_ref()?;
    let iterations = s.iterations();
    if iterations.len() < 2 {
        return None;
    }
    let latest = iterations.iter().map(|i| i.id).max().unwrap_or(detail.seen);
    let name = |id: u32| {
        iterations.iter().find(|i| i.id == id).map_or_else(
            || format!("Push {id}"),
            |i| format!("Push {id} \u{00B7} {}", short_time(&i.when)),
        )
    };
    let olds: Vec<u32> = std::iter::once(0)
        .chain(iterations.iter().map(|i| i.id).filter(|id| *id < latest))
        .collect();
    let caption = if detail.from == 0 {
        "All changes".to_owned()
    } else {
        format!("Since {}", name(detail.from).to_lowercase())
    };
    let options = olds
        .iter()
        .map(|&id| {
            (
                if id == 0 {
                    "All changes".to_owned()
                } else {
                    format!("Since {}", name(id).to_lowercase())
                },
                id == detail.from,
            )
        })
        .collect();
    let choice = Picker {
        key: "compare",
        name: "Compare",
        caption,
        options,
        choose: |s, i| s.compare_since(i),
    };
    let news: Vec<u32> = iterations
        .iter()
        .map(|i| i.id)
        .filter(|id| *id > detail.from)
        .collect();
    let until = Picker {
        key: "compare-to",
        name: "Compare to",
        caption: format!("Push {} of {latest}", detail.seen),
        options: news
            .iter()
            .map(|&id| (name(id), id == detail.seen))
            .collect(),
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
                        if latest - seen == 1 {
                            "1 push is".to_owned()
                        } else {
                            format!("{} pushes are", latest - seen)
                        }
                    ),
                    body_style(),
                    t.danger,
                )
                .key("behind"),
            )
            .child(quiet(
                k,
                "show-new",
                "Show the new changes",
                "",
                move |s, _| s.compare(seen, latest),
            ));
    } else if let Some(reviewed) = s
        .pulls
        .overview
        .as_ref()
        .and_then(|o| o.reviewed)
        .filter(|r| *r < latest && *r != detail.from)
    {
        bar = bar.child(quiet(
            k,
            "since-mine",
            "Changes since my last comment",
            "",
            move |s, _| s.compare(reviewed, latest),
        ));
    }
    Some(bar)
}

/// Underline tabs for the pull request pages. The keys stay `pr-page` and `page-*`; each tab is
/// a real focusable `tab` with `aria-selected`, so keyboard and assistive tech keep working.
fn page_tabs(s: &App, k: &Kit) -> El {
    let pages = [
        (PrPage::Overview, "Overview", "page-overview", None),
        (
            PrPage::Files,
            "Files",
            "page-files",
            s.detail.as_ref().map(|d| d.files.len()),
        ),
        (
            PrPage::Activity,
            "Activity",
            "page-activity",
            s.pulls.overview.as_ref().map(|o| o.iterations.len()),
        ),
    ];
    let mut out = row()
        .key("pr-page")
        .role("tablist")
        .h(30.0)
        .gap(PAGE_TAB_GAP)
        .items_end();
    for (page, name, key, count) in pages {
        let on = s.pulls.page == page;
        let count = count.filter(|n| *n > 0);
        out = out.child(
            page_tab(k, key, name, count, on)
                .on_press(move |s: &mut App, _: &mut Tx| s.show_page(page)),
        );
    }
    out
}

pub fn view(s: &App, k: &Kit, window: f32, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let page = col()
        .key("review")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .on_layout(|s: &mut App, rect| s.window = rect[2] + s.rail_w());
    let Some(pr) = &s.open_pr else {
        return page.child(empty(k, "No pull request open", "Open one from the inbox."));
    };
    let files = s.pulls.page == PrPage::Files;
    let pages = page_tabs(s, k);
    let split = s.diff.mode() == DiffMode::Split;
    let modes = segmented(
        k,
        "diff-mode",
        &[("Unified", "mode-unified"), ("Split", "mode-split")],
        usize::from(split),
        Some(if window < 1280.0 { 148.0 } else { 232.0 }),
        |s: &mut App, i, _: &mut Tx| s.set_split(i == 1),
    );
    let narrow = window < 1360.0;
    let conflicts = pr.status == PrStatus::Active
        && match s.pulls.overview.as_ref() {
            Some(o) if !o.merge.is_empty() => o.merge == "conflicts",
            Some(o) => o.pr.conflicts || pr.conflicts,
            None => pr.conflicts,
        };
    let conflict_files = s
        .pulls
        .overview
        .as_ref()
        .map_or(0, |o| o.conflicts.total.max(o.conflicts.files.len() as u32));
    let conflict_words = match conflict_files {
        0 => "Merge conflicts".to_owned(),
        1 => "Merge conflicts \u{00B7} 1 file".to_owned(),
        n => format!("Merge conflicts \u{00B7} {n} files"),
    };
    let creator = s
        .pulls
        .overview
        .as_ref()
        .map(|o| o.creator.name.clone())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| pr.author.clone());
    let phase = s.pulls.overview.as_ref().map_or_else(
        || PrPhase::of(pr.status, pr.draft, pr.auto_complete),
        |o| PrPhase::of(o.status, o.pr.draft, o.auto_complete.is_some()),
    );
    let meta = row()
        .w_full()
        .min_w(0.0)
        .gap(space::MD)
        .items_center()
        .child(pr_badge(k, phase).key("pr-badge"))
        .child(avatar_at(s, k, &creator, 18.0))
        .child(
            words(
                format!("{creator} \u{00B7} {} / {}", pr.org, pr.repo),
                body_small_style(),
                t.second,
            )
            .key("pr-meta")
            .w(0.0)
            .grow(1.0)
            .min_w(0.0)
            .truncate(),
        );
    // Saira 125% carries the PR route tag and title; the title stays mixed case and one line.
    let compact_title = window < 1300.0;
    let route_style = if compact_title {
        pr_route_narrow_style()
    } else {
        pr_route_style()
    };
    let title_style = if compact_title {
        pr_title_narrow_style()
    } else {
        pr_title_style()
    };
    let heading = row()
        .w_full()
        .min_w(0.0)
        .gap(space::LG)
        .items_baseline()
        .child(
            words(format!("#{}", pr.id), route_style, t.marker)
                .key("pr-route")
                .shrink_by(0.0),
        )
        .child(
            words(pr.title.clone(), title_style, t.ink)
                .key("pr-title")
                .w(0.0)
                .grow(1.0)
                .min_w(0.0)
                .truncate()
                .help(pr.title.clone()),
        );
    let mut title = col()
        .w(0.0)
        .grow(1.0)
        .min_w(0.0)
        .gap(space::XXS)
        .child(heading)
        .child(meta)
        .child(
            words(
                format!("{} \u{2190} {}", pr.target_branch, pr.source_branch),
                data_style(),
                t.second,
            )
            .key("pr-branches")
            .wrap_anywhere(),
        );
    if conflicts {
        title = title.child(
            row()
                .key("pr-conflicts")
                .gap(space::SM)
                .items_center()
                .child(icon(&crate::icons::WARNING, 13.0).color(t.danger))
                .child(words(conflict_words, body_style(), t.danger)),
        );
    }
    let back = (!s.from_home).then(|| {
        icon_pill(k, &crate::icons::BACK, "Inbox", "One step back (Esc)")
            .key("back")
            .on_press(|s: &mut App, tx: &mut Tx| s.go_back(tx))
    });
    let show_files = (files && s.widths.hides(Pane::Files, window))
        .then(|| panes::show(k, Pane::Files, format!("{} files", s.diff.files().len())));
    let mode_switch = files.then_some(modes);
    let vote = vote_menu(s, k, 280.0, layer);
    let first = row()
        .w_full()
        .min_w(0.0)
        .gap(space::LG)
        .items_start()
        .children(back.map(|b| row().pt(space::SM).child(b)))
        .child(title);
    // The tab underline sits flush with the header rule; the pills beside it keep 4px of air
    // above that rule so Vote and Unified/Split never read as touching the hairline.
    let controls = row()
        .gap(space::MD)
        .items_center()
        .pb(space::XS)
        .children(show_files)
        .children(mode_switch)
        .child(vote);
    let mut second = row()
        .w_full()
        .min_h(30.0)
        .flex_wrap()
        .gap(space::MD)
        .items_end()
        .child(pages);
    second = second.child(row().grow(1.0)).child(controls);
    let head = col()
        .key("review-head")
        .w_full()
        .gap(space::XS)
        .px(space::XL)
        .pt(space::DENSE)
        .pb(0.0)
        .child(first)
        .child(second);
    let body = match s.pulls.page {
        PrPage::Overview => pull::overview(s, k, layer),
        PrPage::Activity => pull::activity(s, k, layer),
        PrPage::Files if s.pr_loading => {
            empty(k, "Reading the changes", "Large pull requests take longer.")
        }
        PrPage::Files if s.pr_error.is_some() => {
            let error = s.pr_error.as_deref().unwrap_or_default();
            col()
                .w_full()
                .grow(1.0)
                .items_center()
                .justify_center()
                .gap(space::MD)
                .child(words("The changes did not load", item_title_style(), t.ink))
                .child(words(error.to_owned(), body_style(), t.danger).wrap())
                .child(
                    pill(k, "Try again", Look::Outline)
                        .on_press(|s: &mut App| s.retry_pr())
                        .build(k)
                        .key("pr-retry"),
                )
        }
        PrPage::Files => {
            let span = window - s.rail_w();
            let notes = s
                .detail
                .iter()
                .flat_map(|d| &d.errors)
                .enumerate()
                .map(|(i, error)| {
                    words(error.clone(), body_style(), t.danger)
                        .key(format!("pr-error-{i}"))
                        .wrap()
                });
            let split = panes::split(
                s,
                k,
                Pane::Files,
                window,
                span,
                diff(s, k),
                tree(s, k, panes::shown(s, Pane::Files, window, span)),
            );
            col()
                .key("files-view")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .children(notes)
                .child(split)
        }
    };
    let body = match compare_bar(s, k, layer).filter(|_| files) {
        Some(bar) => col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .child(bar)
            .child(rule(k))
            .child(body),
        None => body,
    };
    let count = s.drafts.len();
    let summary = format!(
        "{count} draft {} \u{00B7} {}",
        if count == 1 { "comment" } else { "comments" },
        vote_label(s.vote)
    );
    let mut foot = row()
        .key("draft-bar")
        .w_full()
        .h(48.0)
        .px(if narrow { space::LG } else { space::XL })
        .gap(if narrow { space::MD } else { space::LG })
        .items_center()
        .fill(t.panel)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.hairline)
        .child(
            col().w(0.0).grow(1.0).min_w(0.0).child(
                words(summary, body_style(), t.ink)
                    .key("draft-summary")
                    .truncate(),
            ),
        );
    if !s.since.is_empty() {
        let count = s.since.len();
        let full = format!(
            "Changed since your review: {count} {}",
            if count == 1 { "file" } else { "files" }
        );
        foot = foot.child(
            chip(
                k,
                if narrow {
                    format!("{count} changed")
                } else {
                    full.clone()
                },
            )
            .key("since")
            .help(full),
        );
    }
    foot = foot.child(crate::account_button_limit(
        s,
        k,
        if narrow { 150.0 } else { 300.0 },
    ));
    let next = s
        .near_pr(true)
        .filter(|_| s.submitted.is_some() && s.submitted == s.open_key());
    if next.is_none() && window >= 1300.0 {
        foot = foot.child(
            words(
                "V read, ] file, T thread, N next, ? keys",
                body_style(),
                t.second,
            )
            .key("review-hint"),
        );
    }
    if !s.since.is_empty() {
        foot = foot.child(quiet(k, "show-all", "Show all files", "", |s, _| {
            s.show_every_file()
        }));
    }
    if let Some(index) = next {
        let title: String = s.prs[index].title.chars().take(36).collect();
        foot = foot.child(
            crate::parts::pill_exact(k, &format!("Next: {title}"), Look::Outline)
                .help("Open the next pull request of the list (N)")
                .on_press(|s: &mut App, tx: &mut Tx| s.step_pr(true, tx))
                .build(k)
                .key("next-pr"),
        );
    }
    let foot = if s.can_write() {
        foot
    } else {
        foot.child(words("This window cannot write.", body_style(), t.second))
    };
    let submit = if narrow {
        "Submit review".to_owned()
    } else {
        format!("Submit review  {}", send_key())
    };
    let can_submit = s.can_write() && s.has_review();
    let foot = foot.child(
        primary_or_outline(k, &submit, can_submit)
            .help(format!("Submit your review ({})", send_key()))
            .disabled(!can_submit)
            .on_press(|s: &mut App| s.open_submit())
            .build(k)
            .key("submit-review"),
    );
    page.child(head).child(rule(k)).child(body).child(foot)
}

pub fn submit_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let t = tone(k.dark);
    let (Some(submit), Some(pr)) = (&s.submit, &s.open_pr) else {
        return;
    };
    let mut body = col()
        .key("submit-body")
        .w_full()
        .px(space::XXL)
        .pb(space::XXL)
        .gap(space::LG)
        .child(who(s, k, &[(pr.org.clone(), pr.project.clone())], true))
        .child(
            words(
                format!("{} / {} {} \u{00B7} {}", pr.org, pr.repo, pr.id, pr.title),
                body_style(),
                t.second,
            )
            .wrap(),
        )
        .children(snag(s, k));
    if let Submit::Behind { seen, latest } = submit {
        body = body.child(words(format!("Nothing was sent. The author pushed after you read the changes: you read push {seen}, and push {latest} is there now. Your draft is safe."), body_style(), t.danger).key("new-push").wrap());
    }
    if let Submit::NewPush(files) = submit {
        body = body.child(words("Nothing was sent. The author pushed new changes while you reviewed. Your draft is safe.", body_style(), t.danger).key("new-push").wrap()).child(label("Changed since your review", t.second));
        for &file in files {
            let path = s.diff.files().get(file).map_or("", |f| f.path()).to_owned();
            body = body.child(
                words(path, data_style(), t.ink)
                    .key(format!("pushed-{file}"))
                    .truncate(),
            );
        }
    }
    let row_of = |name: El, value: String, quiet: bool| {
        row()
            .w_full()
            .py(space::SM)
            .gap(space::LG)
            .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
            .child(row().w(176.0).child(name))
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .child(words(value, body_style(), if quiet { t.second } else { t.ink }).wrap()),
            )
    };
    let old = vote_label(s.old_vote());
    let same = s.vote == s.old_vote();
    let vote = if same {
        format!("{old}, no change")
    } else {
        format!("{old} to {}", vote_label(s.vote))
    };
    let mut rows = col()
        .w_full()
        .child(row_of(label("Vote", t.second), vote, same));
    for draft in &s.drafts {
        let kind = if matches!(draft.target, Target::Reply(_)) {
            "Reply "
        } else {
            ""
        };
        let place = draft.line.map_or_else(
            || "Whole PR".to_owned(),
            |line| format!("{kind}{}:{line}", file_name(&draft.path)),
        );
        rows = rows.child(row_of(
            words(place, data_style(), t.second).truncate(),
            draft.body.clone(),
            false,
        ));
    }
    let blocked = *submit != Submit::Confirm;
    let expired = s.submit_expired();
    if expired {
        rows = rows.child(
            col().pt(space::MD).child(
                words(
                    "This review is older than 15 minutes. Check it again before you send it.",
                    body_style(),
                    t.danger,
                )
                .key("submit-old")
                .wrap(),
            ),
        );
    }
    let body = body.child(rows);
    let mut foot = row()
        .w_full()
        .gap(space::MD)
        .items_center()
        .child(mark(s, k))
        .child(row().grow(1.0))
        .child(
            quiet_if(
                k,
                "submit-cancel",
                if blocked { "Keep draft" } else { "Cancel" },
                "",
                !s.is_sending(),
                |s, _| s.close_submit(),
            )
            .autofocus(),
        );
    if s.is_behind().is_some() {
        foot = foot.child(
            pill(k, "Read the new changes", Look::Primary)
                .on_press(|s: &mut App| s.read_new_push())
                .build(k)
                .key("submit-read"),
        );
    } else if matches!(submit, Submit::NewPush(_)) {
        foot = foot.child(
            pill(k, "Show the changed files", Look::Primary)
                .on_press(|s: &mut App, tx: &mut Tx| s.show_changed(tx))
                .build(k)
                .key("show-pushed"),
        );
    } else if expired {
        foot = foot.child(
            pill(k, "Check again", Look::Primary)
                .on_press(|s: &mut App| s.renew_submit())
                .build(k)
                .key("submit-renew"),
        );
    } else if !blocked {
        let ready = s.may_send(&pr.org, &pr.project, true);
        foot = foot.child(never_enter(
            primary_or_outline(k, &format!("{}  {}", s.submit_name(), send_key()), ready)
                .disabled(!ready)
                .on_press(|s: &mut App| s.confirm_submit())
                .build(k)
                .key("submit-confirm"),
        ));
    }
    Dialog::new("submit", if blocked { "NEW PUSH" } else { "SUBMIT REVIEW" })
        .open(true)
        .width(640.0)
        .fit()
        .body_scrollable(true)
        .child(body)
        .footer(foot)
        .on_close(|s: &mut App| s.close_submit())
        .build(k, layer);
}
