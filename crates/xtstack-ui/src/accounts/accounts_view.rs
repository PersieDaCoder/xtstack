use rune::{El, Tx, col, row};
use rune_kit::{Dialog, Kit};
use xtstack_core::accounts::account_book::{Finding, Holder, Reach};
use xtstack_core::accounts::account_desk::vault_name;
use xtstack_core::connectors::provider::{Provider, org_name};

use crate::accounts::accounts_state::{WARN_DAYS, days_left, left_text};
use crate::accounts::add_account_view::{flow_view, list};
use crate::accounts::service_words::{and_list, parts, results, space as space_name};
use crate::app::App;
use crate::widgets::controls::{
    Look, avatar_at, callout, card, check_box, chip, dot, label, never_enter, note, pill, rule, screen_title, vault, words,
};
use crate::widgets::design_tokens::Role;
use crate::widgets::theme::{corner, space, tone};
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
        .radius(corner::PILL)
        .role("button")
        .label(title)
        .focusable(true)
        .aria_disabled(disabled)
        .child(words(name.to_owned(), text, ink));
    if disabled { button } else { button.hover_fill(t.danger.alpha(if k.dark { 0.08 } else { 0.06 })).on_press(press) }
}

/// A checkbox row with its name.
pub(crate) fn check_row(k: &Kit, key: String, name: String, on: bool, press: impl Fn(&mut App, &mut Tx) + 'static) -> El {
    let t = tone(k.dark);
    row()
        .key(key)
        .w_full()
        .min_h(30.0)
        .gap(space::MD)
        .items_center()
        .radius(corner::ROW)
        .hover_fill(t.ink.alpha(0.04))
        .role("checkbox")
        .label(name.clone())
        .checked(on)
        .focusable(true)
        .on_press(press)
        .child(check_box(k, on, true))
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

/// A failed check: a red callout with its cause and the fix.
pub(crate) fn trouble(s: &App, k: &Kit) -> Option<El> {
    let t = tone(k.dark);
    let trouble = s.keyring.trouble.as_ref()?;
    Some(
        callout(k, Role::Red).key("accounts-trouble").child(
            row()
                .w_full()
                .gap(space::LG)
                .items_start()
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
                .child(
                    pill(k, "Close", Look::Quiet).on_press(|s: &mut App| s.keyring.trouble = None).build(k).key("accounts-trouble-close"),
                ),
        ),
    )
}

/// True when an account is not of Azure DevOps. Then the page names the services.
pub(crate) fn mixed(s: &App) -> bool {
    s.keyring.book.holders.iter().any(|h| Provider::of(&h.org) != Provider::AzureDevOps)
}

fn list_bar(s: &App, k: &Kit) -> El {
    let t = tone(k.dark);
    let book = &s.keyring.book;
    let plural = |n: usize, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
    let count = |mut names: Vec<String>| {
        names.sort();
        names.dedup();
        names.len()
    };
    let tokens = count(book.holders.iter().map(|h| vault_name(&h.org, &h.account)).collect());
    let orgs = count(book.holders.iter().map(|h| h.org.to_lowercase()).collect());
    let services = count(book.holders.iter().map(|h| Provider::of(&h.org).name().to_owned()).collect());
    let state = match s.keyring.waiting {
        Some((_, wait)) => wait.text().to_owned(),
        None if mixed(s) => {
            format!("{}, {}, {}", plural(tokens, "token"), plural(services, "service"), plural(book.places.len(), "project"))
        }
        None => format!("{}, {}, {}", plural(tokens, "PAT"), plural(orgs, "organization"), plural(book.places.len(), "project")),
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
    let provider = Provider::of(&holder.org);
    if provider == Provider::AzureDevOps {
        add("Project and Team", "", &holder.listing);
    }
    for access in &holder.access {
        for (scope, finding) in results(provider, access) {
            add(scope, &access.project, finding);
        }
    }
    out.into_iter()
        .map(|(scope, note, projects)| (if projects.is_empty() { scope } else { format!("{scope} in {}", projects.join(", ")) }, note))
        .collect()
}

fn access_rows(k: &Kit, holder: &Holder) -> El {
    let t = tone(k.dark);
    let provider = Provider::of(&holder.org);
    let first = if provider == Provider::AzureDevOps { "Project" } else { space_name(provider) };
    let names: Vec<_> = [(first, NAME_W)].into_iter().chain(parts(provider).iter().map(|name| (*name, CELL_W))).collect();
    let mut out = col().w_full().child(heads(k, &names));
    for access in &holder.access {
        out = out.child(rule(k)).child(
            row()
                .w_full()
                .h(28.0)
                .gap(space::LG)
                .items_center()
                .child(cell(words(access.project.clone(), body_style(), t.ink).truncate(), NAME_W))
                .children(results(provider, access).map(|(_, f)| cell(reach(k, f), CELL_W))),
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
    let token = if Provider::of(&holder.org) == Provider::AzureDevOps { "PAT" } else { "Token" };
    match days_left(holder, s.today) {
        Some(days) if days < 0 => {
            words(format!("{token} expired on {}. Replace it.", holder.expires.as_deref().unwrap_or_default()), body_style(), t.danger)
        }
        Some(days) if days <= WARN_DAYS => words(
            format!("{token} {}, on {}. Replace it.", left_text(days), holder.expires.as_deref().unwrap_or_default()),
            body_style(),
            t.danger,
        ),
        Some(days) => {
            words(format!("{token} {}, on {}", left_text(days), holder.expires.as_deref().unwrap_or_default()), body_style(), t.second)
        }
        None => words(format!("{token} expiry date is not set"), body_style(), t.second),
    }
}

type Act = fn(&mut App, &str, &str, &mut Tx);

fn account_record(s: &App, k: &Kit, holder: &Holder) -> El {
    let t = tone(k.dark);
    let id = format!("{}/{}", holder.org, holder.account);
    let on = holder.enabled;
    let provider = Provider::of(&holder.org);
    let (replace, more) = match provider {
        Provider::AzureDevOps => ("Replace PAT", "Add project"),
        Provider::GitHub => ("Replace token", "Add repository"),
        Provider::GitLab | Provider::Jira => ("Replace token", "Add project"),
    };
    let title = format!("{} on {}", holder.account, org_name(&holder.org));
    let act = |name: &'static str, key: &str, off: bool, run: Act| {
        let (org, account) = (holder.org.clone(), holder.account.clone());
        pill(k, name, Look::Quiet)
            .disabled(off || busy(s))
            .on_press(move |s: &mut App, tx: &mut Tx| run(s, &org, &account, tx))
            .build(k)
            .key(format!("{key}-{id}"))
            .label(format!("{name}: {title}"))
    };
    let (org, account) = (holder.org.clone(), holder.account.clone());
    let remove = quiet_danger(k, "Remove", format!("remove-{id}"), format!("Remove: {title}"), busy(s), move |s: &mut App, _: &mut Tx| {
        s.ask_remove(&org, &account)
    });
    let head = row()
        .w_full()
        .gap(space::MD)
        .items_center()
        .child(avatar_at(s, k, &holder.account, 28.0))
        .child(col().w(0.0).grow(1.0).min_w(0.0).child(words(title.clone(), body_long_medium_style(), t.ink).truncate()))
        .children(mixed(s).then(|| chip(k, provider.name())))
        .children((!on).then(|| chip(k, "Off")));
    let actions = row()
        .w_full()
        .gap(space::XXS)
        .items_center()
        .flex_wrap()
        .child(act("Check again", "check", !on, |s, org, account, tx| s.check_access(org, account, tx)))
        .child(act(replace, "replace", false, |s, org, account, tx| s.replace_pat(org, account, tx)))
        .child(act(more, "more", !on, |s, org, account, tx| s.add_project(org, account, tx)))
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
        .children(
            (provider == Provider::AzureDevOps)
                .then(|| row().gap(space::SM).items_center().child(label("Project list", t.second)).child(reach(k, &holder.listing))),
        );
    col()
        .key(format!("account-{id}"))
        .w_full()
        .gap(0.0)
        .child(col().w_full().px(space::LG).pt(space::DENSE).pb(space::SM).gap(space::SM).child(head).child(actions))
        .child(col().w_full().px(space::LG).pb(space::MD).child(meta))
        .child(rule(k))
        .child(col().w_full().px(space::LG).pt(space::MD).pb(space::DENSE).child(access_rows(k, holder)))
}

/// The accounts in one card. A hairline divides each account from the next.
pub(crate) fn ledger(s: &App, k: &Kit, holders: &[Holder]) -> El {
    let mut out = card(k).key("accounts-ledger").gap(0.0);
    for (i, holder) in holders.iter().enumerate() {
        if i > 0 {
            out = out.child(rule(k));
        }
        out = out.child(account_record(s, k, holder));
    }
    out
}

/// What happens with the token of each account that goes.
fn remove_notes(s: &App, leaving: &[&Holder]) -> Vec<String> {
    let mut lines = Vec::new();
    for holder in leaving {
        let provider = Provider::of(&holder.org);
        let (token, needed) = (provider.token_name(), s.keeps_token(holder));
        if needed.is_empty() {
            lines.push(format!(
                "This deletes the {token} that this app saved in the {}, and the account in this app. Other accounts stay.",
                vault()
            ));
            let at = if provider == Provider::AzureDevOps { "in" } else { "on" };
            lines.push(format!("The {token} still works {at} {}. Revoke it on the token page if you do not need it.", provider.name()));
        } else {
            let use_it = if needed.len() == 1 { "uses" } else { "use" };
            lines.push(format!(
                "This removes {} on {} from this app. The {token} stays in the {}, because {} {use_it} it too.",
                holder.account,
                org_name(&holder.org),
                vault(),
                and_list(&needed)
            ));
        }
    }
    lines.dedup();
    lines
}

pub fn remove_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let leaving = s.leaving();
    if leaving.is_empty() {
        return;
    }
    let t = tone(k.dark);
    let accounts = leaving.iter().map(|h| {
        row().gap(space::MD).items_center().child(avatar_at(s, k, &h.account, 28.0)).child(
            words(format!("{} on {}", h.account, org_name(&h.org)), body_long_medium_style(), t.ink).w(0.0).grow(1.0).min_w(0.0).wrap(),
        )
    });
    let body = col()
        .key("remove-body")
        .w_full()
        .px(space::XXL)
        .pb(space::XXL)
        .gap(space::LG)
        .children(accounts)
        .children(remove_notes(s, &leaving).into_iter().map(|line| note(k, line)));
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
    Dialog::new("remove", "Remove account")
        .open(true)
        .width(520.0)
        .fit()
        .body_scrollable(true)
        .child(body)
        .footer(foot)
        .on_close(|s: &mut App| s.keyring.removing = None)
        .build(k, layer);
}
