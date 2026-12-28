use xtstack_core::model::{Thread, ThreadStatus, Vote};
use rune::{El, Tx, col, row};
use rune_kit::diff::{DiffMode, DiffView};
use rune_kit::syntax::{Syntax, SyntaxTheme};
use rune_kit::{Dialog, FileNode, Kit, Menu, MenuItem, SegmentedControl, TextArea, Tree, TreeItem, TreeStyle};

use crate::app::{App, COMPOSE_KEY, Compose, DraftComment, FileMark, Pane, Submit, Target, PrPage, is_open, short_time, thread_name, vote_label};
use crate::panes;
use crate::pull;
use crate::send::{mark, snag, who};
use crate::parts::{Look, Picker, avatar_at, chevron, chip, dot, field, icon_pill, label, never_enter, note, person_avatar, picker, pill, rule, send_key, words};
use crate::theme::{self, BODY, BODY_SMALL, CODE, DATA, ITEM_TITLE, diff_look, tone};
use crate::work::empty;

const VOTES: [Vote; 5] = [Vote::Approved, Vote::ApprovedWithSuggestions, Vote::NoVote, Vote::Waiting, Vote::Rejected];

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn composer(k: &Kit, compose: &Compose) -> El {
    let t = tone(k.dark);
    let name = match &compose.target {
        Target::Lines(range) if range.start.line != range.end.line => format!("Comment on lines {} to {}", range.start.line, range.end.line),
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
        .on_input_paste(|s: &mut App, content: &rune::ClipboardContent, _: &mut Tx| s.paste_markdown(content))
        .on_key(App::on_confirm_key)
        .build(k)
        .key(COMPOSE_KEY);
    col()
        .w_full()
        .gap(8.0)
        .child(words(name, BODY_SMALL, t.second))
        .child(field(k, compose.body.focused, input))
        .child(
            row()
                .gap(8.0)
                .child(pill(k, if compose.editing.is_some() { "Save draft" } else { "Add to draft" }, Look::Primary).disabled(compose.body.text.trim().is_empty()).on_press(|s: &mut App| s.add_to_draft()).build(k).key("compose-add"))
                .child(pill(k, if compose.editing.is_some() { "Undo edit" } else { "Discard" }, Look::Outline).help("Esc keeps the text as a draft").on_press(|s: &mut App| s.cancel_compose()).build(k).key("compose-cancel")),
        )
}

fn draft_card(k: &Kit, draft: &DraftComment) -> El {
    let t = tone(k.dark);
    let id = draft.id;
    col()
        .w_full()
        .gap(4.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .items_center()
                .child(chip(k, "Draft"))
                .child(words(if draft.lost { "The line changed: check the text" } else { "Not sent" }, BODY_SMALL, if draft.lost { t.danger } else { t.second }).key("draft-place"))
                .child(row().grow(1.0))
                .child(pill(k, "Edit", Look::Outline).on_press(move |s: &mut App, tx: &mut Tx| s.edit_draft(id, tx)).build(k).key(format!("edit-draft-{id}")))
                .child(pill(k, "Remove", Look::Outline).on_press(move |s: &mut App| s.drop_draft(id)).build(k).key(format!("remove-draft-{id}"))),
        )
        .child(words(draft.body.clone(), BODY, t.ink).wrap().selectable(true))
}

const STATUSES: [ThreadStatus; 6] = [ThreadStatus::Active, ThreadStatus::Pending, ThreadStatus::Fixed, ThreadStatus::WontFix, ThreadStatus::Closed, ThreadStatus::ByDesign];

fn status_row(s: &App, k: &Kit, thread: &Thread) -> El {
    let t = tone(k.dark);
    let id = thread.id;
    let live = is_open(thread.status);
    let name = row().gap(6.0).items_center().child(dot(if live { t.active_dot } else { t.second })).child(words(thread_name(thread.status), BODY, if live { t.active } else { t.second }));
    if !s.can_write() {
        return row().w_full().child(name);
    }
    let mut out = row().w_full().gap(6.0).items_center().flex_wrap().child(name);
    if s.status_for == Some(id) {
        for status in STATUSES.into_iter().filter(|st| *st != thread.status) {
            out = out.child(pill(k, thread_name(status), Look::Outline).on_press(move |s: &mut App| s.plan_thread(id, status)).build(k).key(format!("thread-{id}-{}", thread_name(status).to_lowercase().replace([' ', '\''], "-"))));
        }
        return out;
    }
    let quick = if live { ThreadStatus::Fixed } else { ThreadStatus::Active };
    out.child(pill(k, if live { "Resolve" } else { "Reactivate" }, Look::Outline).on_press(move |s: &mut App| s.plan_thread(id, quick)).build(k).key(format!("thread-quick-{id}")))
        .child(pill(k, "Status", Look::Outline).help("Choose another status").on_press(move |s: &mut App| s.status_for = Some(id)).build(k).key(format!("thread-status-{id}")))
}

fn thread_card(s: &App, k: &Kit, thread: &Thread) -> El {
    let t = tone(k.dark);
    let id = thread.id;
    let mut card = col().w_full().gap(8.0).child(status_row(s, k, thread));
    for comment in &thread.comments {
        card = card.child(
            col()
                .w_full()
                .gap(2.0)
                .child(row().gap(8.0).items_center().child(person_avatar(s, k, &comment.author, rune::TextStyle { weight: 500.0, ..BODY }, t.ink, 24.0)).child(words(short_time(&comment.when), DATA, t.second)))
                .child(crate::text::prose(s, k, &comment.body, BODY)),
        );
    }
    for draft in s.drafts.iter().filter(|d| d.target == Target::Reply(id)) {
        card = card.child(draft_card(k, draft).key(format!("reply-{}", draft.id)));
    }
    match &s.compose {
        Some(compose) if compose.target == Target::Reply(id) => card.child(composer(k, compose)),
        _ => card.child(row().child(pill(k, "Reply", Look::Outline).on_press(move |s: &mut App, tx: &mut Tx| s.start_compose(Target::Reply(id), tx)).build(k).key(format!("reply-{id}")))),
    }
}

fn tree(s: &App, k: &Kit, width: f32) -> El {
    let t = tone(k.dark);
    let read = s.reviewed.clone();
    let new = s.since.clone();
    let mut style = TreeStyle::from_kit(k);
    style.selected = t.chosen;
    style.row_height = theme::ROW_H;
    let tree = Tree::new(|s: &App| &s.tree, |s: &mut App| &mut s.tree, |n: &FileNode<FileMark>| n.name.as_str())
        .name("Changed files")
        .row(move |n, r| {
            let item = TreeItem::file(n, r);
            match n.data {
                Some(mark) if read.contains(&mark.index) => item.label_color(t.second).trailing(words("Read", BODY_SMALL, t.second).key("read")),
                Some(mark) if new.contains(&mark.index) => item.trailing(words("NEW", BODY_SMALL, t.active).key("new")),
                Some(mark) => item.changes(mark.added as u32, mark.removed as u32),
                None => item,
            }
        })
        .on_select(|s: &mut App, id, tx| {
            let Some(index) = s.tree.get(id).and_then(|n| n.data).map(|m| m.index) else { return };
            s.diff.set_collapsed(index, false);
            s.diff.scroll_to_file(index, tx);
        })
        .style(style)
        .row_el(move |s: &App, n, _, el| {
            let new = n.data.is_some_and(|mark| s.since.contains(&mark.index) && !s.reviewed.contains(&mark.index));
            if new { el.label(format!("{} NEW", n.name)) } else { el }
        })
        .scroll_bar(true)
        .build(s, k)
        .grow(1.0)
        .min_h(0.0);
    let total = s.diff.files().len();
    col()
        .key("tree-pane")
        .h_full()
        .fill(t.panel)
        .child(
            row().w_full().h(32.0).px(12.0).gap(8.0).items_center().child(label("Files", t.second)).child(row().grow(1.0)).child(words(if width >= 264.0 { format!("{} of {total} read", s.reviewed.len()) } else { format!("{}/{total}", s.reviewed.len()) }, DATA, t.second).key("read-count")).child(
                row()
                    .key("unread-only")
                    .h(24.0)
                    .px(6.0)
                    .items_center()
                    .radius(2.0)
                    .border(1.0, if s.unread_only { t.ink } else { t.outline })
                    .hover_fill(t.ink.alpha(0.06))
                    .role("checkbox")
                    .checked(s.unread_only)
                    .label("Unread only")
                    .focusable(true)
                    .on_press(|s: &mut App| s.set_unread_only(!s.unread_only))
                    .child(words(if width >= 296.0 { "Unread only" } else { "Unread" }, BODY_SMALL, if s.unread_only { t.ink } else { t.second })),
            ).child(panes::hide(k, Pane::Files)),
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
        Target::Lines(_) => draft.line.map_or_else(|| file_name(&draft.path).to_owned(), |line| format!("{}:{line}", file_name(&draft.path))),
    }
}

fn compose_place(s: &App, compose: &Compose) -> String {
    match &compose.target {
        Target::Pr => "Whole pull request".into(),
        Target::Reply(id) => format!("Reply to thread {id}"),
        Target::Lines(range) => {
            let path = s.detail.as_ref().and_then(|d| d.files.get(range.file)).map(|f| file_name(&f.path).to_owned()).unwrap_or_else(|| "Line".into());
            format!("{path}:{}", range.end.line)
        }
    }
}

fn thread_block(s: &App, k: &Kit, thread: &Thread) -> El {
    let t = tone(k.dark);
    col()
        .key(format!("thread-{}", thread.id))
        .w_full()
        .gap(6.0)
        .py(10.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
        .child(words(thread_place(thread), DATA, t.second).truncate())
        .child(thread_card(s, k, thread))
}

pub(crate) fn comments(s: &App, k: &Kit, _layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let open = s.threads.iter().filter(|t| is_open(t.status)).count();
    let mut out = col().key("pr-comments").w_full().gap(8.0).child(
        row()
            .key("pr-comments-head")
            .w_full()
            .min_h(28.0)
            .gap(8.0)
            .items_center()
            .child(label("Comments", t.second))
            .child(words(format!("{} threads, {} open", s.threads.len(), open), DATA, t.second).key("pr-comments-count"))
            .child(row().grow(1.0))
            .children(
                s.can_write().then(|| {
                    pill(k, "Comment on pull request", Look::Outline)
                        .on_press(|s: &mut App, tx: &mut Tx| s.start_compose(Target::Pr, tx))
                        .build(k)
                        .key("overview-comment")
                }),
            ),
    );
    if let Some(compose) = s.compose.as_ref().filter(|c| !matches!(c.target, Target::Reply(_))) {
        out = out.child(
            col()
                .key("compose-pr")
                .w_full()
                .gap(6.0)
                .py(8.0)
                .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
                .child(words(compose_place(s, compose), DATA, t.second))
                .child(composer(k, compose)),
        );
    }
    for draft in s.drafts.iter().filter(|d| !matches!(d.target, Target::Reply(_))) {
        out = out.child(
            col()
                .key(format!("draft-{}", draft.id))
                .w_full()
                .gap(4.0)
                .py(8.0)
                .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
                .child(words(draft_place(draft), DATA, t.second))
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
            let mark = pill(&heads, if on { "Read" } else { "Mark read" }, Look::Outline).help(if on { "Remove the mark (Shift+V)" } else { "Mark as read and go to the next unread file (V)" }).on_press(move |s: &mut App, tx: &mut Tx| if on { s.toggle_reviewed(file) } else { s.read_on(file, tx) }).build(&heads).key("mark-read");
            row().child(mark)
        })
        .header_height(36.0)
        .focusable(true)
        .look(diff_look(k))
        .syntax_theme(syntax(k.dark))
        .code_font(CODE)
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
        .px(14.0)
        .gap(8.0)
        .items_center()
        .radius(999.0)
        .border(1.0, t.outline)
        .hover_fill(t.ink.alpha(0.08))
        .role("button")
        .label(format!("Vote: {}", vote_label(s.vote)))
        .focusable(true)
        .expanded(open)
        .on_press(|s: &mut App| s.open_menu = if s.open_menu == Some("vote") { None } else { Some("vote") })
        .max_w(most)
        .child(label(format!("Vote: {}", vote_label(s.vote)), t.ink).grow(1.0).min_w(0.0).truncate())
        .child(chevron(t.second));
    let mut menu = Menu::new("vote-menu").trigger(trigger).open(open).on_close(|s: &mut App| s.open_menu = None);
    for (i, vote) in VOTES.into_iter().enumerate() {
        menu = menu.item(MenuItem::new(vote_label(vote)).key(format!("vote{i}")).danger(vote == Vote::Rejected).checked(s.vote == vote).shortcut(format!("{}", i + 1)).access_key(char::from(b'1' + i as u8)).on_select_tx(move |s: &mut App, _: &mut Tx| s.set_vote(vote)));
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
    let name = |id: u32| iterations.iter().find(|i| i.id == id).map_or_else(|| format!("Push {id}"), |i| format!("Push {id} \u{00B7} {}", short_time(&i.when)));
    let olds: Vec<u32> = std::iter::once(0).chain(iterations.iter().map(|i| i.id).filter(|id| *id < latest)).collect();
    let caption = if detail.from == 0 { "All changes".to_owned() } else { format!("Since {}", name(detail.from).to_lowercase()) };
    let options = olds.iter().map(|&id| (if id == 0 { "All changes".to_owned() } else { format!("Since {}", name(id).to_lowercase()) }, id == detail.from)).collect();
    let choice = Picker { key: "compare", name: "Compare", caption, options, choose: |s, i| s.compare_since(i) };
    let news: Vec<u32> = iterations.iter().map(|i| i.id).filter(|id| *id > detail.from).collect();
    let until = Picker {
        key: "compare-to",
        name: "Compare to",
        caption: format!("Push {} of {latest}", detail.seen),
        options: news.iter().map(|&id| (name(id), id == detail.seen)).collect(),
        choose: |s, i| s.compare_until(i),
    };
    let mut bar = row().key("compare-bar").w_full().h(40.0).px(16.0).gap(12.0).items_center().child(label("Changes", t.second)).child(picker(s, k, choice, layer)).child(words("to", BODY, t.second)).child(picker(s, k, until, layer));
    if let Some((seen, latest)) = s.is_new_push() {
        bar = bar
            .child(words(format!("{} newer not shown.", if latest - seen == 1 { "1 push is".to_owned() } else { format!("{} pushes are", latest - seen) }), BODY, t.danger).key("behind"))
            .child(pill(k, "Show the new changes", Look::Outline).on_press(move |s: &mut App| s.compare(seen, latest)).build(k).key("show-new"));
    } else if let Some(reviewed) = s.pulls.overview.as_ref().and_then(|o| o.reviewed).filter(|r| *r < latest && *r != detail.from) {
        bar = bar.child(pill(k, "Changes since my last comment", Look::Outline).on_press(move |s: &mut App| s.compare(reviewed, latest)).build(k).key("since-mine"));
    }
    Some(bar)
}

pub fn view(s: &App, k: &Kit, window: f32, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let page = col().key("review").w_full().grow(1.0).min_h(0.0).on_layout(|s: &mut App, rect| s.window = rect[2] + s.rail_w());
    let Some(pr) = &s.open_pr else {
        return page.child(empty(k, "No pull request open", "Open one from the inbox."));
    };
    let files = s.pulls.page == PrPage::Files;
    let current = match s.pulls.page {
        PrPage::Overview => 0,
        PrPage::Files => 1,
        PrPage::Activity => 2,
    };
    let pages = SegmentedControl::new(&["Overview", "Files", "Activity"], Some(current))
        .key("pr-page")
        .segment_key(0, "page-overview")
        .segment_key(1, "page-files")
        .segment_key(2, "page-activity")
        .width(Some(if window < 1280.0 { 224.0 } else { 324.0 }))
        .on_pick(|s: &mut App, i, _: &mut Tx| s.show_page(match i { 0 => PrPage::Overview, 1 => PrPage::Files, _ => PrPage::Activity }))
        .build(k);
    let split = s.diff.mode() == DiffMode::Split;
    let modes = SegmentedControl::new(&["Unified", "Split"], Some(usize::from(split)))
        .key("diff-mode")
        .segment_key(0, "mode-unified")
        .segment_key(1, "mode-split")
        .width(Some(if window < 1280.0 { 148.0 } else { 232.0 }))
        .on_pick(|s: &mut App, i, _: &mut Tx| s.set_split(i == 1))
        .build(k);
    let narrow = window < 1360.0;
    let conflicts = pr.conflicts || s.pulls.overview.as_ref().is_some_and(|o| o.merge == "conflicts");
    let creator = s.pulls.overview.as_ref().map(|o| o.creator.name.clone()).filter(|name| !name.is_empty()).unwrap_or_else(|| pr.author.clone());
    let meta = row()
        .w_full()
        .min_w(0.0)
        .gap(6.0)
        .items_center()
        .child(avatar_at(s, k, &creator, 18.0))
        .child(words(format!("{creator} \u{00B7} {} / {} {}", pr.org, pr.repo, pr.id), DATA, t.second).truncate().key("pr-meta"));
    let mut title = col()
        .w(0.0)
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(words(pr.title.clone(), ITEM_TITLE, t.ink).key("pr-title").truncate())
        .child(meta)
        .child(words(format!("{} \u{2190} {}", pr.target_branch, pr.source_branch), DATA, t.second).key("pr-branches").wrap_anywhere());
    if conflicts {
        title = title.child(row().key("pr-conflicts").gap(6.0).items_center().child(dot(t.danger)).child(words("Merge conflicts", BODY, t.danger)));
    }
    let back = (!s.from_home).then(|| {
        icon_pill(k, &crate::icons::BACK, "Inbox", "One step back (Esc)")
            .key("back")
            .on_press(|s: &mut App, tx: &mut Tx| s.go_back(tx))
    });
    let show_files = (files && s.widths.hides(Pane::Files, window)).then(|| panes::show(k, Pane::Files, format!("{} files", s.diff.files().len())));
    let mode_switch = files.then_some(modes);
    let vote = vote_menu(s, k, 300.0, layer);
    let head = if narrow {
        let main = row()
            .w_full()
            .px(16.0)
            .pt(8.0)
            .pb(4.0)
            .gap(12.0)
            .items_center()
            .children(back)
            .child(title);
        let main = main.child(vote);
        let mut tools = row().w_full().min_h(28.0).flex_wrap().px(16.0).pt(4.0).pb(8.0).gap(8.0).items_center().child(pages);
        tools = tools.children(show_files).child(row().grow(1.0));
        tools = tools.children(mode_switch);
        col().key("review-head").w_full().child(main).child(tools)
    } else {
        let mut line = row()
            .key("review-head")
            .w_full()
            .min_h(56.0)
            .px(16.0)
            .py(8.0)
            .gap(12.0)
            .items_center()
            .children(back)
            .child(title)
            .child(pages);
        line = line.children(show_files);
        line = line.children(mode_switch).child(vote);
        line
    };
    let body = match s.pulls.page {
        PrPage::Overview => pull::overview(s, k, layer),
        PrPage::Activity => pull::activity(s, k, layer),
        PrPage::Files if s.pr_loading => empty(k, "Reading the changes", "Large pull requests take longer."),
        PrPage::Files if s.pr_error.is_some() => {
            let error = s.pr_error.as_deref().unwrap_or_default();
            col().w_full().grow(1.0).items_center().justify_center().gap(8.0).child(words("The changes did not load", ITEM_TITLE, t.ink)).child(words(error.to_owned(), BODY, t.danger).wrap()).child(pill(k, "Try again", Look::Outline).on_press(|s: &mut App| s.retry_pr()).build(k).key("pr-retry"))
        }
        PrPage::Files => {
            let span = window - s.rail_w();
            let notes = s.detail.iter().flat_map(|d| &d.errors).enumerate().map(|(i, error)| words(error.clone(), BODY, t.danger).key(format!("pr-error-{i}")).wrap());
            let split = panes::split(s, k, Pane::Files, window, span, diff(s, k), tree(s, k, panes::shown(s, Pane::Files, window, span)));
            col().key("files-view").w_full().grow(1.0).min_h(0.0).children(notes).child(split)
        }
    };
    let body = match compare_bar(s, k, layer).filter(|_| files) {
        Some(bar) => col().w_full().grow(1.0).min_h(0.0).child(bar).child(rule(k)).child(body),
        None => body,
    };
    let count = s.drafts.len();
    let summary = format!("{count} draft {} \u{00B7} {}", if count == 1 { "comment" } else { "comments" }, vote_label(s.vote));
    let mut foot = row()
        .key("draft-bar")
        .w_full()
        .h(48.0)
        .px(if narrow { 12.0 } else { 16.0 })
        .gap(if narrow { 8.0 } else { 12.0 })
        .items_center()
        .fill(t.panel)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.hairline)
        .child(col().w(0.0).grow(1.0).min_w(0.0).child(words(summary, BODY, t.ink).key("draft-summary").truncate()));
    if !s.since.is_empty() {
        let count = s.since.len();
        let full = format!("Changed since your review: {count} {}", if count == 1 { "file" } else { "files" });
        foot = foot.child(chip(k, if narrow { format!("{count} changed") } else { full.clone() }).key("since").help(full));
    }
    foot = foot.child(crate::account_button_limit(s, k, if narrow { 150.0 } else { 300.0 }));
    let next = s.near_pr(true).filter(|_| s.submitted.is_some() && s.submitted == s.open_key());
    if next.is_none() && window >= 1300.0 {
        foot = foot.child(words("V read, ] file, T thread, N next, ? keys", BODY, t.second).key("review-hint"));
    }
    if !s.since.is_empty() {
        foot = foot.child(pill(k, "Show all files", Look::Outline).on_press(|s: &mut App| s.show_every_file()).build(k).key("show-all"));
    }
    if let Some(index) = next {
        let title: String = s.prs[index].title.chars().take(36).collect();
        foot = foot.child(crate::parts::pill_exact(k, &format!("Next: {title}"), Look::Outline).help("Open the next pull request of the list (N)").on_press(|s: &mut App, tx: &mut Tx| s.step_pr(true, tx)).build(k).key("next-pr"));
    }
    let foot = if s.can_write() { foot } else { foot.child(words("This window cannot write.", BODY, t.second)) };
    let submit = if narrow { "Submit review".to_owned() } else { format!("Submit review  {}", send_key()) };
    let foot = foot.child(pill(k, &submit, Look::Primary).help(format!("Submit your review ({})", send_key())).disabled(!s.can_write() || !s.has_review()).on_press(|s: &mut App| s.open_submit()).build(k).key("submit-review"));
    page.child(head).child(rule(k)).child(body).child(foot)
}

pub fn submit_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let t = tone(k.dark);
    let (Some(submit), Some(pr)) = (&s.submit, &s.open_pr) else { return };
    let mut body = col()
        .key("submit-body")
        .w_full()
        .px(20.0)
        .pb(20.0)
        .gap(12.0)
        .child(who(s, k, &[(pr.org.clone(), pr.project.clone())], true))
        .child(words(format!("{} / {} {} \u{00B7} {}", pr.org, pr.repo, pr.id, pr.title), BODY, t.second).wrap())
        .children(snag(s, k));
    if let Submit::Behind { seen, latest } = submit {
        body = body.child(words(format!("Nothing was sent. The author pushed after you read the changes: you read push {seen}, and push {latest} is there now. Your draft is safe."), BODY, t.danger).key("new-push").wrap());
    }
    if let Submit::NewPush(files) = submit {
        body = body.child(words("Nothing was sent. The author pushed new changes while you reviewed. Your draft is safe.", BODY, t.danger).key("new-push").wrap()).child(label("Changed since your review", t.second));
        for &file in files {
            let path = s.diff.files().get(file).map_or("", |f| f.path()).to_owned();
            body = body.child(words(path, DATA, t.ink).key(format!("pushed-{file}")).truncate());
        }
    }
    let row_of = |name: String, value: String, quiet: bool| {
        row()
            .w_full()
            .py(6.0)
            .gap(12.0)
            .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
            .child(row().w(176.0).child(words(name, DATA, t.second).truncate()))
            .child(col().grow(1.0).min_w(0.0).child(words(value, BODY, if quiet { t.second } else { t.ink }).wrap()))
    };
    let old = vote_label(s.old_vote());
    let same = s.vote == s.old_vote();
    let vote = if same { format!("{old}, no change") } else { format!("{old} to {}", vote_label(s.vote)) };
    let mut rows = col().w_full().child(row_of("Vote".into(), vote, same));
    for draft in &s.drafts {
        let kind = if matches!(draft.target, Target::Reply(_)) { "Reply " } else { "" };
        let place = draft.line.map_or_else(|| "Whole PR".to_owned(), |line| format!("{kind}{}:{line}", file_name(&draft.path)));
        rows = rows.child(row_of(place, draft.body.clone(), false));
    }
    let blocked = *submit != Submit::Confirm;
    let expired = s.submit_expired();
    if expired {
        rows = rows.child(col().pt(8.0).child(words("This review is older than 15 minutes. Check it again before you send it.", BODY, t.danger).key("submit-old").wrap()));
    }
    let body = body.child(rows);
    let mut foot = row()
        .w_full()
        .gap(8.0)
        .items_center()
        .child(mark(s, k))
        .child(row().grow(1.0))
        .child(pill(k, if blocked { "Keep draft" } else { "Cancel" }, Look::Outline).disabled(s.is_sending()).on_press(|s: &mut App| s.close_submit()).build(k).key("submit-cancel").autofocus());
    if s.is_behind().is_some() {
        foot = foot.child(pill(k, "Read the new changes", Look::Primary).on_press(|s: &mut App| s.read_new_push()).build(k).key("submit-read"));
    } else if matches!(submit, Submit::NewPush(_)) {
        foot = foot.child(pill(k, "Show the changed files", Look::Primary).on_press(|s: &mut App, tx: &mut Tx| s.show_changed(tx)).build(k).key("show-pushed"));
    } else if expired {
        foot = foot.child(pill(k, "Check again", Look::Primary).on_press(|s: &mut App| s.renew_submit()).build(k).key("submit-renew"));
    } else if !blocked {
        let ready = s.may_send(&pr.org, &pr.project, true);
        foot = foot.child(never_enter(pill(k, &format!("{}  {}", s.submit_name(), send_key()), Look::Primary).disabled(!ready).on_press(|s: &mut App| s.confirm_submit()).build(k).key("submit-confirm")));
    }
    Dialog::new("submit", if blocked { "NEW PUSH" } else { "SUBMIT REVIEW" }).open(true).width(640.0).fit().body_scrollable(true).child(body).footer(foot).on_close(|s: &mut App| s.close_submit()).build(k, layer);
}
