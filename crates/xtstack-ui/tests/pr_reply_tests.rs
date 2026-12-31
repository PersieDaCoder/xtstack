mod support;

use support::Page;
use xtstack_ui::app::Target;

fn inside(outer: [f32; 4], inner: [f32; 4]) -> bool {
    inner[0] >= outer[0] - 0.5
        && inner[1] >= outer[1] - 0.5
        && inner[0] + inner[2] <= outer[0] + outer[2] + 0.5
        && inner[1] + inner[3] <= outer[1] + outer[3] + 0.5
}

fn reach(page: &mut Page, key: &str) {
    page.rt.update(|_, tx| tx.scroll_into_view(key.to_owned()));
    page.settle();
    page.click(key);
}

#[test]
fn replies_nest_under_the_root_with_their_own_header_and_rule() {
    let page = Page::scene("pr-overview", true);
    assert!(page.has("pr-comments") && page.has("pr-comments-head") && page.has("pr-comments-count"));
    let card = page.get("thread-1-card").expect("thread 1 has no card");
    let root = page.get("thread-1-root").expect("thread 1 has no root comment");
    let group = page.get("thread-1-replies").expect("thread 1 replies are not grouped");
    let head = page.get("thread-1-replies-head").expect("thread 1 has no replies header");
    let reply = page.get("thread-1-reply-1").expect("thread 1 reply is missing");

    // Structure: root and replies sit in the thread card; the reply sits inside the replies group.
    assert!(root.path.starts_with(&card.path) && group.path.starts_with(&card.path), "root or replies escaped the thread card");
    assert!(reply.path.starts_with(&group.path), "reply is not nested in the replies group: {} vs {}", reply.path, group.path);
    assert!(head.path.starts_with(&group.path), "replies header is not part of the replies group");
    assert!(inside(card.rect, group.rect), "replies group {:?} escapes thread card {:?}", group.rect, card.rect);
    assert!(inside(group.rect, reply.rect), "reply {:?} escapes replies group {:?}", reply.rect, group.rect);
    assert!(reply.rect[0] >= root.rect[0] + 8.0, "reply is not indented under the root: reply {:?}, root {:?}", reply.rect, root.rect);
    assert!(
        group.rect[1] >= root.rect[1] + root.rect[3] - 0.5,
        "replies group starts above the root body: group {:?}, root {:?}",
        group.rect,
        root.rect
    );

    // Headers: the root says who started the thread, the reply says who replied; neither reads as the other.
    let root_text = page.under("thread-1-root");
    let reply_text = page.under("thread-1-reply-1");
    let group_text = page.under("thread-1-replies");
    assert!(root_text.contains("Sam Sample") && root_text.contains("opened this thread"), "{root_text}");
    assert!(root_text.contains("Can this limit come from the shared settings?"), "{root_text}");
    assert!(!root_text.contains("replied") && !root_text.contains("Kim Example"), "root picked up reply content: {root_text}");
    assert!(reply_text.contains("Kim Example") && reply_text.contains("replied"), "{reply_text}");
    assert!(reply_text.contains("Yes, I will move it."), "{reply_text}");
    assert!(!reply_text.contains("opened this thread") && !reply_text.contains("Sam Sample"), "reply picked up root content: {reply_text}");
    assert!(group_text.to_lowercase().contains("1 reply"), "replies header is missing from the nested group: {group_text}");

    // The card and the replies group are visibly delimited: tinted panel with a hairline, and a
    // tinted reply block with its own hairline, both with the radii of the design tokens.
    assert!(
        card.fill.a > 0.0 && card.border_color.is_some_and(|c| c.a > 0.0),
        "thread card is not delimited: fill {:?} border {:?}",
        card.fill,
        card.border_color
    );
    assert_eq!(card.radius, 12.0);
    assert!(group.fill.a > 0.0, "replies group has no tint: {:?}", group.fill);
    assert!(group.border_color.is_some_and(|c| c.a > 0.0), "replies group has no hairline: {:?}", group.border_color);
    assert_eq!(group.radius, 8.0, "a box inside a card has the row radius");
}

#[test]
fn both_authors_show_as_text_in_their_comment_headers() {
    let page = Page::scene("pr-overview", true);
    let all = page.all();
    let root = page.get("thread-1-root").expect("thread 1 has no root comment");
    let reply = page.get("thread-1-reply-1").expect("thread 1 reply is missing");
    let text_in = |parent: &str, wanted: &str| all.iter().any(|e| e.path.starts_with(parent) && e.text.as_deref() == Some(wanted));
    assert!(text_in(&root.path, "Sam Sample"), "root author name is not rendered as text");
    assert!(text_in(&reply.path, "Kim Example"), "reply author name is not rendered as text");
    let comments = page.under("pr-comments");
    assert!(comments.contains("Sam Sample") && comments.contains("Kim Example"), "{comments}");
    // The names are text in the header rows, not only avatar initials.
    let root_words = page.under("thread-1-root");
    let reply_words = page.under("thread-1-reply-1");
    assert!(root_words.lines().any(|line| line == "Sam Sample"), "{root_words}");
    assert!(reply_words.lines().any(|line| line == "Kim Example"), "{reply_words}");
}

#[test]
fn a_reply_by_the_same_author_still_reads_as_a_reply() {
    // The live PR that raised this: the root and its reply were both written by the same person.
    let mut page = Page::scene("pr-overview", true);
    page.rt.update(|s, _| {
        if let Some(thread) = s.threads.iter_mut().find(|t| t.id == 1) {
            thread.comments[0].author = "Veronica Thomas".into();
            thread.comments[1].author = "Veronica Thomas".into();
            thread.comments[1].body = "Fixed in 4fc61428b: the limit now comes from the shared settings.".into();
        }
    });
    page.settle();
    let root = page.under("thread-1-root");
    let reply = page.under("thread-1-reply-1");
    assert!(root.contains("Veronica Thomas") && root.contains("opened this thread"), "{root}");
    assert!(reply.contains("Veronica Thomas") && reply.contains("replied"), "{reply}");
    assert!(reply.contains("Fixed in 4fc61428b"), "{reply}");
    assert!(!root.contains("replied") && !reply.contains("opened this thread"), "root and reply headers collided: {root} / {reply}");
    let root_rect = page.get("thread-1-root").unwrap().rect;
    let reply_rect = page.get("thread-1-reply-1").unwrap().rect;
    assert!(reply_rect[0] >= root_rect[0] + 8.0, "same-author reply is not indented: {reply_rect:?} vs {root_rect:?}");
    let group = page.get("thread-1-replies").unwrap();
    assert!(group.fill.a > 0.0 && group.border_color.is_some_and(|c| c.a > 0.0), "same-author reply lost its tinted thread rule");
    assert!(page.under("thread-1-replies").to_lowercase().contains("1 reply"));
}

#[test]
fn reply_action_and_draft_stay_nested_in_thread_one() {
    let mut page = Page::scene("review", true);
    page.click("page-overview");
    let reply = page.get("reply-1").expect("thread 1 has no Reply button");
    assert_eq!(reply.role, "button");
    assert_eq!(reply.label.as_deref(), Some("Reply"));
    assert!(reply.path.starts_with(&page.get("thread-1-card").unwrap().path), "Reply button is outside the thread card");

    // Starting a reply opens the composer inside the nested replies group, not as another comment.
    page.click("reply-1");
    assert_eq!(page.rt.state.compose.as_ref().map(|c| c.target.clone()), Some(Target::Reply(1)));
    let group = page.get("thread-1-replies").expect("reply composer has no nested replies group");
    let add = page.get("compose-add").expect("reply composer has no draft button");
    assert!(add.path.starts_with(&group.path), "composer is not nested in the replies group: {} vs {}", add.path, group.path);
    assert!(page.get("compose-cancel").unwrap().path.starts_with(&group.path));
    assert_eq!(page.get("compose-add").unwrap().label.as_deref(), Some("Add to draft"));
    assert_eq!(page.get("compose-cancel").unwrap().label.as_deref(), Some("Discard"));
    assert!(!page.has("reply-1"), "the Reply button should be replaced while the composer is open");

    page.typed("Thanks");
    reach(&mut page, "compose-add");
    assert_eq!(page.rt.state.drafts.len(), 1);
    assert_eq!(page.rt.state.drafts[0].body, "Thanks");
    assert_eq!(page.rt.state.drafts[0].target, Target::Reply(1));
    assert!(page.rt.state.compose.is_none());
    let group = page.get("thread-1-replies").expect("replies group vanished after adding the draft");
    let nested = page.under("thread-1-replies");
    assert!(nested.contains("Thanks") && nested.contains("Draft") && nested.contains("Not sent"), "{nested}");
    let edit = page.get("edit-draft-1").expect("draft reply has no Edit button");
    let remove = page.get("remove-draft-1").expect("draft reply has no Remove button");
    assert!(edit.path.starts_with(&group.path) && remove.path.starts_with(&group.path), "draft controls are outside the replies group");
    assert_eq!(edit.label.as_deref(), Some("Edit"));
    assert_eq!(remove.label.as_deref(), Some("Remove"));
    assert!(!page.under("thread-1-root").contains("Thanks"), "the reply draft leaked into the root comment");

    // Editing reopens the composer in the replies group and saving keeps the same draft.
    reach(&mut page, "edit-draft-1");
    assert_eq!(page.rt.state.compose.as_ref().and_then(|c| c.editing.as_ref()).map(|d| d.id), Some(1));
    assert!(page.get("compose-add").unwrap().path.starts_with(&page.get("thread-1-replies").unwrap().path));
    reach(&mut page, "compose-add");
    assert_eq!(page.rt.state.drafts.len(), 1);
    assert_eq!(page.rt.state.drafts[0].body, "Thanks");
    assert!(page.has("edit-draft-1") && page.has("remove-draft-1"));

    // Removing the draft restores the Reply button and leaves root and reply untouched.
    reach(&mut page, "remove-draft-1");
    assert!(page.rt.state.drafts.is_empty());
    assert!(page.under("thread-1-root").contains("opened this thread"));
    assert!(page.under("thread-1-reply-1").contains("replied"));
    assert!(page.has("reply-1"));
}

#[test]
fn an_existing_reply_draft_is_nested_under_the_root_and_keeps_its_keys() {
    let mut page = Page::scene("review-draft", true);
    page.click("page-overview");
    let group = page.get("thread-1-replies").expect("thread 1 replies group missing");
    let draft = page.get("reply-2").expect("reply draft is no longer keyed reply-{draft id}");
    assert!(
        draft.path.starts_with(&group.path),
        "reply draft is not nested in the thread's replies group: {} vs {}",
        draft.path,
        group.path
    );
    let text = page.under("reply-2");
    assert!(text.contains("Draft") && text.contains("Not sent") && text.contains("thanks, that works for me"), "{text}");
    assert!(page.under("thread-1-root").contains("opened this thread"));
    assert!(!page.under("thread-1-root").contains("thanks, that works for me"), "reply draft leaked into the root comment");
    let edit = page.get("edit-draft-2").expect("missing edit-draft-2");
    let remove = page.get("remove-draft-2").expect("missing remove-draft-2");
    assert!(
        edit.path.starts_with(&group.path) && remove.path.starts_with(&group.path),
        "existing draft controls are outside the replies group"
    );

    // The Reply button keeps its own key and still opens a composer beside the existing draft.
    let reply = page.get("reply-1").expect("reply-1 is no longer the Reply button");
    assert_eq!(reply.role, "button");
    assert_eq!(reply.label.as_deref(), Some("Reply"));
    assert_eq!(page.get("overview-comment").unwrap().label.as_deref(), Some("Comment on pull request"));
    assert_eq!(page.get("thread-quick-1").unwrap().label.as_deref(), Some("Resolve"));
    assert_eq!(page.get("thread-status-1").unwrap().label.as_deref(), Some("Status"));
    page.rt.update(|_, tx| tx.scroll_into_view("reply-1".to_owned()));
    page.settle();
    page.click("reply-1");
    assert_eq!(page.rt.state.compose.as_ref().map(|c| c.target.clone()), Some(Target::Reply(1)));
    assert!(page.get("compose-add").unwrap().path.starts_with(&group.path), "new reply composer is outside the replies group");
    assert!(page.get("reply-2").is_some(), "the existing reply draft disappeared while composing");
}

#[test]
fn single_comment_threads_have_no_replies_header() {
    let mut page = Page::scene("pr-overview", true);
    for id in [2, 3, 4] {
        assert!(page.has(&format!("thread-{id}-card")), "thread {id} has no card");
        assert!(page.has(&format!("thread-{id}-root")), "thread {id} has no root comment");
        assert!(!page.has(&format!("thread-{id}-replies")), "single-comment thread {id} renders a replies group");
        assert!(!page.has(&format!("thread-{id}-replies-head")), "single-comment thread {id} renders a replies header");
        assert!(!page.has(&format!("thread-{id}-reply-1")), "single-comment thread {id} renders a reply comment");
        let text = page.under(&format!("thread-{id}"));
        assert!(text.contains("opened this thread"), "thread {id} root is not labelled: {text}");
        assert!(
            !text.contains("replied") && !text.contains("1 reply") && !text.contains("replies"),
            "single-comment thread {id} has reply-labelled content: {text}"
        );
        assert!(text.contains("Reply"), "thread {id} lost its Reply action: {text}");
    }
    // Multi-comment thread 1 is the contrast.
    assert!(page.has("thread-1-replies") && page.has("thread-1-replies-head") && page.has("thread-1-reply-1"));
    assert!(page.under("thread-1-replies-head").to_lowercase().contains("1 reply"));

    // A reply composer on a single-comment thread is nested under its root but does not invent a
    // replies header: there are still no replies to group.
    page.rt.update(|_, tx| tx.scroll_into_view("thread-4".to_owned()));
    page.settle();
    page.click("reply-4");
    let group = page.get("thread-4-replies").expect("reply composer on a single-comment thread is not nested");
    assert!(page.get("compose-add").unwrap().path.starts_with(&group.path));
    assert!(!page.has("thread-4-replies-head"), "a thread with no replies shows a replies header");
    let text = page.under("thread-4");
    assert!(!text.contains("replied") && !text.contains("1 reply") && !text.contains("replies"), "{text}");
}

#[test]
fn reply_threads_fit_the_overview_at_desktop_and_large_text() {
    for (w, h, scale) in [(1440.0, 1000.0, 100), (1280.0, 800.0, 100), (1100.0, 640.0, 110), (1100.0, 640.0, 125)] {
        let mut page = Page::scene_at("pr-overview", true, (w, h));
        page.set_scale(scale);
        assert!(page.overflows().is_empty(), "pr-overview {w}x{h} at {scale}%: {:?}", page.overflows());
        let comments = page.get("pr-comments").unwrap().rect;
        let card = page.get("thread-1-card").unwrap().rect;
        let group = page.get("thread-1-replies").unwrap().rect;
        let reply = page.get("reply-1").unwrap().rect;
        assert!(inside(comments, card), "thread card {:?} escapes comments {:?} at {w}x{h} {scale}%", card, comments);
        assert!(inside(card, group), "replies group {:?} escapes card {:?} at {w}x{h} {scale}%", group, card);
        assert!(inside(card, reply), "Reply button {:?} escapes card {:?} at {w}x{h} {scale}%", reply, card);
    }
}
