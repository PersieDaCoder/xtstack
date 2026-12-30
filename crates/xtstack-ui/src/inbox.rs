use std::collections::BTreeSet;

use rune::{El, ScrollSpec, Tx, col, icon, row};
use rune_kit::{Combobox, ComboboxOption, Kit, Menu, MenuItem, TextInput};
use xtstack_core::model::{PrStatus, PullRequest, Vote};

use crate::app::{App, PR_SEARCH_KEY, TABS, Tab, short_time, vote_label};
use crate::parts::{
    PrPhase, avatar_at, chevron, dot, field, hint_for, icon_pill, page_tab, pr_badge, rule,
    screen_title, words,
};
use crate::theme::{
    PAGE_TAB_GAP, body_medium_style, body_small_style, body_style, data_style, over, space, tone,
};
use crate::work::{empty, no_account, trouble_line};

const ROW_H: f32 = 80.0;
const ALL_REPOS: &str = "\u{0}all-repositories";
const ALL_CREATORS: &str = "\u{0}all-creators";
const ALL_CONTRIBUTORS: &str = "\u{0}all-contributors";

fn vote_mark_with(k: &Kit, vote: Option<Vote>, text_ink: Option<rune::Color>) -> El {
    let t = tone(k.dark);
    let (mark, ink) = match vote {
        Some(Vote::Approved | Vote::ApprovedWithSuggestions) => (t.active_dot, t.active),
        Some(Vote::Rejected) => (t.danger, t.danger),
        Some(Vote::Waiting) => (t.ink, t.ink),
        _ => (t.second, t.second),
    };
    let name = vote.map_or("Not a reviewer", vote_label);
    row()
        .gap(space::SM)
        .items_center()
        .min_w(0.0)
        .child(dot(mark))
        .child(words(name, body_style(), text_ink.unwrap_or(ink)).truncate())
}

pub fn vote_mark(k: &Kit, vote: Option<Vote>) -> El {
    vote_mark_with(k, vote, None)
}

fn updated_label(s: &App, pr: &PullRequest) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    const DAYS: [&str; 7] = [
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
    ];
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
    let month = MONTHS
        .get(month.saturating_sub(1) as usize)
        .copied()
        .unwrap_or("");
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
    let mut out = row()
        .key("inbox-tabs")
        .role("tablist")
        .h(30.0)
        .gap(PAGE_TAB_GAP)
        .items_end();
    for tab in TABS {
        let on = s.tab == tab;
        let name = tab_name(tab);
        let count = s.tab_count(tab);
        out = out.child(page_tab(k, tab_key(tab), name, Some(count), on).on_press(
            move |s: &mut App, tx: &mut Tx| {
                s.set_tab(tab);
                s.focus_screen(tx);
            },
        ));
    }
    out
}

fn flag_label(
    pr: &PullRequest,
    unsent: usize,
    news: Option<&'static str>,
    checks: Option<&'static str>,
) -> String {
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
            if !pr.draft && !pr.auto_complete {
                items.push("Active".into());
            }
            if pr.required {
                items.push("Required".into());
            }
            if pr.conflicts {
                items.push("Merge conflicts".into());
            }
        }
    }
    items.join(", ")
}

fn conflict_indicator(k: &Kit, compact: bool) -> El {
    let t = tone(k.dark);
    let help = "This pull request has merge conflicts and cannot merge until they are resolved";
    if compact {
        return row()
            .key("conflicts")
            .items_center()
            .help(help)
            .child(icon(&crate::icons::WARNING, 14.0).color(t.danger));
    }
    row()
        .key("conflicts")
        .gap(space::XS)
        .items_center()
        .help(help)
        .child(icon(&crate::icons::WARNING, 13.0).color(t.danger))
        .child(words("Merge conflicts", data_style(), t.danger))
}

fn compact_vote(k: &Kit, vote: Option<Vote>) -> El {
    let t = tone(k.dark);
    let (mark, name) = match vote {
        Some(Vote::Approved | Vote::ApprovedWithSuggestions) => {
            (t.active_dot, vote_label(vote.unwrap()))
        }
        Some(Vote::Rejected) => (t.danger, vote_label(Vote::Rejected)),
        Some(Vote::Waiting) => (t.ink, vote_label(Vote::Waiting)),
        _ => (t.second, "Not a reviewer"),
    };
    row()
        .key("vote")
        .items_center()
        .help(format!("Your vote: {name}"))
        .child(dot(mark))
}

fn threads_indicator(k: &Kit, open: u32, tinted: bool, compact: bool) -> El {
    let t = tone(k.dark);
    let (glyph, text, ink, help) = if open > 0 {
        let many = format!("{open} unresolved");
        let help = format!(
            "{open} unresolved comment {}",
            if open == 1 { "thread" } else { "threads" }
        );
        (&crate::icons::COMMENT, many, t.ink, help)
    } else {
        (
            &crate::icons::STATUS_RESOLVED,
            "Resolved".to_owned(),
            t.second,
            "All comment threads are resolved".to_owned(),
        )
    };
    let text_ink = if tinted { t.ink } else { ink };
    let row = row()
        .key("threads")
        .gap(space::XS)
        .items_center()
        .help(help.clone())
        .child(icon(glyph, 13.0).color(ink));
    if compact {
        // At 125% in the smallest window the right side has room for the comment mark (and the
        // open count) but not its sentence; the row label still announces the same state.
        if open > 0 {
            row.child(words(open.to_string(), data_style(), text_ink))
        } else {
            row
        }
    } else {
        row.child(words(text, data_style(), text_ink))
    }
}

fn row_el(s: &App, k: &Kit, index: usize, last: bool, compact: bool) -> El {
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
    let contributor =
        (pr.contributors_loaded && !pr.main_contributor.trim().is_empty()).then(|| {
            (
                pr.main_contributor.trim().to_owned(),
                pr.main_contributor_commits,
            )
        });
    let place = if pr.target_branch.is_empty() {
        format!("{} / {} !{}", pr.org, pr.repo, pr.id)
    } else {
        format!(
            "{} / {} !{} into {}",
            pr.org, pr.repo, pr.id, pr.target_branch
        )
    };
    let branch = match &contributor {
        Some((name, _)) => format!(
            "{} \u{00B7} main contributor: {name} \u{00B7} {place}",
            pr.author
        ),
        None => format!("{} \u{00B7} {place}", pr.author),
    };
    let branch_help = match &contributor {
        Some((name, count)) => {
            let count = if *count > 0 {
                format!(
                    " ({} {})",
                    count,
                    if *count == 1 { "commit" } else { "commits" }
                )
            } else {
                String::new()
            };
            format!(
                "{} \u{2192} {} \u{00B7} Main contributor: {name}{count}",
                pr.source_branch, pr.target_branch
            )
        }
        None => format!("{} \u{2192} {}", pr.source_branch, pr.target_branch),
    };
    // The repo, PR number and target branch are the row's small label at the top;
    // the title is the subject and the author / main contributor sit below it.
    let place_label = words(place.clone(), data_style(), t.second)
        .key("pr-place")
        .truncate()
        .help(branch_help.clone());
    // The status badge leads the title line, the way Azure DevOps puts its status pill before
    // the PR title. It is a fixed left column in every row, so the status is readable at a
    // glance instead of being hidden in a row tint or tooltip.
    let status_badge =
        pr_badge(k, PrPhase::of(pr.status, pr.draft, pr.auto_complete)).key("pr-badge");
    let subtitle = match &contributor {
        Some((name, _)) => row()
            .w_full()
            .min_w(0.0)
            .gap(space::SM)
            .items_center()
            .help(branch_help)
            .child(
                words(
                    format!("{} \u{00B7}", pr.author),
                    body_small_style(),
                    t.second,
                )
                .max_w(150.0)
                .truncate(),
            )
            .child(
                row()
                    .key("contributor-avatar")
                    .size(18.0, 18.0)
                    .child(avatar_at(s, k, name, 18.0)),
            )
            .child(
                words(
                    format!("main contributor: {name}"),
                    body_small_style(),
                    t.second,
                )
                .key("contributor")
                .max_w(220.0)
                .truncate(),
            ),
        None => words(pr.author.clone(), body_small_style(), t.second)
            .truncate()
            .help(branch_help),
    };
    let vote_shown = s.tab == Tab::Active
        && active
        && !s.holds_mine(pr)
        && !matches!(pr.my_vote, None | Some(Vote::NoVote));
    let vote_text = if vote_shown {
        pr.my_vote.map(vote_label).unwrap_or_default()
    } else {
        ""
    };
    let threads_note = if !pr.threads_loaded {
        String::new()
    } else if pr.open_threads > 0 {
        format!(
            "{} unresolved {}",
            pr.open_threads,
            if pr.open_threads == 1 {
                "comment thread"
            } else {
                "comment threads"
            }
        )
    } else {
        "comments resolved".into()
    };
    let spoken = format!(
        "{} {} {} {} {} {}",
        pr.title, branch, labels, vote_text, threads_note, when,
    );
    let open = key.clone();
    let pick = key.clone();
    let phase = PrPhase::of(pr.status, pr.draft, pr.auto_complete);
    let status = match phase {
        PrPhase::Completed | PrPhase::Abandoned => Some((phase.label(), t.second)),
        PrPhase::Draft => Some((phase.label(), t.marker)),
        PrPhase::AutoComplete => Some((phase.label(), t.active)),
        PrPhase::Active => None,
    };
    let mut meta = row().min_w(0.0).gap(space::LG).items_center();
    if vote_shown {
        meta = meta.child(if compact {
            compact_vote(k, pr.my_vote)
        } else {
            vote_mark_with(k, pr.my_vote, status.is_some().then_some(t.ink)).key("vote")
        });
    }
    if active && pr.conflicts {
        meta = meta.child(conflict_indicator(k, compact));
    }
    // Fixed right-hand cells keep the comment-state and Updated columns aligned row to row.
    meta = meta.child(
        row()
            .w(if compact { 72.0 } else { 124.0 })
            .justify_end()
            .items_center()
            .children(
                pr.threads_loaded
                    .then(|| threads_indicator(k, pr.open_threads, status.is_some(), compact)),
            ),
    );
    let when = if compact {
        when.strip_prefix("Updated ").unwrap_or(&when).to_owned()
    } else {
        when
    };
    meta = meta.child(
        row()
            .w(if compact { 104.0 } else { 156.0 })
            .justify_end()
            .items_center()
            .child(
                words(when, data_style(), t.second)
                    .key("updated")
                    .help(format!("Last updated {}", short_time(pr.last_updated()))),
            ),
    );
    let mut out = row()
        .key(key)
        .w_full()
        .h(ROW_H)
        .px(space::XL)
        .gap(space::LG)
        .items_center()
        .role("option")
        .label(spoken)
        .a11y_selected(selected)
        .hover_fill(t.ink.alpha(if t.dark { 0.06 } else { 0.05 }))
        .on_press(move |s: &mut App, tx: &mut Tx| {
            s.pr_table.select(&pick);
            s.open_pr_key(&open);
            s.focus_screen(tx);
        })
        .child(avatar_at(s, k, &pr.author, 36.0))
        .child(
            col()
                .w(0.0)
                .grow(1.0)
                .min_w(0.0)
                .gap(space::SM)
                .child(place_label)
                .child(
                    row()
                        .w_full()
                        .min_w(0.0)
                        .gap(space::MD)
                        .items_center()
                        .child(status_badge)
                        .child(
                            words(pr.title.clone(), body_medium_style(), t.ink)
                                .w(0.0)
                                .grow(1.0)
                                .min_w(0.0)
                                .truncate()
                                .help(pr.title.clone()),
                        ),
                )
                .child(subtitle),
        )
        .child(meta);
    let ground = if selected { t.chosen } else { t.panel };
    if let Some((name, tint)) = status {
        out = out
            .fill(over(tint.alpha(if t.dark { 0.08 } else { 0.07 }), ground))
            .help(format!("{name} pull request"));
    } else if selected {
        out = out.fill(ground);
    }
    if selected {
        // The current row carries the same 2px marker rule as the active rail cell and tab.
        out = out.border_sides([0.0, 0.0, 0.0, 2.0], t.marker);
    } else if !last {
        out = out.border_sides([0.0, 0.0, 1.0, 0.0], t.hairline);
    }
    out
}

fn list(s: &App, k: &Kit, compact: bool) -> El {
    let t = tone(k.dark);
    let mut rows = col()
        .key("table")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .role("listbox")
        .label("Pull requests")
        .focusable(true)
        .on_key_preview(|s: &mut App, ev, tx| s.pr_list_key(ev, tx));
    let last = s.pr_visible.len();
    for (at, &index) in s.pr_visible.iter().enumerate() {
        rows = rows.child(row_el(s, k, index, at + 1 == last, compact));
    }
    col()
        .key("pr-board")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .fill(t.panel)
        .border(1.0, t.hairline)
        .child(rows)
}

fn multi_caption(
    selected: &BTreeSet<String>,
    compact: bool,
    empty_compact: &str,
    empty_wide: &str,
    noun: &str,
) -> String {
    match selected.len() {
        0 => {
            if compact {
                empty_compact.to_owned()
            } else {
                empty_wide.to_owned()
            }
        }
        1 => selected.iter().next().cloned().unwrap_or_default(),
        count => {
            if compact {
                format!("{empty_compact}: {count}")
            } else {
                format!("{count} {noun}")
            }
        }
    }
}

fn multi_selected(selected: &BTreeSet<String>, all: &str) -> Vec<String> {
    if selected.is_empty() {
        vec![all.to_owned()]
    } else {
        selected.iter().cloned().collect()
    }
}

fn filters(s: &App, k: &Kit, layer: &mut Vec<El>, compact: bool) -> El {
    let t = tone(k.dark);
    let repos = s.pr_repo_choices();
    let mut repo_options = vec![
        ComboboxOption::new(ALL_REPOS, "All repositories")
            .detail(format!("{} repositories", repos.len())),
    ];
    repo_options.extend(
        repos
            .into_iter()
            .map(|repo| ComboboxOption::new(repo.clone(), repo)),
    );
    let repo_caption = multi_caption(
        &s.pr_repos,
        compact,
        "Repo",
        "All repositories",
        "repositories",
    );
    let repo_open = s.pr_repo_pick.is_open();
    let repo_selected = multi_selected(&s.pr_repos, ALL_REPOS);
    let repo_trigger = row()
        .key("pr-repo")
        .h(28.0)
        .max_w(if compact { 120.0 } else { 240.0 })
        .min_w(0.0)
        .px(space::XXS)
        .gap(space::XS)
        .items_center()
        .border_sides(
            [0.0, 0.0, 1.0, 0.0],
            if repo_open || !s.pr_repos.is_empty() {
                t.ink
            } else {
                t.hairline
            },
        )
        .hover_fill(t.ink.alpha(0.04))
        .role("button")
        .label(format!("Filter by repository: {repo_caption}"))
        .help("Select one or more repositories")
        .focusable(true)
        .expanded(repo_open)
        .child(
            words(
                repo_caption,
                body_style(),
                if repo_open || !s.pr_repos.is_empty() {
                    t.ink
                } else {
                    t.second
                },
            )
            .truncate(),
        )
        .child(chevron(t.second));
    let repo = Combobox::new("pr-repo", &s.pr_repo_pick, &repo_options, |s: &mut App| {
        &mut s.pr_repo_pick
    })
    .label("Repository")
    .search_placeholder("Search repositories")
    .search_label("Search repositories")
    .empty_message("No repository matches")
    .multiple(true)
    .selected(&repo_selected)
    .trigger(repo_trigger)
    .menu_width(340.0)
    .max_height(300.0)
    .filter(|option, query| {
        let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        option.id == ALL_REPOS
            || words.is_empty()
            || words
                .iter()
                .all(|word| option.label.to_lowercase().contains(word))
    })
    .on_choose(|s: &mut App, id, _: &mut Tx| {
        if id == ALL_REPOS {
            s.clear_pr_repos();
        } else {
            s.toggle_pr_repo(id);
        }
    })
    .build(k, layer);
    let creator = (s.tab != Tab::Mine).then(|| {
        let creators = s.pr_creator_choices();
        let mut creator_options = vec![
            ComboboxOption::new(ALL_CREATORS, "All creators")
                .detail(format!("{} creators", creators.len())),
        ];
        creator_options.extend(
            creators
                .into_iter()
                .map(|creator| ComboboxOption::new(creator.clone(), creator)),
        );
        let creator_caption = multi_caption(
            &s.pr_creators,
            compact,
            "Creator",
            "All creators",
            "creators",
        );
        let creator_open = s.pr_creator_pick.is_open();
        let creator_selected = multi_selected(&s.pr_creators, ALL_CREATORS);
        let creator_trigger = row()
            .key("pr-creator")
            .h(28.0)
            .max_w(if compact { 120.0 } else { 240.0 })
            .min_w(0.0)
            .px(space::XXS)
            .gap(space::XS)
            .items_center()
            .border_sides(
                [0.0, 0.0, 1.0, 0.0],
                if creator_open || !s.pr_creators.is_empty() {
                    t.ink
                } else {
                    t.hairline
                },
            )
            .hover_fill(t.ink.alpha(0.04))
            .role("button")
            .label(format!("Filter by creator: {creator_caption}"))
            .help("Select one or more pull request creators")
            .focusable(true)
            .expanded(creator_open)
            .child(
                words(
                    creator_caption,
                    body_style(),
                    if creator_open || !s.pr_creators.is_empty() {
                        t.ink
                    } else {
                        t.second
                    },
                )
                .truncate(),
            )
            .child(chevron(t.second));
        Combobox::new(
            "pr-creator",
            &s.pr_creator_pick,
            &creator_options,
            |s: &mut App| &mut s.pr_creator_pick,
        )
        .label("Creator")
        .search_placeholder("Search creators")
        .search_label("Search creators")
        .empty_message("No creator matches")
        .multiple(true)
        .selected(&creator_selected)
        .trigger(creator_trigger)
        .menu_width(340.0)
        .max_height(300.0)
        .filter(|option, query| {
            let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
            option.id == ALL_CREATORS
                || words.is_empty()
                || words
                    .iter()
                    .all(|word| option.label.to_lowercase().contains(word))
        })
        .on_choose(|s: &mut App, id, _: &mut Tx| {
            if id == ALL_CREATORS {
                s.clear_pr_creators();
            } else {
                s.toggle_pr_creator(id);
            }
        })
        .build(k, layer)
    });
    let contributors = s.pr_contributor_choices();
    let mut contributor_options = vec![
        ComboboxOption::new(ALL_CONTRIBUTORS, "All contributors")
            .detail(format!("{} contributors", contributors.len())),
    ];
    contributor_options.extend(
        contributors
            .into_iter()
            .map(|contributor| ComboboxOption::new(contributor.clone(), contributor)),
    );
    let contributor_caption = multi_caption(
        &s.pr_contributors,
        compact,
        "Contributor",
        "All contributors",
        "contributors",
    );
    let contributor_open = s.pr_contributor_pick.is_open();
    let contributor_selected = multi_selected(&s.pr_contributors, ALL_CONTRIBUTORS);
    let contributor_trigger = row()
        .key("pr-contributor")
        .h(28.0)
        .max_w(if compact { 140.0 } else { 240.0 })
        .min_w(0.0)
        .px(space::XXS)
        .gap(space::XS)
        .items_center()
        .border_sides(
            [0.0, 0.0, 1.0, 0.0],
            if contributor_open || !s.pr_contributors.is_empty() {
                t.ink
            } else {
                t.hairline
            },
        )
        .hover_fill(t.ink.alpha(0.04))
        .role("button")
        .label(format!("Filter by main contributor: {contributor_caption}"))
        .help("Select one or more main contributors")
        .focusable(true)
        .expanded(contributor_open)
        .child(
            words(
                contributor_caption,
                body_style(),
                if contributor_open || !s.pr_contributors.is_empty() {
                    t.ink
                } else {
                    t.second
                },
            )
            .truncate(),
        )
        .child(chevron(t.second));
    let contributor = Combobox::new(
        "pr-contributor",
        &s.pr_contributor_pick,
        &contributor_options,
        |s: &mut App| &mut s.pr_contributor_pick,
    )
    .label("Main contributor")
    .search_placeholder("Search contributors")
    .search_label("Search contributors")
    .empty_message("No contributor matches")
    .multiple(true)
    .selected(&contributor_selected)
    .trigger(contributor_trigger)
    .menu_width(320.0)
    .max_height(300.0)
    .filter(|option, query| {
        let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        option.id == ALL_CONTRIBUTORS
            || words.is_empty()
            || words
                .iter()
                .all(|word| option.label.to_lowercase().contains(word))
    })
    .on_choose(|s: &mut App, id, _: &mut Tx| {
        if id == ALL_CONTRIBUTORS {
            s.clear_pr_contributors();
        } else {
            s.toggle_pr_contributor(id);
        }
    })
    .build(k, layer);
    let selected_statuses = s.pr_statuses.len();
    let status_caption = if selected_statuses == 0 {
        if compact {
            "Status".to_owned()
        } else {
            "All statuses".to_owned()
        }
    } else if selected_statuses == 1 {
        s.pr_statuses.iter().next().cloned().unwrap_or_default()
    } else {
        format!("Status: {selected_statuses}")
    };
    let status_open = s.open_menu == Some("pr-status");
    let status_trigger = row()
        .key("pr-status")
        .h(28.0)
        .max_w(if compact { 120.0 } else { 220.0 })
        .min_w(0.0)
        .px(space::XXS)
        .gap(space::XS)
        .items_center()
        .border_sides(
            [0.0, 0.0, 1.0, 0.0],
            if status_open || selected_statuses > 0 {
                t.ink
            } else {
                t.hairline
            },
        )
        .hover_fill(t.ink.alpha(0.04))
        .role("button")
        .label(format!("Filter by pull request status: {status_caption}"))
        .help("Filter by pull request status")
        .focusable(true)
        .expanded(status_open)
        .on_press(|s: &mut App| {
            s.open_menu = if s.open_menu == Some("pr-status") {
                None
            } else {
                Some("pr-status")
            }
        })
        .child(
            words(
                status_caption,
                body_style(),
                if status_open || selected_statuses > 0 {
                    t.ink
                } else {
                    t.second
                },
            )
            .truncate(),
        )
        .child(chevron(t.second));
    let mut menu = Menu::new("pr-status-menu")
        .trigger(status_trigger)
        .open(status_open)
        .on_close(|s: &mut App| s.open_menu = None);
    if status_open {
        menu = menu.item(
            MenuItem::new("All statuses")
                .key("pr-status-all")
                .checked(selected_statuses == 0)
                .on_select_tx(|s: &mut App, _: &mut Tx| {
                    s.pr_statuses.clear();
                    s.open_menu = None;
                    s.refilter_prs();
                }),
        );
        for &status in s.pr_status_choices() {
            let count = s.pr_status_count(status);
            let checked = s.pr_statuses.contains(status);
            let slug = status.to_lowercase().replace(' ', "-");
            menu = menu.item(
                MenuItem::new(format!("{status} ({count})"))
                    .key(format!("pr-status-{slug}"))
                    .checked(checked)
                    .close_on_select(false)
                    .on_select_tx(move |s: &mut App, _: &mut Tx| s.toggle_pr_status(status)),
            );
        }
    }
    let status = menu.build(k, layer);
    let mut out = row()
        .key("pr-filters")
        .gap(if compact { space::SM } else { space::MD })
        .items_center()
        .child(repo)
        .children(creator)
        .child(contributor)
        .child(status);
    if s.pr_filtered() {
        out = out.child(
            icon_pill(
                k,
                &crate::icons::CLOSE,
                "Clear filters",
                "Show every pull request again",
            )
            .on_press(|s: &mut App| s.clear_pr_filters())
            .key("pr-clear-filters"),
        );
    }
    out
}

pub fn view(s: &App, k: &Kit, window: f32, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let span = window - s.rail_w();
    let meta = if s.needs_account() {
        "Connect an account to read pull requests".to_owned()
    } else if s.loading {
        "Reading pull requests".to_owned()
    } else {
        format!(
            "{} shown of {} in this scope",
            s.pr_visible.len(),
            s.prs_searched()
        )
    };
    let head = row()
        .key("inbox-head")
        .w_full()
        .px(space::XL)
        .pt(space::DENSE)
        .pb(space::SM)
        .gap(space::LG)
        .items_end()
        .child(
            col()
                .min_w(0.0)
                .gap(space::XXS)
                .child(
                    screen_title("Pull requests", t.ink)
                        .key("screen-title")
                        .role("heading"),
                )
                .child(
                    words(meta, body_small_style(), t.second)
                        .key("inbox-meta")
                        .truncate(),
                ),
        );
    let hint = match s.tab {
        Tab::Mine => "Pull requests one of your accounts opened.",
        Tab::Active => "All active pull requests in this scope.",
        Tab::Completed => "Completed pull requests from your accounts.",
    };
    let placeholder = hint_for(
        (span - 760.0).clamp(140.0, 380.0),
        &[
            "Title, ID or URLs",
            "Title, ID or URL",
            "Title or ID",
            "Search",
        ],
    );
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
    let search = field(k, s.pr_search.focused, input)
        .w(0.0)
        .grow(1.0)
        .min_w(140.0)
        .max_w(380.0)
        .clip_x();
    let filters = filters(s, k, layer, span < 1120.0);
    let bar = if span >= 900.0 {
        row()
            .key("inbox-bar")
            .w_full()
            .px(space::XL)
            .gap(space::LG)
            .items_end()
            .child(tabs(s, k))
            .child(
                row()
                    .key("pr-controls")
                    .w(0.0)
                    .grow(1.0)
                    .min_w(0.0)
                    .pb(space::SM)
                    .gap(space::LG)
                    .items_center()
                    .justify_end()
                    .child(filters)
                    .child(search),
            )
    } else {
        col()
            .key("inbox-bar")
            .w_full()
            .px(space::XL)
            .pt(space::XS)
            .pb(space::XXS)
            .gap(space::XS)
            .child(
                row()
                    .w_full()
                    .h(30.0)
                    .gap(space::LG)
                    .items_end()
                    .child(tabs(s, k))
                    .child(row().grow(1.0).min_w(0.0)),
            )
            .child(
                row()
                    .key("pr-controls")
                    .w_full()
                    .h(34.0)
                    .pb(space::SM)
                    .gap(space::LG)
                    .items_center()
                    .child(filters)
                    .child(search),
            )
    };
    let searching = !s.pr_search.text.trim().is_empty();
    let filtering = s.pr_filtered();
    let hint = if searching {
        "Searching all loaded pull requests, in every tab."
    } else {
        hint
    };
    let body = if s.needs_account() {
        no_account(k)
    } else if s.loading {
        empty(
            k,
            "Reading pull requests",
            "The list shows when Azure DevOps answers.",
        )
    } else if s.pr_visible.is_empty() && (searching || filtering) {
        let hint = match (searching, filtering) {
            (true, true) => {
                "Try another search, or clear a filter. Only loaded pull requests are searched."
            }
            (true, false) => {
                "Only loaded pull requests are searched. Press Esc to clear the search."
            }
            (false, true) => "Clear a filter, or look in another tab or project.",
            (false, false) => unreachable!(),
        };
        empty(k, "No pull requests match", hint)
    } else if s.pr_visible.is_empty() {
        empty(
            k,
            "No pull requests here",
            if s.project.is_some() {
                "Look in another tab, or in all projects."
            } else {
                "Look in another tab."
            },
        )
    } else {
        col()
            .key("pr-list")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .px(space::XL)
            .pt(space::DENSE)
            .pb(space::LG)
            .child(list(s, k, window <= 1020.0))
    };
    let foot = row()
        .key("inbox-foot")
        .w_full()
        .h(32.0)
        .px(space::XL)
        .items_center()
        .fill(t.panel)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.hairline)
        .gap(space::LG)
        .child(
            words(hint, body_style(), t.second)
                .key("inbox-hint")
                .truncate(),
        )
        .children((!s.pr_missing.is_empty()).then(|| {
            words(
                format!(
                    "{}: {}",
                    if s.is_reading_queue() {
                        "Reading"
                    } else {
                        "Not loaded"
                    },
                    s.pr_missing.join(", ")
                ),
                body_style(),
                if s.is_reading_queue() {
                    t.second
                } else {
                    t.danger
                },
            )
            .key("pr-missing")
            .truncate()
        }))
        .child(trouble_line(s, k).unwrap_or_else(|| row().grow(1.0)))
        .child(
            words(
                format!("{} of {}", s.pr_visible.len(), s.prs_searched()),
                data_style(),
                t.second,
            )
            .key("pr-count"),
        )
        .child(crate::account_button(s, k));
    col()
        .key("inbox")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(head)
        .child(bar)
        .child(rule(k))
        .child(body)
        .child(foot)
}
