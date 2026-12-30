use rune::{El, Tx, col, row};
use rune_kit::{Dialog, Kit};

use crate::app::{App, Mode, Pen, Snag};
use crate::parts::{Look, avatar_at, dot, label, never_enter, pill, send_key, value, words};
use crate::theme::{body_long_style, body_style, space, tone};

pub fn who(s: &App, k: &Kit, places: &[(String, String)], code: bool) -> El {
    let t = tone(k.dark);
    let mut out = col().w_full().gap(space::SM);
    let mut lines: Vec<(String, String)> = Vec::new();
    for (org, project) in places {
        let account = match s.pen(org, project, code) {
            Pen::Ready(account) | Pen::Confirm(account) => account,
            Pen::Missing => continue,
        };
        if !lines.contains(&(account.clone(), org.clone())) {
            lines.push((account, org.clone()));
        }
    }
    if !lines.is_empty() {
        let line = lines
            .iter()
            .map(|(account, org)| format!("{account} to {org}"))
            .collect::<Vec<_>>()
            .join(", ");
        let mut writers = row().key("writing-as").gap(space::SM).items_center();
        for (account, _) in &lines {
            writers = writers.child(avatar_at(s, k, account, 22.0));
        }
        out = out.child(
            writers.child(
                words(format!("Writing as {line}"), body_long_style(), t.ink)
                    .w(0.0)
                    .grow(1.0)
                    .min_w(0.0)
                    .wrap(),
            ),
        );
    }
    for (i, (org, project)) in places.iter().enumerate() {
        let what = if code { "pull requests" } else { "work items" };
        let (text, button) = match s.pen(org, project, code) {
            Pen::Ready(_) => continue,
            Pen::Confirm(account) => {
                let (org, project) = (org.clone(), project.clone());
                let confirm = pill(k, "Confirm this account", Look::Outline)
                    .disabled(s.keyring.waiting.is_some())
                    .on_press(move |s: &mut App, tx: &mut Tx| s.confirm_pen(&org, &project, tx))
                    .build(k)
                    .key(format!("confirm-pen-{i}"));
                (
                    format!(
                        "The app suggested {account} for {what} in {}. Confirm it before the first write.",
                        places[i].1
                    ),
                    confirm,
                )
            }
            Pen::Missing => {
                let open = pill(k, "Open accounts", Look::Quiet)
                    .on_press(|s: &mut App, tx: &mut Tx| s.leave_for_accounts(tx))
                    .build(k)
                    .key(format!("choose-pen-{i}"));
                (
                    format!(
                        "No account writes {what} in {org} / {project}. Choose one in Accounts. Your text is kept."
                    ),
                    open,
                )
            }
        };
        out = out.child(
            col()
                .key(format!("pen-{i}"))
                .w_full()
                .gap(space::SM)
                .items_start()
                .child(words(text, body_style(), t.danger).wrap())
                .child(button),
        );
    }
    if let Some(trouble) = &s.keyring.trouble {
        out = out.child(
            words(
                format!("{} {}", trouble.cause, trouble.fix),
                body_style(),
                t.danger,
            )
            .key("pen-trouble")
            .wrap(),
        );
    }
    out
}

pub fn snag(s: &App, k: &Kit) -> Option<El> {
    let Snag { text, unsure } = s.out.snag.as_ref()?;
    let more = if *unsure {
        " Azure DevOps did not answer, so the app does not know if this is saved. Send checks that first and never writes it twice."
    } else {
        ""
    };
    let t = tone(k.dark);
    Some(
        row()
            .key("send-error")
            .w_full()
            .px(space::LG)
            .py(space::MD)
            .items_start()
            .fill(t.panel)
            .border_sides([0.0, 0.0, 0.0, 2.0], t.danger)
            .child(
                words(format!("{text}{more}"), body_style(), t.danger)
                    .wrap()
                    .selectable(true),
            ),
    )
}

pub fn mark(s: &App, k: &Kit) -> El {
    let t = tone(k.dark);
    if s.is_sending() {
        return row()
            .key("sending")
            .gap(space::SM)
            .items_center()
            .child(dot(t.marker))
            .child(words("Sending", body_style(), t.ink));
    }
    let (text, ink) = match (s.sends(), s.mode) {
        (true, _) => ("Sends to Azure DevOps", t.active_dot),
        (false, Mode::Demo) => ("Demo: sends nothing", t.second),
        (false, Mode::Live) => ("Read-only: sends nothing", t.second),
    };
    row()
        .key("send-mode")
        .gap(space::SM)
        .items_center()
        .child(dot(ink))
        .child(words(text, body_style(), t.second))
}

pub fn plan_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let t = tone(k.dark);
    let Some(plan) = &s.plan else { return };
    let mut places: Vec<(String, String)> = Vec::new();
    for place in plan.write.places() {
        let at = (place.org.clone(), place.project.clone());
        if !places.contains(&at) {
            places.push(at);
        }
    }
    let mut body = col()
        .key("plan-body")
        .w_full()
        .px(space::XXL)
        .pb(space::XXL)
        .gap(space::LG)
        .child(who(s, k, &places, plan.code))
        .child(
            words(plan.about.clone(), body_style(), t.second)
                .key("plan-about")
                .wrap(),
        );
    if let Some(warn) = &plan.warn {
        body = body.child(
            words(warn.clone(), body_style(), t.danger)
                .key("plan-warn")
                .wrap(),
        );
    }
    let expired = s.plan_expired();
    if expired {
        body = body.child(
            words(
                "This review is older than 15 minutes. Check it again before you send it.",
                body_style(),
                t.danger,
            )
            .key("expired")
            .wrap(),
        );
    }
    body = body.children(snag(s, k));
    if !plan.rows.is_empty() {
        let mut table = col().key("plan-rows").w_full();
        for (i, (name, old, new)) in plan.rows.iter().enumerate() {
            let shown = |text: &str| {
                if text.is_empty() {
                    "Empty".to_owned()
                } else {
                    text.to_owned()
                }
            };
            let line = match old == new || old.is_empty() {
                true => value(shown(new), body_style(), t.ink),
                false => value(
                    format!("{} \u{2192} {}", shown(old), shown(new)),
                    body_style(),
                    t.ink,
                ),
            };
            table = table.child(
                row()
                    .key(format!("plan-row-{i}"))
                    .w_full()
                    .gap(space::LG)
                    .py(space::SM)
                    .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
                    .child(
                        row()
                            .w(190.0)
                            .min_w(190.0)
                            .child(words(name.clone(), body_style(), t.second).w(190.0).wrap()),
                    )
                    .child(col().w(0.0).grow(1.0).min_w(0.0).child(line)),
            );
        }
        body = body.child(table);
    }
    let results = plan.before();
    if !plan.names.is_empty() {
        let mut table = col().key("plan-names").w_full();
        for (i, name) in plan.names.iter().enumerate() {
            let state = match results.get(i) {
                Some(Ok(())) => words("Saved", body_style(), t.second),
                Some(Err(error)) => words(error.to_string(), body_style(), t.danger).wrap(),
                None if results.is_empty() => words("", body_style(), t.second),
                None => words("Not sent", body_style(), t.second),
            };
            table = table.child(
                row()
                    .key(format!("plan-name-{i}"))
                    .w_full()
                    .gap(space::LG)
                    .py(space::SM)
                    .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
                    .child(
                        col()
                            .w(0.0)
                            .grow(1.0)
                            .min_w(0.0)
                            .child(words(name.clone(), body_style(), t.ink).wrap()),
                    )
                    .child(col().max_w(260.0).child(state)),
            );
        }
        body = body.child(table);
    }
    for (i, (name, text)) in plan.texts.iter().enumerate() {
        body = body.child(
            col()
                .key(format!("plan-text-{i}"))
                .w_full()
                .gap(space::SM)
                .child(label(name.clone(), t.second))
                .children(text.trim_end().lines().map(|l| {
                    words(
                        if l.is_empty() {
                            " ".to_owned()
                        } else {
                            l.to_owned()
                        },
                        body_long_style(),
                        t.ink,
                    )
                    .wrap()
                })),
        );
    }
    let cancel = pill(k, "Cancel", Look::Quiet)
        .disabled(s.is_sending())
        .on_press(|s: &mut App| s.close_plan())
        .build(k)
        .key("plan-cancel")
        .autofocus();
    let send = if expired {
        pill(k, "Check again", Look::Primary)
            .on_press(|s: &mut App| s.renew_plan())
            .build(k)
            .key("plan-renew")
    } else {
        let look = if plan.danger {
            Look::Danger
        } else if s.plan_ready() {
            Look::Primary
        } else {
            Look::Outline
        };
        never_enter(
            pill(k, &format!("{}  {}", plan.button, send_key()), look)
                .disabled(!s.plan_ready())
                .on_press(|s: &mut App| s.confirm_plan())
                .build(k)
                .key("plan-confirm"),
        )
    };
    let foot = row()
        .w_full()
        .gap(space::MD)
        .items_center()
        .child(mark(s, k))
        .child(row().grow(1.0))
        .child(cancel)
        .child(send);
    Dialog::new("plan", plan.title)
        .open(true)
        .width(640.0)
        .fit()
        .body_scrollable(true)
        .child(body)
        .footer(foot)
        .on_close(|s: &mut App| s.close_plan())
        .build(k, layer);
}
