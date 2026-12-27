use std::borrow::Cow;

use xtstack_core::model::{PullRequest, Vote};
use rune::{Align, El, Tx, col, row};
use rune_kit::{Cell, Kit, SegmentedControl, SortDir, Table, TableColumn, TextInput};

use crate::app::{App, PR_SEARCH_KEY, TABS, Tab, short_time, vote_label};
use crate::grid::{Col, fit};
use crate::parts::{Look, chip, dot, field, hint_for, person_avatar_fit, pill, rule, words};
use crate::theme::{BODY, DATA, table_style, tone};
use crate::work::{empty, no_account, trouble_line};

pub fn vote_mark(k: &Kit, vote: Option<Vote>) -> El {
    let t = tone(k.dark);
    let (mark, ink) = match vote {
        Some(Vote::Approved | Vote::ApprovedWithSuggestions) => (t.active_dot, t.active),
        Some(Vote::Rejected) => (t.danger, t.danger),
        Some(Vote::Waiting) => (t.ink, t.ink),
        _ => (t.second, t.second),
    };
    let name = vote.map_or("Not a reviewer", vote_label);
    row().gap(6.0).items_center().min_w(0.0).child(dot(mark)).child(words(name, BODY, ink).truncate())
}

fn flags(k: &Kit, pr: &PullRequest, unsent: usize, news: Option<&'static str>, checks: Option<&'static str>) -> El {
    let mut out = row().gap(4.0).items_center().children(news.map(|news| chip(k, news).key("news")));
    if unsent > 0 {
        out = out.child(chip(k, format!("Unsent {unsent}")).key("unsent"));
    }
    out = out.children(checks.map(|state| chip(k, state).key("checks")));
    for (on, name) in [(pr.required, "Required"), (pr.draft, "Draft"), (pr.conflicts, "Conflicts")] {
        if on {
            out = out.child(chip(k, name));
        }
    }
    out
}

fn age(s: &App, created: &str) -> String {
    xtstack_core::dates::local_day(created).map_or_else(|| short_time(created), |day| format!("{} d", s.today.since(day).max(0)))
}

const COLUMNS: [(&str, &str, f32, u8); 9] = [
    ("org", "ORG", 112.0, 3),
    ("repo", "REPO", 104.0, 0),
    ("id", "ID", 60.0, 0),
    ("title", "TITLE", 0.0, 0),
    ("flags", "FLAGS", 212.0, 0),
    ("author", "AUTHOR", 148.0, 4),
    ("vote", "MY VOTE", 176.0, 1),
    ("threads", "THREADS", 88.0, 2),
    ("age", "AGE", 64.0, 0),
];

fn columns(s: &App, room: f32) -> Vec<TableColumn> {
    let hidden = |id: &str| id == "vote" && (s.tab == Tab::Mine || (s.tab == Tab::ToReview && s.pr_search.text.trim().is_empty()));
    let cols = COLUMNS.into_iter().filter(|c| !hidden(c.0)).map(|(id, title, width, drop)| Col::new(id, title, width, drop)).collect();
    fit(cols, room).0.into_iter().map(|col| {
        let made = col.column();
        if matches!(col.id.as_str(), "threads" | "age") { made.align(Align::End) } else { made }.sortable()
    }).collect()
}

pub fn view(s: &App, k: &Kit, window: f32) -> El {
    let t = tone(k.dark);
    let span = window - s.rail_w();
    let narrow = span < 1040.0;
    let create_w = if s.can_write() { 172.0 } else { 0.0 };
    let tabs_w = if narrow {
        let gaps = if s.can_write() { 36.0 } else { 24.0 };
        ((span - 32.0) - create_w - 125.0 - gaps).clamp(270.0, 390.0)
    } else {
        390.0
    };
    let names: Vec<String> = [("To review", Tab::ToReview), ("Follow-up", Tab::FollowUp), ("Mine", Tab::Mine)].iter().map(|(n, tab)| format!("{n} {}", s.tab_count(*tab))).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let current = TABS.iter().position(|tab| *tab == s.tab);
    let tabs = SegmentedControl::new(&names, current)
        .key("inbox-tabs")
        .segment_key(0, "tab-review")
        .segment_key(1, "tab-follow")
        .segment_key(2, "tab-mine")
        .as_tabs()
        .width(Some(tabs_w))
        .on_pick(|s: &mut App, i, _: &mut Tx| s.set_tab(TABS[i]))
        .build(k);
    let hint = match s.tab {
        Tab::ToReview => "Your vote is missing. Ready comes before draft, then required, then oldest.",
        Tab::FollowUp => "You voted, and there is a new push, a reply or an open thread.",
        Tab::Mine => "One of your accounts opened these.",
    };
    let picked = s.pr_table.selected().next().map(str::to_owned);
    let open = pill(k, "Open review", Look::Primary)
        .disabled(picked.is_none())
        .on_press(move |s: &mut App, tx: &mut Tx| {
            if let Some(key) = &picked {
                s.open_pr_key(key);
                s.focus_screen(tx);
            }
        })
        .build(k)
        .key("open-review");
    let create = s.can_write().then(|| pill(k, "New pull request", Look::Outline).on_press(|s: &mut App, tx: &mut Tx| s.start_pull(tx)).build(k).key("new-pull"));
    let search_space = if narrow {
        span - 32.0
    } else {
        let free = (span - 32.0 - 390.0 - 64.0 - 125.0 - create_w).max(0.0);
        (free * 0.8).clamp(160.0, 420.0)
    };
    let placeholder = hint_for(search_space, &["Title, repo, author, ID or URLs", "Title, repo, ID or URL", "Title, repo or ID", "Search"]);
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
    let search = field(k, s.pr_search.focused, input);
    let bar = if narrow {
        col()
            .key("inbox-bar")
            .w_full()
            .px(16.0)
            .py(8.0)
            .gap(8.0)
            .child(row().w_full().h(36.0).gap(12.0).items_center().child(tabs).child(row().grow(1.0)).children(create).child(open))
            .child(search.w_full().clip_x())
    } else {
        row()
            .key("inbox-bar")
            .w_full()
            .h(52.0)
            .px(16.0)
            .gap(16.0)
            .items_center()
            .child(tabs)
            .child(search.w(0.0).grow(4.0).min_w(160.0).max_w(420.0).clip_x())
            .child(row().grow(1.0).min_w(0.0))
            .children(create)
            .child(open)
    };
    let searching = !s.pr_search.text.trim().is_empty();
    let hint = if searching { "Searching all loaded pull requests, in every tab." } else { hint };
    let kc = k.clone();
    let list = if s.needs_account() {
        no_account(k)
    } else if s.loading {
        empty(k, "Reading pull requests", "The list shows when Azure DevOps answers.")
    } else if s.pr_visible.is_empty() && searching {
        empty(k, "No pull request matches", "Only loaded pull requests are searched. Press Esc to clear the search.")
    } else if s.pr_visible.is_empty() {
        empty(k, "No pull requests here", if s.project.is_some() { "Look in another tab, or in all projects." } else { "Look in another tab." })
    } else {
        let mut table = Table::new(|s: &App| &s.pr_table, |s: &mut App| &mut s.pr_table, |s: &App| s.pr_visible.len(), |s: &App, i| Cow::Owned(s.pr_key(s.pr_visible[i])))
            .name("Pull requests")
            .cell(move |s: &App, i, column| {
                let pr = &s.prs[s.pr_visible[i]];
                match column {
                    "org" => Cell::text(pr.org.clone()).muted(),
                    "repo" => Cell::text(pr.repo.clone()).muted(),
                    "id" => Cell::text(pr.id.to_string()).mono(),
                    "title" => Cell::text(pr.title.clone()),
                    "flags" => Cell::el(flags(&kc, pr, s.unsent_in(&s.pr_key(s.pr_visible[i])), if s.tab == Tab::FollowUp { s.pr_news(pr) } else { None }, s.check_state(pr))),
                    "author" => Cell::el(person_avatar_fit(s, &kc, &pr.author, BODY, t.second, 22.0)),
                    "vote" => Cell::el(vote_mark(&kc, pr.my_vote)),
                    "threads" => Cell::text(pr.open_threads.to_string()).mono(),
                    _ => Cell::el(row().w_full().justify_end().help(format!("Created {}", short_time(&pr.created))).child(words(age(s, &pr.created), DATA, t.second))),
                }
            })
            .row(|_: &App, _, el| el)
            .on_open(|s: &mut App, key, tx| {
                s.open_pr_key(key);
                s.focus_screen(tx);
            })
            .on_sort(|s: &mut App, column, dir, _| s.sort_prs(column, dir == SortDir::Descending))
            .style(table_style(k))
            .scroll_bar(true);
        for col in columns(s, window - s.rail_w() - 16.0) {
            table = table.column(col);
        }
        table
            .build(s, k)
            .grow(1.0)
            .min_h(0.0)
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
        .child(words(format!("{} of {}", s.pr_visible.len(), s.prs_in_scope()), DATA, t.second));
    col().key("inbox").w_full().grow(1.0).min_h(0.0).child(bar).child(rule(k)).child(list).child(foot)
}
