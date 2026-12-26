use rune::{El, Tx, col, row};
use rune_kit::{Dialog, Kit, TextInput};

use crate::app::{App, short_time};
use crate::parts::{Look, field, label, note, pill, words};
use crate::theme::{BODY, DATA, tone};

const SWITCHES: [&str; 5] = ["New comments on my pull requests", "Failed checks and conflicts", "Merged pull requests", "Reviews that need me", "The author answered my comments"];

pub fn check_line(k: &Kit, key: String, name: &str, on: bool, act: impl Fn(&mut App, &mut Tx) + 'static) -> El {
    let t = tone(k.dark);
    row()
        .key(key)
        .min_h(28.0)
        .gap(8.0)
        .items_center()
        .role("checkbox")
        .label(name.to_owned())
        .checked(on)
        .focusable(true)
        .on_press(act)
        .child(row().size(16.0, 16.0).items_center().justify_center().radius(2.0).border(1.0, t.outline).children(on.then(|| words("\u{2713}", BODY, t.ink))))
        .child(words(name.to_owned(), BODY, t.ink))
}

pub fn dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(form) = &s.settings else { return };
    let t = tone(k.dark);
    let mut body = col().key("settings-body").w_full().px(20.0).pb(20.0).gap(16.0);
    let mut mails = col().w_full().gap(8.0).child(label("Commit emails", t.second)).child(note(k, "Commits with these emails count as yours on Home. Add an email when your commits use another name than the account. Separate several with a comma."));
    if form.emails.is_empty() {
        mails = mails.child(note(k, "Add an account first."));
    }
    for (i, (account, edit)) in form.emails.iter().enumerate() {
        let input = TextInput::new(edit)
            .plain()
            .width(None)
            .label(format!("Commit emails of {account}"))
            .placeholder("Only the sign-in name")
            .on_edit_opt(move |s: &mut App| s.settings.as_mut().and_then(|f| f.emails.get_mut(i)).map(|e| &mut e.1))
            .build(k)
            .key(format!("email-{i}"));
        mails = mails.child(col().w_full().gap(2.0).child(words(account.clone(), BODY, t.second)).child(field(k, edit.focused, input)));
    }
    if let Some(problem) = s.settings_problem() {
        mails = mails.child(words(problem, BODY, t.danger).key("settings-problem"));
    }
    body = body.child(mails);
    let on = s.dash.settings.switches;
    let states = [on.comments, on.checks, on.merged, on.review, on.answered];
    let mut tell = col().w_full().gap(2.0).child(label("Desktop notifications", t.second));
    for (i, (name, on)) in SWITCHES.iter().zip(states).enumerate() {
        tell = tell.child(check_line(k, format!("switch-{i}"), name, on, move |s: &mut App, _: &mut Tx| s.flip_switch(i)));
    }
    body = body.child(tell);
    let mut log = col().key("write-log").w_full().gap(4.0).child(label("Last writes from this computer", t.second));
    if form.log.is_empty() {
        log = log.child(note(k, "No writes yet."));
    }
    for (i, line) in form.log.iter().enumerate() {
        let bad = !line.result.starts_with("done");
        log = log.child(
            row()
                .key(format!("log-{i}"))
                .w_full()
                .py(4.0)
                .gap(12.0)
                .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
                .child(row().w(88.0).child(words(short_time(&line.at), DATA, t.second)))
                .child(col().w(0.0).grow(1.0).min_w(0.0).child(words(format!("{}: {}", line.target, line.what), BODY, t.ink).wrap()).child(words(format!("as {}", line.who), BODY, t.second)))
                .child(col().max_w(180.0).child(words(line.result.clone(), BODY, if bad { t.danger } else { t.second }).wrap())),
        );
    }
    let body = body.child(log);
    let foot = row()
        .w_full()
        .gap(8.0)
        .child(row().grow(1.0))
        .child(pill(k, "Close", Look::Outline).on_press(|s: &mut App, tx: &mut Tx| s.close_settings(tx)).build(k).key("settings-close"))
        .child(pill(k, "Save", Look::Primary).disabled(s.settings_problem().is_some()).on_press(|s: &mut App, tx: &mut Tx| s.save_settings(tx)).build(k).key("settings-save"));
    Dialog::new("settings", "SETTINGS").open(true).width(640.0).fit().body_scrollable(true).child(body).footer(foot).on_close_tx(|s: &mut App, tx: &mut Tx| s.close_settings(tx)).build(k, layer);
}
