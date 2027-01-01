use rune::{El, Tx, col, icon, row};
use xtstack_core::model::PrStatus;
use xtstack_kit::base::Kit;
use xtstack_kit::base::diff::DiffMode;

use crate::app::{App, vote_label};
use crate::pull_requests::pr_files_view::{compare_bar, diff, tree};
use crate::pull_requests::pr_page_state::PrPage;
use crate::pull_requests::pr_vote_view::vote_menu;
use crate::pull_requests::{pr_activity_view, pr_overview_view};
use crate::shell::split_panes_state::Pane;
use crate::shell::urls::repo_name;
use crate::widgets::split_panes;
use xtstack_kit::buttons::{primary_or_outline, quiet};
use xtstack_kit::controls::{
    Look, PrPhase, avatar_at, callout, chip, icon_pill, page_tab, pill, pr_badge, rule, segmented, send_key, words,
};
use xtstack_kit::surfaces::empty;
use xtstack_kit::theme::{PAGE_TAB_GAP, Role, space, tone};
use xtstack_kit::type_styles::{
    body_small_style, body_style, data_style, item_title_style, pr_route_narrow_style, pr_route_style, pr_title_narrow_style,
    pr_title_style,
};

/// Tabs for the pull request pages. The keys stay `pr-page` and `page-*`; each tab is a real
/// focusable `tab` with `aria-selected`, so keyboard and assistive tech keep working.
fn page_tabs(s: &App, k: &Kit) -> El {
    let pages = [
        (PrPage::Overview, "Overview", "page-overview", None),
        (PrPage::Files, "Files", "page-files", s.detail.as_ref().map(|d| d.files.len())),
        (PrPage::Activity, "Activity", "page-activity", s.pulls.overview.as_ref().map(|o| o.iterations.len())),
    ];
    let mut out = row().key("pr-page").role("tablist").h(30.0).gap(PAGE_TAB_GAP).items_end();
    for (page, name, key, count) in pages {
        let on = s.pulls.page == page;
        let count = count.filter(|n| *n > 0);
        out = out.child(page_tab(k, key, name, count, on).on_press(move |s: &mut App, _: &mut Tx| s.show_page(page)));
    }
    out
}

pub fn view(s: &App, k: &Kit, window: f32, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let page = col().key("review").w_full().grow(1.0).min_h(0.0).on_layout(move |s: &mut App, _| s.window = window);
    let Some(pr) = &s.open_pr else {
        return page.child(empty(k, "No pull request open", "Open one from the inbox."));
    };
    let files = s.pulls.page == PrPage::Files;
    let pages = page_tabs(s, k);
    let split = s.diff.mode() == DiffMode::Split;
    let modes = segmented(
        k,
        "diff-mode",
        &[("Unified", "mode-unified"), ("Split", "mode-split")],
        usize::from(split),
        Some(if window < 1280.0 { 148.0 } else { 232.0 }),
        |s: &mut App, i, _: &mut Tx| s.set_split(i == 1),
    );
    let narrow = window < 1360.0;
    let conflicts = pr.status == PrStatus::Active
        && match s.pulls.overview.as_ref() {
            Some(o) if !o.merge.is_empty() => o.merge == "conflicts",
            Some(o) => o.pr.conflicts || pr.conflicts,
            None => pr.conflicts,
        };
    let conflict_files = s.pulls.overview.as_ref().map_or(0, |o| o.conflicts.total.max(o.conflicts.files.len() as u32));
    let conflict_words = match conflict_files {
        0 => "Merge conflicts".to_owned(),
        1 => "Merge conflicts \u{00B7} 1 file".to_owned(),
        n => format!("Merge conflicts \u{00B7} {n} files"),
    };
    let creator =
        s.pulls.overview.as_ref().map(|o| o.creator.name.clone()).filter(|name| !name.is_empty()).unwrap_or_else(|| pr.author.clone());
    let phase = s.pulls.overview.as_ref().map_or_else(
        || PrPhase::of(pr.status, pr.draft, pr.auto_complete),
        |o| PrPhase::of(o.status, o.pr.draft, o.auto_complete.is_some()),
    );
    let meta = row()
        .w_full()
        .min_w(0.0)
        .gap(space::MD)
        .items_center()
        .child(pr_badge(k, phase).key("pr-badge"))
        .child(avatar_at(s, k, &creator, 18.0))
        .child(
            words(format!("{creator} \u{00B7} {}", repo_name(&pr.org, &pr.repo)), body_small_style(), t.second)
                .key("pr-meta")
                .w(0.0)
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        );
    // The route tag and the title share one line.
    let compact_title = window < 1300.0;
    let route_style = if compact_title { pr_route_narrow_style() } else { pr_route_style() };
    let title_style = if compact_title { pr_title_narrow_style() } else { pr_title_style() };
    let heading = row()
        .w_full()
        .min_w(0.0)
        .gap(space::LG)
        .items_baseline()
        .child(words(format!("#{}", pr.id), route_style, t.marker).key("pr-route").shrink_by(0.0))
        .child(words(pr.title.clone(), title_style, t.ink).key("pr-title").w(0.0).grow(1.0).min_w(0.0).truncate().help(pr.title.clone()));
    let mut title = col().w(0.0).grow(1.0).min_w(0.0).gap(space::XXS).child(heading).child(meta).child(
        words(format!("{} \u{2190} {}", pr.target_branch, pr.source_branch), data_style(), t.second).key("pr-branches").wrap_anywhere(),
    );
    if conflicts {
        title = title.child(
            row()
                .key("pr-conflicts")
                .gap(space::SM)
                .items_center()
                .child(icon(&xtstack_kit::icons::WARNING, 13.0).color(t.danger))
                .child(words(conflict_words, body_style(), t.danger)),
        );
    }
    let back = (!s.from_home).then(|| {
        icon_pill(k, &xtstack_kit::icons::BACK, "Inbox", "One step back (Esc)")
            .key("back")
            .on_press(|s: &mut App, tx: &mut Tx| s.go_back(tx))
    });
    let show_files = (files && s.widths.hides(Pane::Files, window))
        .then(|| split_panes::show(k, Pane::Files, format!("{} files", s.diff.files().len())));
    let mode_switch = files.then_some(modes);
    let vote = vote_menu(s, k, 280.0, layer);
    let first = row().w_full().min_w(0.0).gap(space::LG).items_start().children(back.map(|b| row().pt(space::SM).child(b))).child(title);
    // The tabs and the pills beside them share one bottom line. The header pads that line, so
    // nothing touches the hairline under it.
    let controls = row().gap(space::MD).items_center().children(show_files).children(mode_switch).child(vote);
    let mut second = row().w_full().min_h(30.0).flex_wrap().gap(space::MD).items_end().child(pages);
    second = second.child(row().grow(1.0)).child(controls);
    let head = col().key("review-head").w_full().gap(space::XS).px(space::XL).pt(space::DENSE).pb(space::XS).child(first).child(second);
    let body = match s.pulls.page {
        PrPage::Overview => pr_overview_view::overview(s, k, layer),
        PrPage::Activity => pr_activity_view::activity(s, k, layer),
        PrPage::Files if s.pr_loading => empty(k, "Reading the changes", "Large pull requests take longer."),
        PrPage::Files if s.pr_error.is_some() => {
            let error = s.pr_error.as_deref().unwrap_or_default();
            col()
                .w_full()
                .grow(1.0)
                .items_center()
                .justify_center()
                .gap(space::MD)
                .child(words("The changes did not load", item_title_style(), t.ink))
                .child(words(error.to_owned(), body_style(), t.danger).wrap())
                .child(pill(k, "Try again", Look::Outline).on_press(|s: &mut App| s.retry_pr()).build(k).key("pr-retry"))
        }
        PrPage::Files => {
            let span = window - s.rail_w(window);
            let notes = s.detail.iter().flat_map(|d| &d.errors).enumerate().map(|(i, error)| {
                let text = words(error.clone(), body_style(), t.danger).key(format!("pr-error-{i}")).wrap();
                col().w_full().px(space::XL).pt(space::SM).child(callout(k, Role::Red).child(text))
            });
            let split = split_panes::split(
                s,
                k,
                Pane::Files,
                window,
                span,
                diff(s, k),
                tree(s, k, split_panes::shown(s, Pane::Files, window, span)),
            );
            col().key("files-view").w_full().grow(1.0).min_h(0.0).children(notes).child(split)
        }
    };
    let body = match compare_bar(s, k, layer).filter(|_| files) {
        Some(bar) => col().w_full().grow(1.0).min_h(0.0).child(bar).child(body),
        None => body,
    };
    let count = s.drafts.len();
    let summary = format!("{count} draft {} \u{00B7} {}", if count == 1 { "comment" } else { "comments" }, vote_label(s.vote));
    let mut foot = row()
        .key("draft-bar")
        .w_full()
        .h(48.0)
        .px(if narrow { space::LG } else { space::XL })
        .gap(if narrow { space::MD } else { space::LG })
        .items_center()
        .fill(t.panel)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.hairline)
        .child(col().w(0.0).grow(1.0).min_w(0.0).child(words(summary, body_style(), t.ink).key("draft-summary").truncate()));
    if !s.since.is_empty() {
        let count = s.since.len();
        let full = format!("Changed since your review: {count} {}", if count == 1 { "file" } else { "files" });
        foot = foot.child(chip(k, if narrow { format!("{count} changed") } else { full.clone() }).key("since").help(full));
    }
    foot = foot.child(crate::shell::account_button_view::account_button_limit(s, k, if narrow { 150.0 } else { 300.0 }));
    let next = s.near_pr(true).filter(|_| s.submitted.is_some() && s.submitted == s.open_key());
    if next.is_none() && window >= 1300.0 {
        foot = foot.child(words("V read, ] file, T thread, N next, ? keys", body_style(), t.second).key("review-hint"));
    }
    if !s.since.is_empty() {
        foot = foot.child(quiet(k, "show-all", "Show all files", "", |s: &mut App, _| s.show_every_file()));
    }
    if let Some(index) = next {
        let title: String = s.prs[index].title.chars().take(36).collect();
        foot = foot.child(
            xtstack_kit::controls::pill(k, &format!("Next: {title}"), Look::Outline)
                .help("Open the next pull request of the list (N)")
                .on_press(|s: &mut App, tx: &mut Tx| s.step_pr(true, tx))
                .build(k)
                .key("next-pr"),
        );
    }
    let foot = if s.can_write() { foot } else { foot.child(words("This window cannot write.", body_style(), t.second)) };
    let resolve = (pr.status == PrStatus::Active)
        .then(|| pill(k, "Resolve", Look::Outline).on_press(|s: &mut App| s.start_task_here()).build(k).key("task-open"));
    let foot = foot.children(resolve);
    let submit = if narrow { "Submit review".to_owned() } else { format!("Submit review  {}", send_key()) };
    let can_submit = s.can_write() && s.has_review();
    let foot = foot.child(
        primary_or_outline(k, &submit, can_submit)
            .help(format!("Submit your review ({})", send_key()))
            .disabled(!can_submit)
            .on_press(|s: &mut App| s.open_submit())
            .build(k)
            .key("submit-review"),
    );
    page.child(head).child(rule(k)).child(body).child(foot)
}
