use xtstack_core::model::{PrStatus, PullRequest, Vote};
use rune::{El, ScrollSpec, TextStyle, Tx, col, icon, row};
use rune_kit::{Combobox, ComboboxOption, Kit, TextInput};

use crate::app::{App, PR_SEARCH_KEY, TABS, Tab, short_time, vote_label};
use crate::glance::CARD;
use crate::parts::{Look, avatar_at, chevron, dot, field, hint_for, pill, rule, words};
use crate::theme::{BODY, BODY_LONG, BODY_SMALL, DATA, HEADING, SCREEN_TITLE, over, tone};
use crate::work::{empty, no_account, trouble_line};

const ROW_H: f32 = 72.0;
const ALL_REPOS: &str = "\u{0}all-repositories";
const ALL_CREATORS: &str = "\u{0}all-creators";

fn vote_mark_with(k: &Kit, vote: Option<Vote>, text_ink: Option<rune::Color>) -> El {
    let t = tone(k.dark);
    let (mark, ink) = match vote {
        Some(Vote::Approved | Vote::ApprovedWithSuggestions) => (t.active_dot, t.active),
        Some(Vote::Rejected) => (t.danger, t.danger),
        Some(Vote::Waiting) => (t.ink, t.ink),
        _ => (t.second, t.second),
    };
    let name = vote.map_or("Not a reviewer", vote_label);
    row().gap(6.0).items_center().min_w(0.0).child(dot(mark)).child(words(name, BODY, text_ink.unwrap_or(ink)).truncate())
}

pub fn vote_mark(k: &Kit, vote: Option<Vote>) -> El {
    vote_mark_with(k, vote, None)
}

fn updated_label(s: &App, pr: &PullRequest) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
    let when = pr.last_updated();
    let Some(day) = xtstack_core::dates::local_day(when) else {
        return format!("Updated {}", short_time(when));
    };
    let days = s.today.since(day);
    if days <= 0 {
        return "Updated Today".into();
    }
    if days == 1 {
        return "Updated Yesterday".into();
    }
    if days < 7 {
        return format!("Updated {}", DAYS[day.weekday() as usize]);
    }
    let (year, month, date) = day.civil();
    let month = MONTHS.get(month.saturating_sub(1) as usize).copied().unwrap_or("");
    if year == s.today.civil().0 {
        format!("Updated {date:02} {month}")
    } else {
        format!("Updated {date:02} {month} {year}")
    }
}

fn tab_name(tab: Tab) -> &'static str {
    match tab {
        Tab::Mine => "Mine",
        Tab::Active => "Active",
        Tab::Completed => "Completed",
    }
}

fn tab_key(tab: Tab) -> &'static str {
    match tab {
        Tab::Mine => "tab-mine",
        Tab::Active => "tab-active",
        Tab::Completed => "tab-completed",
    }
}

fn tabs(s: &App, k: &Kit) -> El {
    let t = tone(k.dark);
    let mut out = row().key("inbox-tabs").role("tablist").gap(4.0).items_center();
    for tab in TABS {
        let on = s.tab == tab;
        let name = tab_name(tab);
        let count = s.tab_count(tab).to_string();
        let mut cell = row()
            .key(tab_key(tab))
            .h(40.0)
            .px(12.0)
            .gap(6.0)
            .items_center()
            .radius(2.0)
            .hover_fill(t.ink.alpha(0.05))
            .role("tab")
            .label(format!("{name} {count}"))
            .a11y_selected(on)
            .focusable(true)
            .on_press(move |s: &mut App, tx: &mut Tx| {
                s.set_tab(tab);
                s.focus_screen(tx);
            })
            .child(words(name, TextStyle { weight: if on { 500.0 } else { 400.0 }, ..BODY_LONG }, if on { t.ink } else { t.second }))
            .child(words(count, DATA, if on { t.ink } else { t.second }));
        if on {
            cell = cell.border_sides([0.0, 0.0, 2.0, 0.0], t.active);
        }
        out = out.child(cell);
    }
    out
}

fn flag_label(pr: &PullRequest, unsent: usize, news: Option<&'static str>, checks: Option<&'static str>) -> String {
    let mut items = Vec::new();
    if let Some(news) = news {
        items.push(news.to_owned());
    }
    if unsent > 0 {
        items.push(format!("Unsent {unsent}"));
    }
    if let Some(checks) = checks {
        items.push(checks.to_owned());
    }
    match pr.status {
        PrStatus::Completed => items.push("Completed".into()),
        PrStatus::Abandoned => items.push("Abandoned".into()),
        PrStatus::Active => {
            if pr.draft {
                items.push("Draft".into());
            }
            if pr.auto_complete {
                items.push("Auto-complete".into());
            }
            if pr.required {
                items.push("Required".into());
            }
            if pr.conflicts {
                items.push("Conflicts".into());
            }
        }
    }
    items.join(", ")
}

fn threads_indicator(k: &Kit, open: u32, tinted: bool) -> El {
    let t = tone(k.dark);
    let (glyph, text, ink, help) = if open > 0 {
        let many = format!("{open} unresolved");
        let help = format!("{open} unresolved comment {}", if open == 1 { "thread" } else { "threads" });
        (&crate::icons::COMMENT, many, t.ink, help)
    } else {
        (&crate::icons::STATUS_RESOLVED, "Resolved".to_owned(), t.active, "All comment threads are resolved".to_owned())
    };
    let text_ink = if tinted { t.ink } else { ink };
    row().key("threads").gap(4.0).items_center().help(help).child(icon(glyph, 13.0).color(ink)).child(words(text, DATA, text_ink))
}

fn row_el(s: &App, k: &Kit, index: usize, last: bool) -> El {
    let t = tone(k.dark);
    let pr = &s.prs[index];
    let key = s.pr_key(index);
    let selected = s.pr_table.selected().next() == Some(key.as_str());
    let unsent = s.unsent_in(&key);
    let active = pr.status == PrStatus::Active;
    let news = if active { s.pr_news(pr) } else { None };
    let checks = if active { s.check_state(pr) } else { None };
    let labels = flag_label(pr, unsent, news, checks);
    let when = updated_label(s, pr);
    let branch = if pr.target_branch.is_empty() {
        format!("{} · {} / {} !{}", pr.author, pr.org, pr.repo, pr.id)
    } else {
        format!("{} · {} / {} !{} into {}", pr.author, pr.org, pr.repo, pr.id, pr.target_branch)
    };
    let vote_shown = s.tab == Tab::Active && active && !s.holds_mine(pr) && !matches!(pr.my_vote, None | Some(Vote::NoVote));
    let vote_text = if vote_shown { pr.my_vote.map(vote_label).unwrap_or_default() } else { "" };
    let threads_note = if !pr.threads_loaded {
        String::new()
    } else if pr.open_threads > 0 {
        format!("{} unresolved {}", pr.open_threads, if pr.open_threads == 1 { "comment thread" } else { "comment threads" })
    } else {
        "comments resolved".into()
    };
    let spoken = format!(
        "{} {} {} {} {} {}",
        pr.title,
        branch,
        labels,
        vote_text,
        threads_note,
        when,
    );
    let open = key.clone();
    let pick = key.clone();
    let status = match pr.status {
        PrStatus::Completed => Some(("Completed", t.second)),
        PrStatus::Abandoned => Some(("Abandoned", t.second)),
        PrStatus::Active if pr.draft => Some(("Draft", t.marker)),
        PrStatus::Active if pr.auto_complete => Some(("Auto-complete", t.active)),
        PrStatus::Active => None,
    };
    let mut meta = row().min_w(0.0).gap(12.0).items_center();
    if vote_shown {
        meta = meta.child(vote_mark_with(k, pr.my_vote, status.is_some().then_some(t.ink)).key("vote"));
    }
    if pr.threads_loaded {
        meta = meta.child(threads_indicator(k, pr.open_threads, status.is_some()));
    }
    meta = meta.child(words(when, DATA, t.second).key("updated").help(format!("Last updated {}", short_time(pr.last_updated()))));
    let mut out = row()
        .key(key)
        .w_full()
        .h(ROW_H)
        .px(16.0)
        .gap(12.0)
        .items_center()
        .role("option")
        .label(spoken)
        .a11y_selected(selected)
        .hover_fill(t.ink.alpha(0.04))
        .on_press(move |s: &mut App, tx: &mut Tx| {
            s.pr_table.select(&pick);
            s.open_pr_key(&open);
            s.focus_screen(tx);
        })
        .child(avatar_at(s, k, &pr.author, 34.0))
        .child(
            col()
                .w(0.0)
                .grow(1.0)
                .min_w(0.0)
                .gap(4.0)
                .child(
                    row()
                        .w_full()
                        .min_w(0.0)
                        .gap(8.0)
                        .items_center()
                        .child(words(pr.title.clone(), TextStyle { weight: 500.0, ..BODY_LONG }, t.ink).w(0.0).grow(1.0).min_w(0.0).truncate()),
                )
                .child(words(branch, BODY_SMALL, t.second).truncate().help(format!("{} \u{2192} {}", pr.source_branch, pr.target_branch))),
        )
        .child(meta);
    let ground = if selected { t.chosen } else { t.panel };
    if let Some((name, tint)) = status {
        out = out.fill(over(tint.alpha(if t.dark { 0.08 } else { 0.07 }), ground)).help(format!("{name} pull request"));
    } else if selected {
        out = out.fill(ground);
    }
    if !last {
        out = out.border_sides([0.0, 0.0, 1.0, 0.0], t.hairline);
    }
    out
}

fn list(s: &App, k: &Kit) -> El {
    let t = tone(k.dark);
    let group = match s.tab {
        Tab::Mine => "Created by me",
        Tab::Active => "Active pull requests",
        Tab::Completed => "Completed pull requests",
    };
    let mut rows = col()
        .key("table")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .role("listbox")
        .label("Pull requests")
        .focusable(true)
        .on_key_preview(|s: &mut App, ev, tx| s.pr_list_key(ev, tx));
    let shown = s.pr_visible.len();
    for (at, &index) in s.pr_visible.iter().enumerate() {
        rows = rows.child(row_el(s, k, index, at + 1 == shown));
    }
    col()
        .key("pr-board")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .fill(t.panel)
        .border(1.0, t.hairline)
        .radius(CARD)
        .child(
            row()
                .key("pr-group")
                .w_full()
                .h(38.0)
                .px(16.0)
                .gap(8.0)
                .items_center()
                .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
                .child(words(group, HEADING, t.ink))
                .child(words(shown.to_string(), BODY, t.second)),
        )
        .child(rows)
}

fn filters(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let repos = s.pr_repo_choices();
    let mut repo_options = vec![ComboboxOption::new(ALL_REPOS, "All repositories").detail(format!("{} repositories", repos.len()))];
    repo_options.extend(repos.into_iter().map(|repo| ComboboxOption::new(repo.clone(), repo)));
    let repo_caption = s.pr_repo.clone().unwrap_or_else(|| "All repositories".into());
    let repo_open = s.pr_repo_pick.is_open();
    let repo_trigger = row()
        .key("pr-repo")
        .h(28.0)
        .max_w(280.0)
        .px(8.0)
        .gap(6.0)
        .items_center()
        .radius(2.0)
        .border(1.0, if repo_open || s.pr_repo.is_some() { t.ink } else { t.outline })
        .hover_fill(t.ink.alpha(0.06))
        .role("button")
        .label(format!("Filter by repository: {repo_caption}"))
        .help("Search and filter by repository")
        .focusable(true)
        .expanded(repo_open)
        .child(words(repo_caption, BODY, t.ink).truncate())
        .child(chevron(t.second));
    let repo = Combobox::new("pr-repo", &s.pr_repo_pick, &repo_options, |s: &mut App| &mut s.pr_repo_pick)
        .label("Repository")
        .search_placeholder("Search repositories")
        .search_label("Search repositories")
        .empty_message("No repository matches")
        .current(Some(s.pr_repo.as_deref().unwrap_or(ALL_REPOS)))
        .trigger(repo_trigger)
        .menu_width(340.0)
        .max_height(300.0)
        .filter(|option, query| {
            let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
            option.id == ALL_REPOS || words.is_empty() || words.iter().all(|word| option.label.to_lowercase().contains(word))
        })
        .on_choose(|s: &mut App, id, _: &mut Tx| {
            s.pr_repo_pick.close();
            s.set_pr_repo((id != ALL_REPOS).then(|| id.to_owned()));
        })
        .build(k, layer);
    let creator = (s.tab != Tab::Mine).then(|| {
        let creators = s.pr_creator_choices();
        let mut creator_options = vec![ComboboxOption::new(ALL_CREATORS, "All creators").detail(format!("{} creators", creators.len()))];
        creator_options.extend(creators.into_iter().map(|creator| ComboboxOption::new(creator.clone(), creator)));
        let creator_caption = s.pr_creator.clone().unwrap_or_else(|| "All creators".into());
        let creator_open = s.pr_creator_pick.is_open();
        let creator_trigger = row()
            .key("pr-creator")
            .h(28.0)
            .max_w(280.0)
            .px(8.0)
            .gap(6.0)
            .items_center()
            .radius(2.0)
            .border(1.0, if creator_open || s.pr_creator.is_some() { t.ink } else { t.outline })
            .hover_fill(t.ink.alpha(0.06))
            .role("button")
            .label(format!("Filter by creator: {creator_caption}"))
            .help("Search and filter by pull request creator")
            .focusable(true)
            .expanded(creator_open)
            .child(words(creator_caption, BODY, t.ink).truncate())
            .child(chevron(t.second));
        Combobox::new("pr-creator", &s.pr_creator_pick, &creator_options, |s: &mut App| &mut s.pr_creator_pick)
            .label("Creator")
            .search_placeholder("Search creators")
            .search_label("Search creators")
            .empty_message("No creator matches")
            .current(Some(s.pr_creator.as_deref().unwrap_or(ALL_CREATORS)))
            .trigger(creator_trigger)
            .menu_width(340.0)
            .max_height(300.0)
            .filter(|option, query| {
                let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
                option.id == ALL_CREATORS || words.is_empty() || words.iter().all(|word| option.label.to_lowercase().contains(word))
            })
            .on_choose(|s: &mut App, id, _: &mut Tx| {
                s.pr_creator_pick.close();
                s.set_pr_creator((id != ALL_CREATORS).then(|| id.to_owned()));
            })
            .build(k, layer)
    });
    let mut out = row().key("pr-filters").gap(8.0).items_center().child(repo).children(creator);
    if s.pr_filtered() {
        out = out.child(
            pill(k, "Clear filters", Look::Outline)
                .help("Show every pull request again")
                .on_press(|s: &mut App| s.clear_pr_filters())
                .build(k)
                .key("pr-clear-filters"),
        );
    }
    out
}

pub fn view(s: &App, k: &Kit, window: f32, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let span = window - s.rail_w();
    let picked = s.pr_table.selected().next().map(str::to_owned);
    let open = pill(k, "Open review", Look::Outline)
        .disabled(picked.is_none())
        .on_press(move |s: &mut App, tx: &mut Tx| {
            if let Some(key) = &picked {
                s.open_pr_key(key);
                s.focus_screen(tx);
            }
        })
        .build(k)
        .key("open-review");
    let create = s.can_write().then(|| pill(k, "New pull request", Look::Primary).on_press(|s: &mut App, tx: &mut Tx| s.start_pull(tx)).build(k).key("new-pull"));
    let head = row()
        .key("inbox-head")
        .w_full()
        .px(16.0)
        .pt(12.0)
        .pb(4.0)
        .gap(12.0)
        .items_center()
        .child(words("Pull requests", SCREEN_TITLE, t.ink).role("heading"))
        .child(row().grow(1.0).min_w(0.0))
        .children(create)
        .child(open);
    let hint = match s.tab {
        Tab::Mine => "Pull requests one of your accounts opened.",
        Tab::Active => "All active pull requests in this scope.",
        Tab::Completed => "Completed pull requests from your accounts.",
    };
    let placeholder = hint_for((span - 760.0).clamp(140.0, 380.0), &["Title, ID or URLs", "Title, ID or URL", "Title or ID", "Search"]);
    let input = TextInput::new(&s.pr_search)
        .plain()
        .width(None)
        .placeholder(placeholder)
        .label("Search pull requests")
        .on_edit(|s: &mut App| &mut s.pr_search)
        .on_change(|s: &mut App, _| s.seek_prs())
        .on_key_preview(|s: &mut App, ev, tx| s.search_prs_key(ev, tx))
        .build(k)
        .key(PR_SEARCH_KEY);
    let search = field(k, s.pr_search.focused, input).w(0.0).grow(1.0).min_w(140.0).max_w(380.0).clip_x();
    let filters = filters(s, k, layer);
    let bar = if span >= 900.0 {
        row()
            .key("inbox-bar")
            .w_full()
            .h(44.0)
            .px(16.0)
            .gap(12.0)
            .items_center()
            .child(tabs(s, k))
            .child(row().key("pr-controls").w(0.0).grow(1.0).min_w(0.0).gap(8.0).items_center().justify_end().child(filters).child(search))
    } else {
        col()
            .key("inbox-bar")
            .w_full()
            .px(16.0)
            .pt(4.0)
            .pb(2.0)
            .gap(4.0)
            .child(row().w_full().h(36.0).gap(12.0).items_center().child(tabs(s, k)).child(row().grow(1.0).min_w(0.0)))
            .child(row().key("pr-controls").w_full().h(36.0).gap(8.0).items_center().child(filters).child(search))
    };
    let searching = !s.pr_search.text.trim().is_empty();
    let filtering = s.pr_filtered();
    let hint = if searching { "Searching all loaded pull requests, in every tab." } else { hint };
    let body = if s.needs_account() {
        no_account(k)
    } else if s.loading {
        empty(k, "Reading pull requests", "The list shows when Azure DevOps answers.")
    } else if s.pr_visible.is_empty() && (searching || filtering) {
        let hint = match (searching, filtering) {
            (true, true) => "Try another search, or clear a filter. Only loaded pull requests are searched.",
            (true, false) => "Only loaded pull requests are searched. Press Esc to clear the search.",
            (false, true) => "Clear a filter, or look in another tab or project.",
            (false, false) => unreachable!(),
        };
        empty(k, "No pull requests match", hint)
    } else if s.pr_visible.is_empty() {
        empty(k, "No pull requests here", if s.project.is_some() { "Look in another tab, or in all projects." } else { "Look in another tab." })
    } else {
        col().key("pr-list").w_full().grow(1.0).min_h(0.0).px(16.0).pb(12.0).child(list(s, k))
    };
    let foot = row()
        .w_full()
        .h(28.0)
        .px(16.0)
        .items_center()
        .fill(t.panel)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.hairline)
        .gap(16.0)
        .child(words(hint, BODY, t.second).key("inbox-hint").truncate())
        .children((!s.pr_missing.is_empty()).then(|| words(format!("{}: {}", if s.is_reading_queue() { "Reading" } else { "Not loaded" }, s.pr_missing.join(", ")), BODY, if s.is_reading_queue() { t.second } else { t.danger }).key("pr-missing").truncate()))
        .child(trouble_line(s, k).unwrap_or_else(|| row().grow(1.0)))
        .child(crate::account_button(s, k))
        .child(words(format!("{} of {}", s.pr_visible.len(), s.prs_searched()), DATA, t.second).key("pr-count"));
    col().key("inbox").w_full().grow(1.0).min_h(0.0).child(head).child(bar).child(rule(k)).child(body).child(foot)
}
