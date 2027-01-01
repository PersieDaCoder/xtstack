use rune::{El, Tx, col, row};
use xtstack_core::model::{Comment, Thread, ThreadStatus};
use xtstack_kit::base::Kit;
use xtstack_kit::form_controls::text_area;

use crate::app::{App, short_time};
use crate::pull_requests::pr_files_view::file_name;
use crate::pull_requests::pr_filter_state::is_open;
use crate::pull_requests::pr_page_state::thread_name;
use crate::pull_requests::pr_review_state::{COMPOSE_KEY, Compose, DraftComment, Target};
use crate::work_items::item_comments_view::comment_hint;
use xtstack_kit::buttons::{primary_or_outline, quiet};
use xtstack_kit::controls::{Look, card, chip, dot, field, label, note, person_avatar, pill, section_title, words};
use xtstack_kit::theme::{corner, space, tone};
use xtstack_kit::type_styles::{body_long_style, body_semibold_style, body_small_style, body_style, data_style};

fn composer(s: &App, k: &Kit, compose: &Compose) -> El {
    let t = tone(k.dark);
    let name = match &compose.target {
        Target::Lines(range) if range.start.line != range.end.line => {
            format!("Comment on lines {} to {}", range.start.line, range.end.line)
        }
        Target::Lines(range) => format!("Comment on line {}", range.end.line),
        Target::Reply(_) => "Reply".into(),
        Target::Pr => "Comment on the pull request".into(),
    };
    let input = text_area(&compose.body, name.clone(), s.open_pr.as_ref().map_or("Write a comment.", |pr| comment_hint(&pr.org)), (2, 8))
        .return_inserts_newline(true)
        .on_edit_opt(|s: &mut App| s.compose.as_mut().map(|c| &mut c.body))
        .on_input_paste(|s: &mut App, content: &rune::ClipboardContent, _: &mut Tx| s.paste_markdown(content))
        .on_key(App::on_confirm_key)
        .build(k)
        .key(COMPOSE_KEY);
    col().w_full().gap(space::MD).child(words(name, body_small_style(), t.second)).child(field(k, compose.body.focused, input)).child(
        row()
            .gap(space::MD)
            .child(
                primary_or_outline(
                    k,
                    if compose.editing.is_some() { "Save draft" } else { "Add to draft" },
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
                if compose.editing.is_some() { "Undo edit" } else { "Discard" },
                "Esc keeps the text as a draft",
                |s: &mut App, _| s.cancel_compose(),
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
                        if draft.lost { "The line changed: check the text" } else { "Not sent" },
                        if draft.lost { body_small_style() } else { data_style() },
                        if draft.lost { t.danger } else { t.second },
                    )
                    .key("draft-place"),
                )
                .child(row().grow(1.0))
                .child(quiet(k, format!("edit-draft-{id}"), "Edit", "", move |s: &mut App, tx| s.edit_draft(id, tx)))
                .child(quiet(k, format!("remove-draft-{id}"), "Remove", "", move |s: &mut App, _| s.drop_draft(id))),
        )
        .child(words(draft.body.clone(), body_long_style(), t.ink).wrap().selectable(true))
}

const STATUSES: [ThreadStatus; 6] =
    [ThreadStatus::Active, ThreadStatus::Pending, ThreadStatus::Fixed, ThreadStatus::WontFix, ThreadStatus::Closed, ThreadStatus::ByDesign];

fn status_row(s: &App, k: &Kit, thread: &Thread) -> El {
    let t = tone(k.dark);
    let id = thread.id;
    let live = is_open(thread.status);
    let name = row().gap(space::SM).items_center().child(dot(if live { t.active_dot } else { t.second })).child(words(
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
                    .key(format!("thread-{id}-{}", thread_name(status).to_lowercase().replace([' ', '\''], "-"))),
            );
        }
        return out;
    }
    let quick = if live { ThreadStatus::Fixed } else { ThreadStatus::Active };
    out.child(
        pill(k, if live { "Resolve" } else { "Reactivate" }, Look::Outline)
            .on_press(move |s: &mut App| s.plan_thread(id, quick))
            .build(k)
            .key(format!("thread-quick-{id}")),
    )
    .child(quiet(k, format!("thread-status-{id}"), "Status", "Choose another status", move |s: &mut App, _| s.status_for = Some(id)))
}

fn comment_head(s: &App, k: &Kit, author: &str, verb: &str, when: &str) -> El {
    let t = tone(k.dark);
    row()
        .w_full()
        .min_w(0.0)
        .gap(space::MD)
        .items_center()
        .child(person_avatar(s, k, author, body_semibold_style(), t.ink, 24.0))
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
        .child(comment_head(s, k, &comment.author, "opened this thread", &comment.when))
        .child(crate::widgets::prose_editor::prose(s, k, &comment.body, body_long_style()))
}

fn reply_comment(s: &App, k: &Kit, thread_id: u32, index: usize, comment: &Comment) -> El {
    col()
        .key(format!("thread-{thread_id}-reply-{index}"))
        .w_full()
        .min_w(0.0)
        .gap(space::XS)
        .child(comment_head(s, k, &comment.author, "replied", &comment.when))
        .child(crate::widgets::prose_editor::prose(s, k, &comment.body, body_long_style()))
}

/// The replies of one thread, in a tinted block with a hairline border so a reply never reads as
/// another top-level comment. The block only appears when the thread has replies, a reply draft or
/// a reply composer. The count header shows only when there are replies.
fn replies(s: &App, k: &Kit, thread: &Thread) -> Option<El> {
    let t = tone(k.dark);
    let id = thread.id;
    let count = thread.comments.len().saturating_sub(1);
    let drafts: Vec<&DraftComment> = s.drafts.iter().filter(|d| d.target == Target::Reply(id)).collect();
    let composing = s.compose.as_ref().is_some_and(|c| c.target == Target::Reply(id));
    if count == 0 && drafts.is_empty() && !composing {
        return None;
    }
    let mut group = col()
        .key(format!("thread-{id}-replies"))
        .w_full()
        .min_w(0.0)
        .gap(space::MD)
        .px(space::LG)
        .py(space::MD)
        .radius(corner::ROW)
        .clip_rounded(corner::ROW)
        .fill(t.ink.alpha(0.035))
        .border(1.0, t.hairline);
    if count > 0 {
        let name = if count == 1 { "1 reply".to_owned() } else { format!("{count} replies") };
        group =
            group.child(row().key(format!("thread-{id}-replies-head")).w_full().gap(space::SM).items_center().child(label(name, t.second)));
    }
    for (index, comment) in thread.comments.iter().enumerate().skip(1) {
        group = group.child(reply_comment(s, k, id, index, comment));
    }
    for draft in drafts {
        group = group.child(draft_card(k, draft).key(format!("reply-{}", draft.id)));
    }
    if let Some(compose) = s.compose.as_ref().filter(|c| c.target == Target::Reply(id)) {
        group = group.child(composer(s, k, compose));
    }
    Some(group)
}

fn thread_card(s: &App, k: &Kit, thread: &Thread) -> El {
    let t = tone(k.dark);
    let id = thread.id;
    let composing = s.compose.as_ref().is_some_and(|c| c.target == Target::Reply(id));
    let mut card = col()
        .key(format!("thread-{id}-card"))
        .w_full()
        .min_w(0.0)
        .gap(space::SM)
        .px(space::LG)
        .py(space::MD)
        .radius(corner::CARD)
        .fill(t.panel)
        .border(1.0, t.hairline)
        .child(
            row()
                .w_full()
                .min_w(0.0)
                .gap(space::MD)
                .items_center()
                .flex_wrap()
                .child(words(thread_place(thread), data_style(), t.second).truncate().key(format!("thread-{id}-place")))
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
        card = card.child(
            row()
                .w_full()
                .child(quiet(k, format!("reply-{id}"), "Reply", "", move |s: &mut App, tx| s.start_compose(Target::Reply(id), tx))),
        );
    }
    card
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
        Target::Lines(_) => {
            draft.line.map_or_else(|| file_name(&draft.path).to_owned(), |line| format!("{}:{line}", file_name(&draft.path)))
        }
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
    col().key(format!("thread-{}", thread.id)).w_full().min_w(0.0).pt(0.0).pb(0.0).child(thread_card(s, k, thread))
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
            .child(words(format!("{} threads, {} open", s.threads.len(), open), data_style(), t.second).key("pr-comments-count"))
            .child(row().grow(1.0))
            .children(s.can_write().then(|| {
                pill(k, "Comment on pull request", Look::Outline)
                    .on_press(|s: &mut App, tx: &mut Tx| s.start_compose(Target::Pr, tx))
                    .build(k)
                    .key("overview-comment")
            })),
    );
    if let Some(compose) = s.compose.as_ref().filter(|c| !matches!(c.target, Target::Reply(_))) {
        out = out.child(
            card(k)
                .key("compose-pr")
                .gap(space::SM)
                .px(space::LG)
                .py(space::MD)
                .child(words(compose_place(s, compose), data_style(), t.second))
                .child(composer(s, k, compose)),
        );
    }
    for draft in s.drafts.iter().filter(|d| !matches!(d.target, Target::Reply(_))) {
        out = out.child(
            card(k)
                .key(format!("draft-{}", draft.id))
                .gap(space::XS)
                .px(space::LG)
                .py(space::MD)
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
