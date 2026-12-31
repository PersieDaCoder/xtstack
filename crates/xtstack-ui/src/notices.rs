use rune::{El, Tx, col, row};
use rune_kit::{Dialog, Keybind, Kit};

use crate::app::{App, Screen};
use crate::parts::{Look, never_enter, note, pill, section_title, words};
use crate::theme::{body_long_style, body_style, space, tone};

type Line = (&'static [&'static str], &'static str);

const EVERYWHERE: &[Line] = &[
    (
        &["\u{2318}", "K"],
        "Go to: a command, a title, an ID or a URL",
    ),
    (&["\u{2318}", "1"], "Home"),
    (&["\u{2318}", "2"], "My work"),
    (&["\u{2318}", "3"], "Pull requests"),
    (&["\u{2318}", "4"], "Sprint"),
    (&["\u{2318}", "5"], "Query"),
    (&["\u{2318}", "P"], "Switch project"),
    (&["\u{2318}", "0"], "All projects"),
    (&["\u{2318}", "R"], "Sync now (also F5)"),
    (&["\u{21E7}", "\u{2318}", "C"], "Copy the link"),
    (&["\u{21E7}", "\u{2318}", "N"], "Notifications"),
    (&["?"], "Show these keys"),
];

fn here(screen: Screen) -> (&'static str, &'static [Line]) {
    match screen {
        Screen::Home => (
            "Home",
            &[
                (&["\u{2191}", "\u{2193}"], "Previous and next row"),
                (&["Tab"], "Next group"),
                (&["\u{23CE}"], "Do what the row needs"),
                (&["X"], "Hide the row until it changes"),
            ],
        ),
        Screen::Work => (
            "My work",
            &[
                (
                    &["/"],
                    "Search. Enter opens the only match, Down goes to the list",
                ),
                (&["\u{2191}", "\u{2193}"], "Previous and next row"),
                (&["\u{23CE}"], "Open the item"),
                (&["X"], "Mark the row, to change several items at once"),
                (&["\u{2318}", "\u{23CE}"], "Review changes, then update"),
            ],
        ),
        Screen::Item => (
            "Work item",
            &[
                (&["J"], "Next item of the list"),
                (&["K"], "Previous item of the list"),
                (&["Page \u{2193}"], "Scroll the text"),
                (&["\u{2318}", "["], "Back to the item you came from"),
                (&["Esc"], "One step back, then the list"),
                (&["\u{2318}", "\u{23CE}"], "Review changes, then update"),
            ],
        ),
        Screen::Sprint => (
            "Sprint",
            &[
                (&["["], "Previous sprint"),
                (&["]"], "Next sprint"),
                (&["B"], "Backlog or taskboard"),
                (&["A"], "Add a task to the story"),
                (
                    &["\u{21E7}", "\u{2190}"],
                    "Move the card to the state on the left",
                ),
                (
                    &["\u{21E7}", "\u{2192}"],
                    "Move the card to the state on the right",
                ),
                (&["\u{23CE}"], "Open the item"),
                (&["\u{2318}", "\u{23CE}"], "Review changes, then update"),
            ],
        ),
        Screen::Query => (
            "Query",
            &[
                (&["/"], "Find a saved query"),
                (
                    &["\u{2318}", "\u{23CE}"],
                    "Run the query, or review changes from the preview",
                ),
                (&["\u{23CE}"], "Open the item"),
            ],
        ),
        Screen::Accounts => (
            "Accounts",
            &[
                (
                    &["\u{2318}", "\u{23CE}"],
                    "Next step. On the last step: save",
                ),
                (&["Esc"], "One step back, then the screen you came from"),
            ],
        ),
        Screen::Inbox => (
            "Pull requests",
            &[
                (&["/"], "Search, or paste several URLs"),
                (&["\u{23CE}"], "Open the review"),
            ],
        ),
        Screen::Review => (
            "Review",
            &[
                (&["J"], "Next change"),
                (&["K"], "Previous change"),
                (&["]"], "Next file"),
                (&["["], "Previous file"),
                (&["\u{23CE}"], "Comment on the line"),
                (&["V"], "Mark the file read, go to the next unread file"),
                (&["\u{21E7}", "V"], "Remove the read mark"),
                (&["T"], "Next open thread"),
                (&["F"], "Hide or show the files"),
                (&["\u{21E7}", "T"], "Hide or show the threads"),
                (&["N"], "Next pull request of the list"),
                (&["P"], "Previous pull request of the list"),
                (
                    &["Esc"],
                    "Back to the inbox. In a comment: keep it as a draft",
                ),
                (
                    &["\u{2318}", "\u{23CE}"],
                    "Add the comment, then submit the review",
                ),
            ],
        ),
    }
}

fn shown(keys: &[&'static str]) -> Vec<&'static str> {
    let name = |key: &'static str| match key {
        "\u{2318}" => "Ctrl",
        "\u{21E7}" => "Shift",
        "\u{23CE}" => "Enter",
        key => key,
    };
    if cfg!(target_os = "macos") {
        keys.to_vec()
    } else {
        keys.iter().map(|key| name(key)).collect()
    }
}

fn table(k: &Kit, title: &'static str, lines: &[Line]) -> El {
    let t = tone(k.dark);
    let mut out = col()
        .w(0.0)
        .grow(1.0)
        .min_w(0.0)
        .gap(space::SM)
        .child(section_title(title, t.ink));
    for (keys, what) in lines {
        out = out.child(
            row()
                .w_full()
                .gap(space::LG)
                .items_center()
                .child(row().w(96.0).child(Keybind::new(&shown(keys)).build(k)))
                .child(
                    col()
                        .w(0.0)
                        .grow(1.0)
                        .min_w(0.0)
                        .child(words(*what, body_style(), t.ink).wrap()),
                ),
        );
    }
    out
}

pub fn keys_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    if !s.show_keys {
        return;
    }
    let (title, lines) = here(s.screen);
    let body = row()
        .key("keys-body")
        .w_full()
        .px(space::XXL)
        .pb(space::XXL)
        .gap(space::XXXL)
        .items_start()
        .child(table(k, title, lines))
        .child(table(k, "Everywhere", EVERYWHERE));
    let foot = row().w_full().child(row().grow(1.0)).child(
        pill(k, "Close", Look::Quiet)
            .on_press(|s: &mut App| s.show_keys = false)
            .build(k)
            .key("keys-close")
            .autofocus(),
    );
    Dialog::new("keys", "KEYS")
        .open(true)
        .width(760.0)
        .fit()
        .body_scrollable(true)
        .child(body)
        .footer(foot)
        .on_close(|s: &mut App| s.show_keys = false)
        .build(k, layer);
}

pub fn leave_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    if !s.leaving {
        return;
    }
    let t = tone(k.dark);
    let mut body = col()
        .key("leave-body")
        .w_full()
        .px(space::XXL)
        .pb(space::XXL)
        .gap(space::LG);
    for line in s.unsent() {
        body = body.child(words(line, body_long_style(), t.ink).wrap());
    }
    let body = body.child(note(k, if s.dash.keeper.is_some() { "Drafts are kept on this computer and are here when you open the app again. Pasted pictures, a new PAT and a write that is not finished are not kept." } else { "These are only in this window. They are lost when the app quits." }));
    let foot = row()
        .w_full()
        .gap(space::MD)
        .child(row().grow(1.0))
        .child(
            pill(k, "Keep working", Look::Quiet)
                .on_press(|s: &mut App| s.leaving = false)
                .build(k)
                .key("leave-cancel")
                .autofocus(),
        )
        .child(never_enter(
            pill(
                k,
                if s.dash.keeper.is_some() {
                    "Quit"
                } else {
                    "Quit and lose them"
                },
                Look::Danger,
            )
            .on_press(|_: &mut App, tx: &mut Tx| tx.quit())
            .build(k)
            .key("leave-confirm"),
        ));
    Dialog::new("leave", "UNSENT CHANGES")
        .open(true)
        .width(520.0)
        .fit()
        .body_scrollable(true)
        .child(body)
        .footer(foot)
        .on_close(|s: &mut App| s.leaving = false)
        .build(k, layer);
}

pub fn notice(s: &App, k: &Kit) -> Option<El> {
    let t = tone(k.dark);
    s.notice.as_ref().map(|notice| {
        row()
            .key("notice")
            .pin(None, None, Some(16.0), Some(84.0))
            .max_w(560.0)
            .min_h(36.0)
            .pl(space::XL)
            .pr(space::SM)
            .py(space::SM)
            .gap(space::LG)
            .items_center()
            .radius(0.0)
            .fill(t.panel)
            .border(1.0, t.hairline)
            .role("status")
            .child(
                col()
                    .min_w(0.0)
                    .shrink()
                    .child(words(notice.clone(), body_style(), t.ink).wrap()),
            )
            .children(s.notice_act().map(|act| {
                pill(k, &act.name(), Look::Quiet)
                    .on_press(|s: &mut App, tx: &mut Tx| s.run_act(tx))
                    .build(k)
                    .key("notice-act")
            }))
            .child(
                row()
                    .key("notice-close")
                    .size(24.0, 24.0)
                    .items_center()
                    .justify_center()
                    .radius(0.0)
                    .hover_fill(t.ink.alpha(0.08))
                    .role("button")
                    .label("Close the message")
                    .focusable(true)
                    .on_press(|s: &mut App| s.notice = None)
                    .child(words("\u{00D7}", body_long_style(), t.second)),
            )
    })
}
