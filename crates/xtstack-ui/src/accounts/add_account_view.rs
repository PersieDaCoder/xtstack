use rune::{El, Tx, col, row, secret_input};
use rune_kit::{Kit, Menu, MenuItem, TextInput};
use xtstack_core::accounts::account_book::{Finding, Place};
use xtstack_core::connectors::provider::{Provider, org_name, place_name, token_page, token_scopes};

use crate::accounts::accounts_state::{Flow, Goal, Step, WARN_DAYS, Wait};
use crate::accounts::accounts_view::{
    CELL_W, CONFIRM_W, PLACE_GAP, PROJECT_SHARE, REMOVE_W, busy, cell, check_row, heads, ledger, mixed, quiet_danger, reach, trouble,
};
use crate::accounts::service_words::{self, and_list, results, site, space as space_name, token_steps};
use crate::app::{App, Mode};
use crate::widgets::controls::{
    Look, avatar_at, boxed, card, chevron, dot, fact, field, label, machine, never_enter, note, pill, rule, section_title, segmented,
    send_key, vault, words,
};
use crate::widgets::theme::{FACT_GAP, FACT_LABEL_W, FACT_ROW_H, corner, space, tone};
use crate::widgets::type_styles::{body_long_style, body_style, data_style, item_title_style};

fn route_picker(s: &App, k: &Kit, place: &Place, code: bool, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let provider = Provider::of(&place.org);
    if code && !provider.abilities().code {
        return words(format!("{} has no code", provider.name()), body_style(), t.second).truncate();
    }
    let kind = if code { "Code account" } else { "Work account" };
    let key = format!("route-{}-{}/{}", if code { "code" } else { "work" }, place.org, place.project);
    let now = if code { &place.code } else { &place.work };
    let caption = now.clone().unwrap_or_else(|| "No account".into());
    let open = s.keyring.menu.as_ref() == Some(&key);
    let press = key.clone();
    let trigger = boxed(
        k,
        open,
        row()
            .key(key.clone())
            .h(30.0)
            .w_full()
            .min_w(0.0)
            .px(space::MD)
            .gap(space::SM)
            .items_center()
            .hover_fill(t.ink.alpha(0.06))
            .role("button")
            .label(format!("{kind} of {}: {caption}", place.project))
            .focusable(true)
            .expanded(open)
            .on_press(move |s: &mut App| s.keyring.menu = if s.keyring.menu.as_ref() == Some(&press) { None } else { Some(press.clone()) })
            .children(now.as_ref().map(|account| avatar_at(s, k, account, 22.0)))
            .child(row().w(0.0).grow(1.0).min_w(0.0).child(words(caption, body_style(), t.ink).truncate()))
            .child(chevron(t.second)),
    );
    let mut menu = Menu::new(format!("{key}-menu")).trigger(trigger).open(open).on_close(|s: &mut App| s.keyring.menu = None);
    if open {
        let options = s.candidates(place).into_iter().map(Some).chain([None]);
        for (i, option) in options.enumerate() {
            let mut next = place.clone();
            let name = option.clone().unwrap_or_else(|| "No account".into());
            let chosen = option == *now;
            if code {
                next.code = option
            } else {
                next.work = option
            }
            menu = menu.item(
                MenuItem::new(name)
                    .key(format!("{key}-{i}"))
                    .checked(chosen)
                    .on_select_tx(move |s: &mut App, tx: &mut Tx| s.route(next.clone(), tx)),
            );
        }
    }
    menu.build(k, layer)
}

fn places(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let same = if mixed(s) { "organization or repository" } else { "organization" };
    let mut out = card(k).key("places").px(space::LG).py(space::SM).gap(0.0)
        .child(note(k, format!("My work, Sprint and Query use the work account. Pull requests use the code account. If that account cannot read, another account of the same {same} reads, and the page says so.")))
        .child(row().h(2.0));
    if s.keyring.book.places.iter().any(|p| !p.confirmed) {
        out = out
            .child(
                words("The app suggested some of these accounts. Correct them if needed, then press Confirm.", body_style(), t.ink)
                    .key("places-suggested")
                    .wrap(),
            )
            .child(row().h(2.0));
    }
    let with_confirm = s.keyring.book.places.iter().any(|p| !p.confirmed);
    let mut header = row()
        .w_full()
        .h(24.0)
        .gap(PLACE_GAP)
        .items_center()
        .child(col().w(0.0).grow(PROJECT_SHARE).min_w(0.0).child(label("Project", t.second)))
        .child(col().w(0.0).grow(1.0).min_w(0.0).child(label("Work account", t.second)))
        .child(col().w(0.0).grow(1.0).min_w(0.0).child(label("Code account", t.second)));
    if with_confirm {
        header = header.child(row().w(CONFIRM_W));
    }
    header = header.child(row().w(REMOVE_W));
    out = out.child(header);
    for place in &s.keyring.book.places {
        let id = format!("{}/{}", place.org, place.project);
        let (org, project, same) = (place.org.clone(), place.project.clone(), place.clone());
        let mut line = row()
            .w_full()
            .min_h(36.0)
            .gap(PLACE_GAP)
            .items_center()
            .child(
                col()
                    .w(0.0)
                    .grow(PROJECT_SHARE)
                    .min_w(0.0)
                    .child(words(place_name(&place.org, &place.project), body_style(), t.ink).truncate()),
            )
            .child(col().w(0.0).grow(1.0).min_w(0.0).child(route_picker(s, k, place, false, layer)))
            .child(col().w(0.0).grow(1.0).min_w(0.0).child(route_picker(s, k, place, true, layer)));
        if with_confirm {
            line = line.child(row().w(CONFIRM_W).justify_end().children((!place.confirmed).then(|| {
                pill(k, "Confirm", Look::Quiet)
                    .disabled(busy(s))
                    .help("The app suggested these accounts")
                    .on_press(move |s: &mut App, tx: &mut Tx| s.route(same.clone(), tx))
                    .build(k)
                    .key(format!("confirm-{id}"))
                    .label(format!("Confirm the accounts of {}", place.project))
            })));
        }
        let line = line.child(row().w(REMOVE_W).justify_end().child(quiet_danger(
            k,
            "Remove",
            format!("drop-{id}"),
            format!("Remove project {}", place.project),
            busy(s),
            move |s: &mut App, tx: &mut Tx| s.drop_place(&org, &project, tx),
        )));
        out = out.child(rule(k)).child(line);
    }
    out
}

pub(crate) fn list(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let mut body = col().w_full().px(space::XL).pt(space::SM).pb(space::MD).gap(space::MD).children(trouble(s, k));
    if !s.keyring.notes.is_empty() {
        let mut notes = card(k).key("accounts-notes").px(space::LG).py(space::MD).gap(space::SM).child(
            row()
                .w_full()
                .gap(space::MD)
                .items_center()
                .child(section_title("Import notes", t.ink).role("heading"))
                .child(row().grow(1.0))
                .child(pill(k, "Close", Look::Quiet).on_press(|s: &mut App| s.keyring.notes.clear()).build(k).key("accounts-notes-close")),
        );
        for line in &s.keyring.notes {
            notes = notes.child(words(line.clone(), body_style(), t.ink).wrap());
        }
        body = body.child(notes);
    }
    let holders = &s.keyring.book.holders;
    if holders.is_empty() {
        if busy(s) {
            body = body
                .child(words("Reading the saved accounts", item_title_style(), t.ink).key("accounts-loading"))
                .child(note(k, "The accounts show when the credential store answers."));
        } else {
            body = body
                .child(words("No account is saved.", item_title_style(), t.ink))
                .child(note(k, "Add an account to read your work items and pull requests."));
        }
    }
    if !s.keyring.book.places.is_empty() {
        body = body.child(section_title("Projects", t.ink).role("heading")).child(places(s, k, layer));
    }
    if !holders.is_empty() {
        let tokens = if mixed(s) { "Tokens" } else { "PATs" };
        let title = if mixed(s) { "Accounts and tokens" } else { "Accounts and PATs" };
        body = body.child(section_title(title, t.ink).role("heading")).child(ledger(s, k, holders));
        body = body
            .child(note(k, format!("Write scopes are not tested, because a test needs a write. {tokens} are in the {} only.", vault())));
    }
    col().key("accounts-list").w_full().grow(1.0).min_h(0.0).scroll(rune::ScrollSpec { stick_bottom: false }).child(body)
}

fn step_list(k: &Kit, flow: &Flow) -> El {
    let t = tone(k.dark);
    let now = flow.at();
    let mut out = col()
        .key("flow-steps")
        .w(220.0)
        .h_full()
        .px(space::XL)
        .py(space::XL)
        .gap(space::XXS)
        .border_sides([0.0, 1.0, 0.0, 0.0], t.hairline);
    for (i, step) in flow.steps().iter().enumerate() {
        let ink = if i == now { t.ink } else { t.second };
        let mut line = row()
            .w_full()
            .h(30.0)
            .px(space::MD)
            .gap(space::DENSE)
            .items_center()
            .child(words(format!("{}", i + 1), data_style(), if i == now { t.ink } else { t.second }))
            .child(words(step.name(flow.provider), body_style(), ink));
        if i == now {
            line = line.fill(t.chosen).radius(corner::ROW);
        }
        if i < now {
            line = line.child(row().grow(1.0)).child(words("Done", body_style(), t.active));
        }
        out = out.child(line);
    }
    out
}

pub(crate) fn flow_view(s: &App, k: &Kit, flow: &Flow, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let content = match flow.step {
        Step::Address => address(s, k, flow, layer),
        Step::Scopes => scopes(s, k, flow),
        Step::Token => token(s, k, flow),
        Step::Access => access(s, k, flow),
        Step::Projects => projects(s, k, flow),
        Step::Summary => summary(s, k, flow, layer),
    };
    let title = match (flow.goal, &flow.account) {
        (Goal::Replace, Some(account)) if flow.provider == Provider::AzureDevOps => {
            format!("Replace the PAT of {account} on {}", flow.org)
        }
        (Goal::Replace, Some(account)) => format!("Replace the token of {account} on {}", site(&flow.org)),
        (Goal::Project, Some(account)) => format!("Add a project for {account} on {}", flow.org),
        _ => "Add an account or a project".to_owned(),
    };
    let body = col()
        .w_full()
        .max_w(760.0)
        .px(space::XL)
        .py(space::XL)
        .gap(space::XL)
        .child(words(title, item_title_style(), t.ink).key("flow-title").role("heading").wrap())
        .children(trouble(s, k))
        .child(content);
    let page =
        row().w_full().grow(1.0).min_h(0.0).child(step_list(k, flow)).child(
            col().key("flow-body").w(0.0).grow(1.0).min_w(0.0).h_full().scroll(rune::ScrollSpec { stick_bottom: false }).child(body),
        );
    let blocked = s.flow_blocked();
    let verifying = matches!(s.keyring.waiting, Some((_, Wait::Verify)));
    let locked = busy(s) && !verifying;
    let next = match flow.step {
        Step::Address if flow.uses_saved_pat() => "Verify",
        Step::Token => "Verify",
        Step::Summary => "Save",
        _ => "Next",
    };
    let progress = match blocked {
        Some(text) if busy(s) => row()
            .gap(space::SM)
            .items_center()
            .child(dot(t.marker))
            .child(words(text, body_style(), t.second).key("flow-blocked").truncate()),
        Some(text) => row().child(words(text, body_style(), t.second).key("flow-blocked").truncate()),
        None => row(),
    };
    let foot = row()
        .w_full()
        .h(48.0)
        .px(space::XL)
        .gap(space::MD)
        .items_center()
        .border_sides([1.0, 0.0, 0.0, 0.0], t.hairline)
        .child(row().w(0.0).grow(1.0).min_w(0.0).items_center().child(progress))
        .child(
            pill(k, "Cancel", Look::Quiet)
                .disabled(locked)
                .on_press(|s: &mut App, tx: &mut Tx| s.cancel_flow(tx))
                .build(k)
                .key("flow-cancel"),
        )
        .children((flow.at() > 0).then(|| {
            let back = crate::widgets::controls::icon_pill(k, &crate::widgets::icons::BACK, "Back", "Previous step")
                .key("flow-back")
                .aria_disabled(locked);
            if locked { back } else { back.on_press(|s: &mut App, tx: &mut Tx| s.flow_back(tx)) }
        }))
        .child(never_enter(
            pill(k, &format!("{next}  {}", send_key()), if blocked.is_some() { Look::Outline } else { Look::Primary })
                .disabled(blocked.is_some())
                .on_press(|s: &mut App, tx: &mut Tx| s.flow_next(tx))
                .build(k)
                .key("flow-next"),
        ));
    col().key("flow").w_full().grow(1.0).min_h(0.0).child(page).child(foot)
}

fn address(s: &App, k: &Kit, flow: &Flow, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let (provider, says) = (flow.provider, service_words::address(flow.provider));
    let services = segmented(
        k,
        "flow-service",
        &[
            (Provider::AzureDevOps.name(), "flow-service-azure-devops"),
            (Provider::GitHub.name(), "flow-service-github"),
            (Provider::GitLab.name(), "flow-service-gitlab"),
            (Provider::Jira.name(), "flow-service-jira"),
        ],
        Provider::ALL.iter().position(|p| *p == provider).unwrap_or(0),
        Some(440.0),
        |s: &mut App, i, tx: &mut Tx| s.choose_service(Provider::ALL[i], tx),
    );
    let input = TextInput::new(&flow.address)
        .plain()
        .width(None)
        .label(says.label)
        .placeholder(says.example)
        .on_edit_opt(|s: &mut App| s.keyring.flow.as_mut().map(|f| &mut f.address))
        .on_change(|s: &mut App, _| s.flow_address_typed())
        .on_submit(|s: &mut App, tx: &mut Tx| s.flow_next(tx))
        .build(k)
        .key("flow-address");
    let mut out = col()
        .w_full()
        .gap(space::LG)
        .child(label("Service", t.second))
        .child(services)
        .child(label(says.label, t.second))
        .child(field(k, flow.address.focused, input))
        .child(note(k, says.note));
    match flow.parsed() {
        _ if flow.address.text.trim().is_empty() => {}
        Err(error) => out = out.child(words(error, body_style(), t.danger).key("flow-address-error").wrap()),
        Ok(spot) => {
            let read = match provider {
                Provider::AzureDevOps if spot.project.is_empty() => format!("Organization {}", spot.org),
                Provider::AzureDevOps => format!("Organization {}, project {}", spot.org, spot.project),
                _ => format!("{} {} on {}", space_name(provider), org_name(&spot.org), site(&spot.org)),
            };
            out = out.child(words(read, body_long_style(), t.ink).key("flow-parsed").wrap());
            let known = s.keyring.book.accounts_for(&spot.org);
            if !known.is_empty() {
                let token = provider.token_name();
                let fresh = "A new account".to_owned();
                let caption = flow.account.as_ref().map_or(fresh.clone(), |a| format!("{a}, with its saved {token}"));
                let open = s.keyring.menu.as_deref() == Some("flow-account");
                let trigger = boxed(
                    k,
                    open,
                    row()
                        .key("flow-account")
                        .h(30.0)
                        .w_full()
                        .max_w(420.0)
                        .px(space::MD)
                        .gap(space::SM)
                        .items_center()
                        .hover_fill(t.ink.alpha(0.06))
                        .role("button")
                        .label(format!("Account: {caption}"))
                        .focusable(true)
                        .expanded(open)
                        .on_press(move |s: &mut App| s.keyring.menu = (!open).then(|| "flow-account".to_owned()))
                        .child(words(caption, body_style(), t.ink).truncate())
                        .child(chevron(t.second)),
                );
                let mut menu = Menu::new("flow-account-menu").trigger(trigger).open(open).on_close(|s: &mut App| s.keyring.menu = None);
                if open {
                    for (i, option) in [None].into_iter().chain(known.into_iter().map(Some)).enumerate() {
                        let name = option.as_ref().map_or(fresh.clone(), |a| format!("{a}, with its saved {token}"));
                        menu = menu.item(
                            MenuItem::new(name)
                                .key(format!("flow-account-{i}"))
                                .checked(option == flow.account)
                                .on_select_tx(move |s: &mut App, _: &mut Tx| s.choose_flow_account(option.clone())),
                        );
                    }
                }
                out = out.child(label("Account", t.second)).child(row().w_full().child(menu.build(k, layer)));
                if provider != Provider::AzureDevOps && flow.account.is_some() {
                    out = out.child(note(k, "You do not need a new token. The app tests if the saved one can read this address."));
                }
            }
        }
    }
    if s.keyring.can_import && provider == Provider::AzureDevOps {
        out = out.child(rule(k)).child(words(format!("Or import the PATs that {} already has", machine()), body_long_style(), t.ink)).child(note(
            k,
            "The app reads ~/.config/xp-kb/ado-credentials.json once, tests each PAT with read-only calls and saves it in the credential store of the system. It does not change the file.",
        ));
        out = out.child(
            row().child(
                pill(k, "Import old PATs", Look::Quiet)
                    .disabled(busy(s))
                    .on_press(|s: &mut App, tx: &mut Tx| s.import_old(tx))
                    .build(k)
                    .key("flow-import"),
            ),
        );
    }
    out
}

fn scopes(s: &App, k: &Kit, flow: &Flow) -> El {
    let t = tone(k.dark);
    let select_w = if flow.provider == Provider::AzureDevOps { 96.0 } else { 120.0 };
    let mut table = col().w_full().child(
        row()
            .w_full()
            .h(24.0)
            .gap(space::LG)
            .items_center()
            .child(col().w(0.0).grow(1.0).min_w(0.0).child(label("Scope", t.second)))
            .child(col().w(select_w).min_w(0.0).child(label("Select", t.second)))
            .child(col().w(0.0).grow(1.4).min_w(0.0).child(label("Used for", t.second))),
    );
    for &(scope, access, reason) in token_scopes(flow.provider) {
        table = table.child(rule(k)).child(
            row()
                .w_full()
                .min_h(28.0)
                .gap(space::LG)
                .items_center()
                .child(col().w(0.0).grow(1.0).min_w(0.0).child(words(scope, body_style(), t.ink).truncate()))
                .child(col().w(select_w).min_w(0.0).child(words(access, body_style(), t.ink).truncate()))
                .child(col().w(0.0).grow(1.4).min_w(0.0).child(words(reason, body_style(), t.second).wrap())),
        );
    }
    let who = flow.account.as_ref().map(|a| format!("Sign in to {} as {a}. ", flow.provider.name())).unwrap_or_default();
    let (make, hint) = token_steps(&flow.org);
    let others = flow.account.as_ref().map(|a| sharers(s, &flow.org, a)).unwrap_or_default();
    col()
        .w_full()
        .gap(space::LG)
        .child(words(format!("{who}{make}"), body_long_style(), t.ink).wrap())
        .child(table)
        .children((!others.is_empty()).then(|| {
            let line = format!("The new token replaces the token of {} too, so it must be able to read them all.", and_list(&others));
            words(line, body_long_style(), t.ink).key("flow-sharers").wrap()
        }))
        .child(note(k, hint))
        .child(
            row().gap(space::LG).items_center().child(
                pill(k, "Open token page", Look::Quiet)
                    .on_press(|s: &mut App, tx: &mut Tx| s.open_token_page(tx))
                    .build(k)
                    .key("flow-open-page"),
            ),
        )
        .child(words(token_page(&flow.org), body_style(), t.second).key("flow-page").wrap())
}

/// The other places that use the token of this account.
fn sharers(s: &App, org: &str, account: &str) -> Vec<String> {
    s.keyring.book.sharers(org, account).iter().map(|h| place_name(&h.org, "")).collect()
}

fn token(s: &App, k: &Kit, flow: &Flow) -> El {
    let t = tone(k.dark);
    let token = flow.provider.token_name();
    let title = if flow.provider == Provider::Jira { "API token" } else { "Personal access token" };
    let secret = secret_input(&flow.token, body_style())
        .key("flow-token")
        .w_full()
        .h(30.0)
        .px(space::MD)
        .py(5.0)
        .color(t.ink)
        .label(title)
        .placeholder(format!("Paste the {token}"), t.second)
        .on_secret_edit_opt(|s: &mut App| s.keyring.flow.as_mut().map(|f| &mut f.token))
        .on_submit(|s: &mut App, tx: &mut Tx| s.flow_next(tx));
    let expires = TextInput::new(&flow.expires)
        .plain()
        .width(None)
        .label("Expiry date, optional")
        .placeholder("2027-03-31, 31/3 or +90")
        .on_edit_opt(|s: &mut App| s.keyring.flow.as_mut().map(|f| &mut f.expires))
        .on_submit(|s: &mut App, tx: &mut Tx| s.flow_next(tx))
        .build(k)
        .key("flow-expires");
    let read = match s.flow_expiry() {
        Err(error) => words(error, body_style(), t.danger),
        Ok(Some(day)) => words(format!("The {token} expires on {day}. The app warns you {WARN_DAYS} days before.",), body_style(), t.ink),
        Ok(None) => words(format!("Without a date the app cannot warn you before the {token} expires."), body_style(), t.second),
    };
    let email = flow.needs_email().then(|| {
        let input = TextInput::new(&flow.email)
            .plain()
            .width(None)
            .label("Email of the Atlassian account")
            .placeholder("you@example.com")
            .on_edit_opt(|s: &mut App| s.keyring.flow.as_mut().map(|f| &mut f.email))
            .on_submit(|_: &mut App, tx: &mut Tx| tx.focus("flow-token", false))
            .build(k)
            .key("flow-email");
        col()
            .w_full()
            .gap(space::LG)
            .child(label("Email of the Atlassian account", t.second))
            .child(field(k, flow.email.focused, input))
            .child(note(k, "Jira signs in with the email and the token together."))
    });
    let who = flow.account.as_ref().map(|a| format!(" It must belong to {a}.")).unwrap_or_default();
    col()
        .w_full()
        .gap(space::LG)
        .children(email)
        .child(label(title, t.second))
        .child(field(k, flow.token.is_focused(), secret))
        .child(note(k, format!("The app sends the {token} to {} only and keeps it in the {} only.{who}", site(&flow.org), vault())))
        .child(label("Expiry date, optional", t.second))
        .child(field(k, flow.expires.focused, expires))
        .child(read.key("flow-expiry").wrap())
        .child(
            row().child(
                pill(k, "Open token page", Look::Quiet)
                    .on_press(|s: &mut App, tx: &mut Tx| s.open_token_page(tx))
                    .build(k)
                    .key("flow-open-page"),
            ),
        )
}

pub(crate) fn access(s: &App, k: &Kit, flow: &Flow) -> El {
    let t = tone(k.dark);
    let Some(verdict) = &flow.verdict else {
        return col();
    };
    let (azure, token) = (flow.provider == Provider::AzureDevOps, flow.provider.token_name());
    let mut out = col()
        .w_full()
        .gap(space::LG)
        .child(label(format!("This {token} belongs to"), t.second))
        .child(
            row()
                .key("flow-identity")
                .gap(space::MD)
                .items_center()
                .child(avatar_at(s, k, &verdict.account, 28.0))
                .child(words(verdict.account.clone(), item_title_style(), t.ink).w(0.0).grow(1.0).min_w(0.0).wrap()),
        )
        .child(note(
            k,
            format!(
                "{} on {}. If this is the wrong account, go back and paste another {token}.",
                verdict.display_name,
                org_name(&verdict.org)
            ),
        ));
    let mut table = col().key("flow-access").w_full().child(heads(k, &[("Scope", 260.0), ("Result", CELL_W)]));
    let mut line = |name: String, finding: &Finding| {
        let mut block = col().w_full().py(space::MD).gap(space::SM).child(
            row()
                .w_full()
                .h(20.0)
                .gap(space::LG)
                .items_center()
                .child(cell(words(name, body_style(), t.ink).truncate(), 260.0))
                .child(cell(reach(k, finding), CELL_W)),
        );
        if !finding.note.is_empty() {
            block = block.child(words(finding.note.clone(), body_style(), t.second).wrap());
        }
        let old = std::mem::replace(&mut table, col());
        table = old.child(rule(k)).child(block);
    };
    if azure {
        line("Identity (read)".into(), &Finding::reads());
        line("Project and Team (read)".into(), &verdict.listing);
    }
    for access in &verdict.access {
        let place = if access.project.is_empty() { String::new() } else { format!(" in {}", access.project) };
        for (name, finding) in results(flow.provider, access) {
            line(format!("{name} (read){place}"), finding);
        }
    }
    if azure {
        line("Work Items (write)".into(), &Finding::untested(""));
        line("Code (write)".into(), &Finding::untested("A test needs a write, so the app does not test the write scopes."));
    } else {
        line("Write".into(), &Finding::untested("A test needs a write, so the app does not test it."));
    }
    out = out.child(table);
    let (org, account) = (&verdict.org, &verdict.account);
    if flow.goal == Goal::New && flow.account.is_none() {
        let here = s.keyring.book.holder(org, account).is_some();
        let others = sharers(s, org, account);
        let line = match (here, others.is_empty()) {
            (_, false) => {
                format!("{account} already has a token on {}. Save replaces it, for {} too.", site(org), and_list(&others))
            }
            (true, true) => format!("{account} already has a {token} for {}. Save replaces it.", org_name(org)),
            (false, true) => String::new(),
        };
        out = out.children((!line.is_empty()).then(|| words(line, body_long_style(), t.ink).key("flow-replaces").wrap()));
    }
    out
}

pub(crate) fn projects(s: &App, k: &Kit, flow: &Flow) -> El {
    let t = tone(k.dark);
    let words_typed = flow.find.text.trim().to_lowercase();
    let input = TextInput::new(&flow.find)
        .plain()
        .width(None)
        .label("Find or type a project")
        .placeholder("Find a project, or type its name")
        .on_edit_opt(|s: &mut App| s.keyring.flow.as_mut().map(|f| &mut f.find))
        .on_key_preview(App::on_confirm_key)
        .on_submit(|s: &mut App, _: &mut Tx| s.add_typed_project())
        .build(k)
        .key("flow-find");
    let listed: &[String] = flow.verdict.as_ref().map(|v| v.projects.as_slice()).unwrap_or_default();
    let has = |all: &[String], name: &str| all.iter().any(|p| p.eq_ignore_ascii_case(name));
    let mut names: Vec<&String> = flow.picked.iter().filter(|p| !has(listed, p)).collect();
    names.extend(listed);
    let mut out =
        col().w_full().gap(space::LG).child(label("Projects to show in the app", t.second)).child(field(k, flow.find.focused, input));
    if let Some(verdict) = &flow.verdict
        && !verdict.listing.ok()
    {
        out = out
            .child(words("The PAT cannot list the projects. Type each project name.", body_long_style(), t.ink).key("flow-no-list").wrap())
            .child(note(k, verdict.listing.note.clone()));
    }
    if let Some(name) = s.typed_project() {
        out = out.child(
            row().child(
                crate::widgets::controls::pill(k, &format!("Add {name}"), Look::Quiet)
                    .on_press(|s: &mut App| s.add_typed_project())
                    .build(k)
                    .key("flow-add-typed"),
            ),
        );
    }
    let mut rows = col().key("flow-projects").w_full();
    let saved = flow.account.as_ref().and_then(|a| s.keyring.book.holder(&flow.org, a));
    for name in names.into_iter().filter(|n| n.to_lowercase().contains(&words_typed)) {
        let chosen = has(&flow.picked, name);
        let pick = name.clone();
        let there = saved.is_some_and(|h| h.on(name).is_some());
        let caption = if there { format!("{name} (already added)") } else { name.clone() };
        rows = rows
            .child(rule(k))
            .child(check_row(k, format!("pick-{name}"), caption, chosen, move |s: &mut App, _: &mut Tx| s.pick_project(&pick)));
    }
    out.child(rows)
}

fn summary(s: &App, k: &Kit, flow: &Flow, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let Some(verdict) = &flow.verdict else {
        return col();
    };
    let azure = flow.provider == Provider::AzureDevOps;
    let expires = match (flow.uses_saved_pat(), s.flow_expiry()) {
        (true, _) => format!("The saved {} stays", flow.provider.token_name()),
        (false, Ok(Some(day))) => day.to_string(),
        _ => "Not set".to_owned(),
    };
    let storage = if s.mode == Mode::Demo { "Demo: nowhere".to_owned() } else { vault().to_owned() };
    let mut out = col().key("flow-summary").w_full().gap(space::LG).child(
        col()
            .w_full()
            .child(
                row()
                    .w_full()
                    .min_h(FACT_ROW_H)
                    .gap(FACT_GAP)
                    .items_center()
                    .child(row().w(FACT_LABEL_W).child(label("Account", t.second)))
                    .child(
                        row()
                            .w(0.0)
                            .grow(1.0)
                            .min_w(0.0)
                            .gap(space::SM)
                            .items_center()
                            .child(avatar_at(s, k, &verdict.account, 22.0))
                            .child(words(verdict.account.clone(), body_style(), t.ink)),
                    ),
            )
            .children((!azure).then(|| fact(k, "Service", words(site(&verdict.org).to_owned(), body_style(), t.ink).wrap())))
            .child(fact(k, space_name(flow.provider), words(org_name(&verdict.org).to_owned(), body_style(), t.ink).wrap()))
            .child(fact(k, if azure { "PAT expiry" } else { "Token expiry" }, words(expires, body_style(), t.ink).wrap()))
            .child(fact(k, if azure { "PAT storage" } else { "Token storage" }, words(storage, body_style(), t.ink).wrap())),
    );
    let mut table = col().w_full().child(
        row()
            .w_full()
            .h(24.0)
            .gap(space::LG)
            .items_center()
            .child(col().w(0.0).grow(0.8).min_w(0.0).child(label("Project", t.second)))
            .child(col().w(0.0).grow(1.0).min_w(0.0).child(label("Work account", t.second)))
            .child(col().w(0.0).grow(1.0).min_w(0.0).child(label("Code account", t.second))),
    );
    for place in &flow.places {
        let access = verdict.access.iter().find(|a| a.project.eq_ignore_ascii_case(&place.project));
        let mut block = col().w_full().py(space::SM).gap(space::SM).child(
            row()
                .w_full()
                .gap(space::LG)
                .items_center()
                .child(col().w(0.0).grow(0.8).min_w(0.0).child(words(place.project.clone(), body_style(), t.ink).truncate()))
                .child(col().w(0.0).grow(1.0).min_w(0.0).child(route_picker(s, k, place, false, layer)))
                .child(col().w(0.0).grow(1.0).min_w(0.0).child(route_picker(s, k, place, true, layer))),
        );
        for (name, finding) in access.iter().flat_map(|a| results(flow.provider, a)).filter(|(_, f)| !f.ok()) {
            block = block.child(words(format!("{name}: {}", finding.note), body_style(), t.second).wrap());
        }
        table = table.child(rule(k)).child(block);
    }
    out = out.child(table).child(note(k, "The app suggests the accounts from the test. Change them here if needed. Save confirms them."));
    out
}
