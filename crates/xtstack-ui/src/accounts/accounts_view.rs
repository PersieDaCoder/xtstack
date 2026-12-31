use rune::{El, Tx, col, row};
use rune_kit::{Dialog, Kit};
use xtstack_core::accounts::account_book::{Finding, Holder, Reach};

use crate::accounts::accounts_state::{WARN_DAYS, days_left, left_text};
use crate::accounts::add_account_view::{flow_view, list};
use crate::app::App;
use crate::widgets::controls::{Look, avatar_at, chip, dot, label, never_enter, note, pill, rule, screen_title, vault, words};
use crate::widgets::theme::{space, tone};
use crate::widgets::type_styles::{
    body_long_medium_style, body_long_style, body_medium_style, body_small_style, body_style, data_style, item_title_style,
};

const NAME_W: f32 = 200.0;
pub(crate) const CELL_W: f32 = 132.0;
pub(crate) const CONFIRM_W: f32 = 90.0;
pub(crate) const REMOVE_W: f32 = 84.0;
pub(crate) const PLACE_GAP: f32 = 8.0;
pub(crate) const PROJECT_SHARE: f32 = 0.45;

pub fn view(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let page = col().key("accounts").w_full().grow(1.0).min_h(0.0);
    match &s.keyring.flow {
        Some(flow) => page.child(flow_view(s, k, flow, layer)),
        None => {
            let t = tone(k.dark);
            let foot = row()
                .key("accounts-foot")
                .w_full()
                .h(32.0)
                .px(space::XL)
                .items_center()
                .fill(t.panel)
                .border_sides([1.0, 0.0, 0.0, 0.0], t.hairline)
                .child(row().grow(1.0))
                .child(crate::shell::account_button_view::account_button(s, k));
            page.child(list_bar(s, k)).child(rule(k)).child(list(s, k, layer)).child(foot)
        }
    }
}

pub(crate) fn busy(s: &App) -> bool {
    s.keyring.waiting.is_some()
}

/// A quiet text action in danger ink. Used for Remove so it stays readable without an outline.
pub(crate) fn quiet_danger(
    k: &Kit,
    name: &'static str,
    key: String,
    title: String,
    disabled: bool,
    press: impl Fn(&mut App, &mut Tx) + 'static,
) -> El {
    let t = tone(k.dark);
    let text = body_medium_style();
    let ink = if disabled { t.third } else { t.danger };
    let button = row()
        .key(key)
        .h(28.0)
        .px(space::CARD)
        .items_center()
        .justify_center()
        .radius(999.0)
        .role("button")
        .label(title)
        .focusable(true)
        .aria_disabled(disabled)
        .child(words(name.to_owned(), text, ink));
    if disabled { button } else { button.hover_fill(t.danger.alpha(if k.dark { 0.08 } else { 0.06 })).on_press(press) }
}

/// A flat square checkbox row: a hairline square at rest, a marker square and tick when on.
pub(crate) fn check_row(k: &Kit, key: String, name: String, on: bool, press: impl Fn(&mut App, &mut Tx) + 'static) -> El {
    let t = tone(k.dark);
    row()
        .key(key)
        .w_full()
        .min_h(30.0)
        .gap(space::MD)
        .items_center()
        .hover_fill(t.ink.alpha(0.04))
        .role("checkbox")
        .label(name.clone())
        .checked(on)
        .focusable(true)
        .on_press(press)
        .child(
            row()
                .size(16.0, 16.0)
                .items_center()
                .justify_center()
                .radius(2.0)
                .border(1.0, if on { t.marker } else { t.hairline })
                .children(on.then(|| words("\u{2713}", body_style(), t.marker))),
        )
        .child(words(name, body_style(), t.ink))
}

pub(crate) fn reach(k: &Kit, finding: &Finding) -> El {
    let t = tone(k.dark);
    let (name, mark, ink) = match finding.reach {
        Reach::Reads => ("Reads", t.active_dot, t.active),
        Reach::NoAccess => ("No access", t.danger, t.danger),
        Reach::NotFound => ("Not found", t.danger, t.danger),
        Reach::Failed => ("Failed", t.danger, t.danger),
        Reach::Untested => ("Not tested", t.second, t.second),
    };
    row().gap(space::SM).items_center().child(dot(mark)).child(words(name, body_style(), ink).truncate())
}

pub(crate) fn cell(content: El, width: f32) -> El {
    row().w(width).items_center().min_w(0.0).child(content)
}

pub(crate) fn trouble(s: &App, k: &Kit) -> Option<El> {
    let t = tone(k.dark);
    let trouble = s.keyring.trouble.as_ref()?;
    Some(
        row()
            .key("accounts-trouble")
            .w_full()
            .px(space::LG)
            .py(space::DENSE)
            .gap(space::LG)
            .items_start()
            .fill(t.panel)
            .border_sides([0.0, 0.0, 0.0, 2.0], t.danger)
            .child(
                col()
                    .w(0.0)
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(space::XS)
                    .child(words("Could not check the account", item_title_style(), t.ink))
                    .child(words(trouble.cause.clone(), body_long_style(), t.danger).wrap())
                    .child(words(trouble.fix.clone(), body_long_style(), t.ink).wrap()),
            )
            .child(pill(k, "Close", Look::Quiet).on_press(|s: &mut App| s.keyring.trouble = None).build(k).key("accounts-trouble-close")),
    )
}

fn list_bar(s: &App, k: &Kit) -> El {
    let t = tone(k.dark);
    let book = &s.keyring.book;
    let plural = |n: usize, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
    let mut orgs: Vec<&str> = book.holders.iter().map(|h| h.org.as_str()).collect();
    orgs.dedup();
    let state = match s.keyring.waiting {
        Some((_, wait)) => wait.text().to_owned(),
        None => format!(
            "{}, {}, {}",
            plural(book.holders.len(), "PAT"),
            plural(orgs.len(), "organization"),
            plural(book.places.len(), "project")
        ),
    };
    let mut actions = row().gap(space::XS).items_center();
    if s.keyring.can_import {
        actions = actions.child(
            pill(k, "Import old PATs", Look::Quiet)
                .disabled(busy(s))
                .help("Read ~/.config/xp-kb/ado-credentials.json once. The file is not changed.")
                .on_press(|s: &mut App, tx: &mut Tx| s.import_old(tx))
                .build(k)
                .key("accounts-import"),
        );
    }
    actions = actions
        .child(pill(k, "Settings", Look::Quiet).on_press(|s: &mut App, tx: &mut Tx| s.open_settings(tx)).build(k).key("accounts-settings"));
    let add_look = if busy(s) { Look::Outline } else { Look::Primary };
    actions = actions.child(
        pill(k, "Add account or project", add_look)
            .disabled(busy(s))
            .on_press(|s: &mut App, tx: &mut Tx| s.add_account(tx))
            .build(k)
            .key("accounts-add"),
    );
    row()
        .key("screen-head")
        .w_full()
        .px(space::XL)
        .pt(space::DENSE)
        .pb(space::SM)
        .gap(space::DENSE)
        .items_center()
        .child(screen_title("Accounts", t.ink).key("screen-title").role("heading"))
        .child(words(state, body_small_style(), t.second).key("accounts-state").w(0.0).grow(1.0).min_w(0.0).truncate())
        .child(actions)
}

pub(crate) fn heads(k: &Kit, names: &[(&'static str, f32)]) -> El {
    let t = tone(k.dark);
    let mut out = row().w_full().h(24.0).gap(space::LG).items_center();
    for (name, width) in names {
        out = out.child(cell(label(*name, t.second), *width));
    }
    out
}

fn findings(holder: &Holder) -> Vec<(String, String)> {
    let mut out: Vec<(String, String, Vec<&str>)> = Vec::new();
    let mut add = |scope: &str, project: &'_ str, finding: &Finding| {
        if finding.ok() || finding.note.is_empty() {
            return;
        }
        let project = holder.access.iter().map(|a| a.project.as_str()).find(|p| *p == project);
        match out.iter_mut().find(|(s, n, _)| s == scope && *n == finding.note) {
            Some((_, _, projects)) => projects.extend(project),
            None => out.push((scope.to_owned(), finding.note.clone(), project.into_iter().collect())),
        }
    };
    add("Project and Team", "", &holder.listing);
    for access in &holder.access {
        for (scope, finding) in [("Work Items", &access.work), ("Code", &access.code), ("Build", &access.build)] {
            add(scope, &access.project, finding);
        }
    }
    out.into_iter()
        .map(|(scope, note, projects)| (if projects.is_empty() { scope } else { format!("{scope} in {}", projects.join(", ")) }, note))
        .collect()
}

fn access_rows(k: &Kit, holder: &Holder) -> El {
    let t = tone(k.dark);
    let mut out = col().w_full().child(heads(k, &[("Project", NAME_W), ("Work Items", CELL_W), ("Code", CELL_W), ("Build", CELL_W)]));
    for access in &holder.access {
        out = out.child(rule(k)).child(
            row()
                .w_full()
                .h(28.0)
                .gap(space::LG)
                .items_center()
                .child(cell(words(access.project.clone(), body_style(), t.ink).truncate(), NAME_W))
                .children([&access.work, &access.code, &access.build].map(|f| cell(reach(k, f), CELL_W))),
        );
    }
    for (what, why) in findings(holder) {
        out = out.child(col().w_full().pt(space::SM).child(words(format!("{what}: {why}"), body_style(), t.second).w_full().wrap()));
    }
    out
}

fn when(text: &str) -> String {
    if text.is_empty() { "never".into() } else { xtstack_core::dates::local_iso(text).replace('T', " ") }
}

fn expiry_text(s: &App, k: &Kit, holder: &Holder) -> El {
    let t = tone(k.dark);
    match days_left(holder, s.today) {
        Some(days) if days < 0 => {
            words(format!("PAT expired on {}. Replace it.", holder.expires.as_deref().unwrap_or_default()), body_style(), t.danger)
        }
        Some(days) if days <= WARN_DAYS => words(
            format!("PAT {}, on {}. Replace it.", left_text(days), holder.expires.as_deref().unwrap_or_default()),
            body_style(),
            t.danger,
        ),
        Some(days) => {
            words(format!("PAT {}, on {}", left_text(days), holder.expires.as_deref().unwrap_or_default()), body_style(), t.second)
        }
        None => words("PAT expiry date is not set", body_style(), t.second),
    }
}

type Act = fn(&mut App, &str, &str, &mut Tx);

fn card(s: &App, k: &Kit, holder: &Holder) -> El {
    let t = tone(k.dark);
    let id = format!("{}/{}", holder.org, holder.account);
    let on = holder.enabled;
    let title = format!("{} on {}", holder.account, holder.org);
    let act = |name: &'static str, key: &str, off: bool, run: Act| {
        let (org, account) = (holder.org.clone(), holder.account.clone());
        pill(k, name, Look::Quiet)
            .disabled(off || busy(s))
            .on_press(move |s: &mut App, tx: &mut Tx| run(s, &org, &account, tx))
            .build(k)
            .key(format!("{key}-{id}"))
            .label(format!("{name}: {} on {}", holder.account, holder.org))
    };
    let (org, account) = (holder.org.clone(), holder.account.clone());
    let remove = quiet_danger(
        k,
        "Remove",
        format!("remove-{id}"),
        format!("Remove: {} on {}", holder.account, holder.org),
        busy(s),
        move |s: &mut App, _: &mut Tx| s.keyring.removing = Some((org.clone(), account.clone())),
    );
    let head = row()
        .w_full()
        .gap(space::MD)
        .items_center()
        .child(avatar_at(s, k, &holder.account, 28.0))
        .child(col().w(0.0).grow(1.0).min_w(0.0).child(words(title, body_long_medium_style(), t.ink).truncate()))
        .children((!on).then(|| chip(k, "Off")));
    let actions = row()
        .w_full()
        .gap(space::XXS)
        .items_center()
        .flex_wrap()
        .child(act("Check again", "check", !on, |s, org, account, tx| s.check_access(org, account, tx)))
        .child(act("Replace PAT", "replace", false, |s, org, account, tx| s.replace_pat(org, account, tx)))
        .child(act("Add project", "more", !on, |s, org, account, tx| s.add_project(org, account, tx)))
        .child(if on {
            act("Disable", "toggle", false, |s, org, account, tx| s.enable_account(org, account, false, tx))
        } else {
            act("Enable", "toggle", false, |s, org, account, tx| s.enable_account(org, account, true, tx))
        })
        .child(remove);
    let meta = row()
        .w_full()
        .gap(space::XL)
        .items_center()
        .flex_wrap()
        .child(expiry_text(s, k, holder))
        .child(words(format!("Last check {}", when(&holder.checked)), data_style(), t.second))
        .child(row().gap(space::SM).items_center().child(label("Project list", t.second)).child(reach(k, &holder.listing)));
    col()
        .key(format!("account-{id}"))
        .w_full()
        .gap(0.0)
        .child(col().w_full().px(space::LG).pt(space::DENSE).pb(space::SM).gap(space::SM).child(head).child(actions))
        .child(col().w_full().px(space::LG).pb(space::MD).child(meta))
        .child(rule(k))
        .child(col().w_full().px(space::LG).pt(space::MD).pb(space::DENSE).child(access_rows(k, holder)))
}

/// One flat Night Band ledger: hairline-divided account records, not stacked cards.
pub(crate) fn ledger(s: &App, k: &Kit, holders: &[Holder]) -> El {
    let t = tone(k.dark);
    let mut out = col().key("accounts-ledger").w_full().gap(0.0).fill(t.panel).border_sides([1.0, 0.0, 1.0, 0.0], t.hairline);
    for (i, holder) in holders.iter().enumerate() {
        if i > 0 {
            out = out.child(rule(k));
        }
        out = out.child(card(s, k, holder));
    }
    out
}

pub fn remove_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some((org, account)) = &s.keyring.removing else {
        return;
    };
    let t = tone(k.dark);
    let body = col()
        .key("remove-body")
        .w_full()
        .px(space::XXL)
        .pb(space::XXL)
        .gap(space::LG)
        .child(
            row()
                .gap(space::MD)
                .items_center()
                .child(avatar_at(s, k, account, 28.0))
                .child(words(format!("{account} on {org}"), body_long_medium_style(), t.ink).w(0.0).grow(1.0).min_w(0.0).wrap()),
        )
        .child(note(
            k,
            format!("This deletes the PAT that this app saved in the {}, and the account in this app. Other accounts stay.", vault()),
        ))
        .child(note(k, "The PAT still works in Azure DevOps. Revoke it on the token page if you do not need it."));
    let foot = row()
        .w_full()
        .gap(space::MD)
        .child(row().grow(1.0))
        .child(
            never_enter(pill(k, "Keep", Look::Quiet).on_press(|s: &mut App| s.keyring.removing = None).build(k).key("remove-keep"))
                .autofocus(),
        )
        .child(never_enter(
            pill(k, "Remove account", Look::Danger)
                .on_press(|s: &mut App, tx: &mut Tx| s.confirm_remove(tx))
                .build(k)
                .key("remove-confirm"),
        ));
    Dialog::new("remove", "REMOVE ACCOUNT")
        .open(true)
        .width(520.0)
        .fit()
        .body_scrollable(true)
        .child(body)
        .footer(foot)
        .on_close(|s: &mut App| s.keyring.removing = None)
        .build(k, layer);
}
