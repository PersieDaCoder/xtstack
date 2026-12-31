use rune::{El, Tx, col, row};
use rune_kit::{Dialog, Kit, Menu, MenuItem};
use xtstack_core::model::Vote;

use crate::app::{App, vote_label};
use crate::pull_requests::pr_files_view::file_name;
use crate::pull_requests::pr_review_state::{Submit, Target};
use crate::shell::urls::repo_name;
use crate::shell::write_plan_view::{mark, snag, who};
use crate::widgets::buttons::{primary_or_outline, quiet_if};
use crate::widgets::controls::{Look, boxed, callout, chevron, label, never_enter, pill, send_key, words};
use crate::widgets::theme::{Role, space, tone};
use crate::widgets::type_styles::{body_style, data_style};

const VOTES: [Vote; 5] = [Vote::Approved, Vote::ApprovedWithSuggestions, Vote::NoVote, Vote::Waiting, Vote::Rejected];

pub(crate) fn vote_menu(s: &App, k: &Kit, most: f32, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let open = s.open_menu == Some("vote");
    let trigger = boxed(k, open, row())
        .key("vote")
        .h(30.0)
        .px(space::MD)
        .gap(space::MD)
        .items_center()
        .hover_fill(t.ink.alpha(0.08))
        .role("button")
        .label(format!("Vote: {}", vote_label(s.vote)))
        .focusable(true)
        .expanded(open)
        .on_press(|s: &mut App| s.open_menu = if s.open_menu == Some("vote") { None } else { Some("vote") })
        .max_w(most)
        .child(label(format!("Vote: {}", vote_label(s.vote)), t.ink).grow(1.0).min_w(0.0).truncate())
        .child(chevron(t.second));
    let mut menu = Menu::new("vote-menu").trigger(trigger).open(open).keybind_shortcuts(true).on_close(|s: &mut App| s.open_menu = None);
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
        .child(words(format!("{} {} \u{00B7} {}", repo_name(&pr.org, &pr.repo), pr.id, pr.title), body_style(), t.second).wrap())
        .children(snag(s, k));
    if let Submit::Behind { seen, latest } = submit {
        let text = format!(
            "Nothing was sent. The author pushed after you read the changes: you read push {seen}, and push {latest} is there now. Your draft is safe."
        );
        body = body.child(callout(k, Role::Red).child(words(text, body_style(), t.danger).key("new-push").wrap()));
    }
    if let Submit::NewPush(files) = submit {
        body = body
            .child(
                callout(k, Role::Red).child(
                    words(
                        "Nothing was sent. The author pushed new changes while you reviewed. Your draft is safe.",
                        body_style(),
                        t.danger,
                    )
                    .key("new-push")
                    .wrap(),
                ),
            )
            .child(label("Changed since your review", t.second));
        for &file in files {
            let path = s.diff.files().get(file).map_or("", |f| f.path()).to_owned();
            body = body.child(words(path, data_style(), t.ink).key(format!("pushed-{file}")).truncate());
        }
    }
    let row_of = |name: El, value: String, quiet: bool| {
        row()
            .w_full()
            .py(space::SM)
            .gap(space::LG)
            .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
            .child(row().w(176.0).child(name))
            .child(col().grow(1.0).min_w(0.0).child(words(value, body_style(), if quiet { t.second } else { t.ink }).wrap()))
    };
    let old = vote_label(s.old_vote());
    let same = s.vote == s.old_vote();
    let vote = if same { format!("{old}, no change") } else { format!("{old} to {}", vote_label(s.vote)) };
    let mut rows = col().w_full().child(row_of(label("Vote", t.second), vote, same));
    for draft in &s.drafts {
        let kind = if matches!(draft.target, Target::Reply(_)) { "Reply " } else { "" };
        let place = draft.line.map_or_else(|| "Whole PR".to_owned(), |line| format!("{kind}{}:{line}", file_name(&draft.path)));
        rows = rows.child(row_of(words(place, data_style(), t.second).truncate(), draft.body.clone(), false));
    }
    let blocked = *submit != Submit::Confirm;
    let expired = s.submit_expired();
    if expired {
        rows = rows.child(
            col().pt(space::MD).child(
                callout(k, Role::Red).child(
                    words("This review is older than 15 minutes. Check it again before you send it.", body_style(), t.danger)
                        .key("submit-old")
                        .wrap(),
                ),
            ),
        );
    }
    let body = body.child(rows);
    let mut foot = row().w_full().gap(space::MD).items_center().child(mark(s, k)).child(row().grow(1.0)).child(
        quiet_if(k, "submit-cancel", if blocked { "Keep draft" } else { "Cancel" }, "", !s.is_sending(), |s, _| s.close_submit())
            .autofocus(),
    );
    if s.is_behind().is_some() {
        foot = foot
            .child(pill(k, "Read the new changes", Look::Primary).on_press(|s: &mut App| s.read_new_push()).build(k).key("submit-read"));
    } else if matches!(submit, Submit::NewPush(_)) {
        foot = foot.child(
            pill(k, "Show the changed files", Look::Primary)
                .on_press(|s: &mut App, tx: &mut Tx| s.show_changed(tx))
                .build(k)
                .key("show-pushed"),
        );
    } else if expired {
        foot = foot.child(pill(k, "Check again", Look::Primary).on_press(|s: &mut App| s.renew_submit()).build(k).key("submit-renew"));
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
    Dialog::new("submit", if blocked { "New push" } else { "Submit review" })
        .open(true)
        .width(640.0)
        .fit()
        .body_scrollable(true)
        .child(body)
        .footer(foot)
        .on_close(|s: &mut App| s.close_submit())
        .build(k, layer);
}
