use rune::{Color, El, IntoTextStr, Tx, col, row};
use rune_kit::{Dialog, Kit};

use crate::app::App;
use crate::widgets::controls::{Look, check_box, dot, note, pill, words};
use crate::widgets::theme::{corner, space, tone};
use crate::widgets::type_styles::{body_style, data_style, item_title_style};
use crate::work_items::work_filter_view::quiet_action;
use crate::work_items::work_list_state::Facet;

pub fn no_account(k: &Kit) -> El {
    empty(k, "No account is on", "Add an account, or enable a saved one.")
        .child(pill(k, "Open accounts", Look::Quiet).on_press(|s: &mut App, tx: &mut Tx| s.open_accounts(tx)).build(k).key("open-accounts"))
}

pub fn empty(k: &Kit, title: impl IntoTextStr, hint: impl IntoTextStr) -> El {
    let t = tone(k.dark);
    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .items_center()
        .justify_center()
        .gap(space::MD)
        .child(words(title, item_title_style(), t.ink))
        .child(note(k, hint))
}

pub fn trouble_line(s: &App, k: &Kit) -> Option<El> {
    let t = tone(k.dark);
    let troubles = s.troubles();
    let first = troubles.iter().find(|t| t.red).or(troubles.first())?;
    let line = if troubles.len() == 1 { first.line.clone() } else { format!("{} errors. {}", troubles.len(), first.line) };
    let ink = if first.red { t.danger } else { t.second };
    Some(
        row()
            .key("sync-errors")
            .w(0.0)
            .grow(1.0)
            .min_w(0.0)
            .h_full()
            .gap(space::SM)
            .items_center()
            .role("button")
            .label(line.clone())
            .help("Show the errors")
            .focusable(true)
            .hover_fill(t.ink.alpha(0.06))
            .on_press(|s: &mut App| s.show_errors = true)
            .child(dot(ink))
            .child(words(line, body_style(), ink).w(0.0).grow(1.0).min_w(0.0).truncate()),
    )
}

pub(crate) fn sync(s: &App, k: &Kit, width: f32) -> El {
    let t = tone(k.dark);
    let mut bar = row()
        .key("sync")
        .w_full()
        .h(32.0)
        .px(space::XL)
        .gap(space::LG)
        .items_center()
        .fill(t.panel)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.hairline);
    let mut orgs = s.choices(Facet::Org);
    if width < 760.0 && orgs.len() > 1 {
        bar = bar.child(row().gap(space::SM).items_center().child(dot(t.active_dot)).child(words(
            format!("{} orgs loaded", orgs.len()),
            data_style(),
            t.second,
        )));
        orgs.clear();
    }
    for org in orgs {
        bar = bar.child(row().gap(space::SM).items_center().child(dot(t.active_dot)).child(words(
            s.loaded_line(&org),
            data_style(),
            t.second,
        )));
    }
    bar = bar.child(trouble_line(s, k).unwrap_or_else(|| row().grow(1.0)));
    if !s.troubles().is_empty() {
        let retry = quiet_action(k, if s.refreshing { "Reading" } else { "Retry" }).help("Read the work items again").key("sync-retry");
        let retry = if s.refreshing { retry } else { retry.on_press(|s: &mut App| s.sync_now()) };
        bar = bar.child(retry);
    }
    if let Some(active) = &s.work_filter.active {
        bar = bar.child(words(format!("Filter: {active}"), data_style(), t.ink).key("task-filter-summary").truncate());
    }
    if s.ignores_filters() {
        bar = bar.child(words("Filters ignored for this ID", data_style(), t.ink).key("filters-ignored"));
    }
    let edited = s.edited_keys().len();
    if edited > 0 {
        let caption = if edited == 1 { "1 item with unsent changes".to_owned() } else { format!("{edited} items with unsent changes") };
        bar = bar.child(
            row()
                .key("show-unsent")
                .h(24.0)
                .px(space::SM)
                .gap(space::SM)
                .items_center()
                .radius(corner::ROW)
                .fill(if s.only_edited { t.chosen } else { Color::TRANSPARENT })
                .hover_fill(t.ink.alpha(0.06))
                .role("checkbox")
                .checked(s.only_edited)
                .label(caption.clone())
                .help("Show only the items with unsent changes")
                .focusable(true)
                .on_press(|s: &mut App| s.show_edited())
                .child(check_box(k, s.only_edited, true))
                .child(words(caption, body_style(), t.ink)),
        );
    }
    if s.synced.is_some() {
        let line = match (&s.stale_at, s.refreshing) {
            (Some(saved), true) => Some(format!("Saved list from {saved}. Reading")),
            (Some(saved), false) => Some(format!("Saved list from {saved}")),
            (None, true) => Some("Reading".to_owned()),
            (None, false) => None,
        };
        if let Some(line) = line {
            bar = bar.child(words(line, data_style(), if s.stale_at.is_some() { t.ink } else { t.second }).key("synced"));
        }
    }
    bar.child(words(format!("{} of {}", s.visible.len(), s.in_scope), data_style(), t.second))
}

pub fn errors_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    if !s.show_errors {
        return;
    }
    let t = tone(k.dark);
    let mut body = col().key("errors-body").w_full().px(space::XXL).pb(space::XXL);
    for (i, trouble) in s.troubles().into_iter().enumerate() {
        let ink = if trouble.red { t.danger } else { t.ink };
        let mut head = row()
            .w_full()
            .gap(space::MD)
            .items_center()
            .child(dot(if trouble.red { t.danger } else { t.second }))
            .child(words(trouble.line, body_style(), ink).w(0.0).grow(1.0).min_w(0.0).wrap().selectable(true));
        if !trouble.org.is_empty() {
            let org = trouble.org.clone();
            head = head.child(
                pill(k, "Open token page", Look::Quiet)
                    .on_press(move |s: &mut App, tx: &mut Tx| s.browse_tokens(&org, tx))
                    .build(k)
                    .key(format!("error-token-{i}")),
            );
        }
        head = head.child(
            pill(k, if s.refreshing { "Reading" } else { "Retry" }, Look::Quiet)
                .disabled(s.refreshing)
                .on_press(|s: &mut App| s.sync_now())
                .build(k)
                .key(format!("error-retry-{i}")),
        );
        let mut entry = col()
            .key(format!("error-{i}"))
            .w_full()
            .py(space::MD)
            .gap(space::XS)
            .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
            .child(head);
        if !trouble.org.is_empty() {
            let last = s.last_read(&trouble.org).map_or("No complete read yet.".to_owned(), |at| format!("Last complete read: {at}."));
            entry = entry.child(words(last, body_style(), t.second).key(format!("error-last-{i}")));
        }
        for detail in trouble.details {
            entry = entry.child(words(detail, body_style(), t.second).wrap().selectable(true));
        }
        body = body.child(entry);
    }
    let foot = row()
        .w_full()
        .child(row().grow(1.0))
        .child(pill(k, "Close", Look::Outline).on_press(|s: &mut App| s.show_errors = false).build(k).key("errors-close"));
    Dialog::new("errors", "Connection errors")
        .open(true)
        .width(640.0)
        .fit()
        .body_scrollable(true)
        .child(body)
        .footer(foot)
        .on_close(|s: &mut App| s.show_errors = false)
        .build(k, layer);
}
