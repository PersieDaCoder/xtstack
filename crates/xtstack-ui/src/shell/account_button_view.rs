use rune::{El, Tx, row};

use xtstack_core::connectors::provider::{Provider, org_name};

use crate::accounts::accounts_state::left_text;
use crate::app::{App, Screen};
use xtstack_kit::controls;
use xtstack_kit::controls::words;
use xtstack_kit::theme::{corner, space, tone};
use xtstack_kit::type_styles::body_style;

fn account_info(s: &App) -> (String, Option<String>, Option<String>, String) {
    let account = match s.screen {
        Screen::Work | Screen::Item | Screen::Sprint | Screen::Query => {
            s.selected_index().map(|i| (s.items[i].account.clone(), s.items[i].org.clone()))
        }
        _ => s.open_pr.as_ref().filter(|_| s.screen == Screen::PrReview).map(|p| (p.account.clone(), p.org.clone())),
    };
    let avatar = account.as_ref().map(|(account, _)| account.clone());
    let who = match account {
        Some((account, org)) => format!("{account} on {}", org_name(&org)),
        None => match s.accounts.len() {
            0 => "No account".into(),
            1 => "1 account".into(),
            n => format!("{n} accounts"),
        },
    };
    let expiring = s.expiring();
    let (one, many) = match expiring.iter().all(|(h, _)| Provider::of(&h.org) == Provider::AzureDevOps) {
        true => ("PAT", "PATs"),
        false => ("Token", "tokens"),
    };
    let warning = expiring.first().map(|(_, days)| match expiring.len() {
        1 => format!("{one} {}", left_text(*days)),
        n => format!("{n} {many}: first {}", left_text(*days)),
    });
    let spoken = warning.as_ref().map(|w| format!(", {w}")).unwrap_or_default();
    (who, avatar, warning, spoken)
}

pub(crate) fn account_button(s: &App, k: &xtstack_kit::base::Kit) -> El {
    account_button_limit(s, k, 300.0)
}

pub(crate) fn account_button_limit(s: &App, k: &xtstack_kit::base::Kit, max_w: f32) -> El {
    let t = tone(k.dark);
    let (who, avatar, warning, spoken) = account_info(s);
    let text_w = rune::text::measure(&who, &[], body_style(), None).0.ceil();
    let warn_w = warning.as_ref().map_or(0.0, |w| rune::text::measure(w, &[], body_style(), None).0.ceil() + 6.0);
    let lead_w = if avatar.is_some() { 24.0 } else { 18.0 };
    let width = (lead_w + text_w + warn_w + 12.0).min(max_w);
    let mut button = row()
        .key("account")
        .h(24.0)
        .w(width)
        .px(space::SM)
        .gap(space::SM)
        .min_w(0.0)
        .items_center()
        .radius(corner::ROW)
        .hover_fill(t.ink.alpha(0.06))
        .role("button")
        .label(format!("Accounts: {who}{spoken}"))
        .help("Accounts, tokens and projects")
        .focusable(true)
        .on_press(|s: &mut App, tx: &mut Tx| s.open_accounts(tx));
    button = match avatar {
        Some(name) => button.child(controls::avatar_at(s, k, &name, 22.0)),
        None => button.child(controls::dot(t.second)),
    };
    button
        .child(words(who, body_style(), t.second).w(0.0).grow(1.0).min_w(0.0).truncate())
        .children(warning.map(|w| words(w, body_style(), t.danger).key("pat-warning").truncate()))
}
