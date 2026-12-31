use rune::{El, ScrollSpec, col, row};
use rune_kit::Kit;
use xtstack_core::model::{PrOverview, PrStatus, Vote};

use crate::app::{App, vote_label};
use crate::pull_requests::pr_activity_view::items;
use crate::pull_requests::pr_dialogs_view::{area, input};
use crate::pull_requests::pr_list_view::vote_mark;
use crate::pull_requests::pr_status_view::{conflict_panel, has_conflicts, state_line};
use crate::shell::sync_view::empty;
use crate::widgets::buttons::{primary_or_outline, quiet};
use crate::widgets::controls::{Look, avatar_at, card, chip, note, pill, rule, section_title, words};
use crate::widgets::theme::{space, tone};
use crate::widgets::type_styles::{body_long_style, body_style, data_style};

/// A card for one part of the overview, like Reviewers: a head with the title, an optional count
/// and quiet tools, then the body under a hairline. The card clips its body to its corners.
pub(crate) fn section(k: &Kit, title: &str, count: Option<usize>, key: &'static str, tools: Vec<El>, body: El) -> El {
    let t = tone(k.dark);
    let mut head = row()
        .w_full()
        .min_h(44.0)
        .px(space::LG)
        .py(space::SM)
        .gap(space::SM)
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
        .child(section_title(title.to_owned(), t.ink));
    if let Some(n) = count {
        head = head.child(words(n.to_string(), data_style(), t.second));
    }
    head = head.child(row().grow(1.0)).children(tools);
    card(k).key(key).child(head).child(body)
}

/// The rows of a card. A hairline sits between two rows, never above the first or below the last.
pub(crate) fn rows(k: &Kit, list: Vec<El>) -> El {
    let mut out = col().w_full();
    for (i, item) in list.into_iter().enumerate() {
        if i > 0 {
            out = out.child(rule(k));
        }
        out = out.child(item);
    }
    out
}

/// One row of a card: its text and actions. `rows` adds the hairline between rows.
pub(crate) fn line(key: String) -> El {
    row().key(key).w_full().min_h(36.0).px(space::LG).py(space::SM).gap(space::LG).items_center()
}

/// Inset content of a card that is not a row: a field, a note or a text block.
pub(crate) fn padded(child: El) -> El {
    col().w_full().px(space::LG).py(space::MD).child(child)
}

pub(crate) fn text(s: &App, k: &Kit, o: &PrOverview) -> El {
    let t = tone(k.dark);
    if let Some((title, body)) = &s.pulls.words {
        let problem = s.words_problem();
        let fields = col()
            .w_full()
            .gap(space::MD)
            .child(input(k, "pr-title-edit", "Title", "Enter a title", title, |s| s.pulls.words.as_mut().map(|w| &mut w.0), |_| (), |_| ()))
            .child(area(
                k,
                "pr-description-edit",
                "Description",
                "Markdown text",
                body,
                |s| s.pulls.words.as_mut().map(|w| &mut w.1),
                (6, 24),
            ))
            .children(problem.as_ref().map(|p| words(p.clone(), body_style(), t.danger)))
            .child(
                row()
                    .gap(space::MD)
                    .child(
                        primary_or_outline(k, "Review the text", problem.is_none())
                            .disabled(problem.is_some())
                            .on_press(|s: &mut App| s.plan_words())
                            .build(k)
                            .key("pr-words-review"),
                    )
                    .child(quiet(k, "pr-words-cancel", "Discard", "", |s, _| s.pulls.words = None)),
            );
        return section(k, "Title and description", None, "pr-text", Vec::new(), padded(fields));
    }
    let edit = (s.can_write() && o.status == PrStatus::Active).then(|| quiet(k, "pr-words", "Edit", "", |s, _| s.edit_words()));
    if o.description.trim().is_empty() {
        return section(k, "Description", None, "pr-text", edit.into_iter().collect(), padded(note(k, "No text.")));
    }
    let description =
        crate::widgets::prose_editor::prose(s, k, &o.description, body_long_style()).px(space::LG).py(space::MD).key("pr-description");
    section(k, "Description", None, "pr-text", edit.into_iter().collect(), description)
}

fn reviewers(s: &App, k: &Kit, o: &PrOverview) -> El {
    let t = tone(k.dark);
    let open = s.can_write() && o.status == PrStatus::Active;
    let mut entries: Vec<El> = Vec::new();
    if o.reviewers.is_empty() {
        entries.push(padded(note(k, "No reviewers.")));
    }
    for (i, reviewer) in o.reviewers.iter().enumerate() {
        let person = reviewer.person.clone();
        let shown = if reviewer.me { format!("{} (you)", person.name) } else { person.name.clone() };
        let mut top = row()
            .w_full()
            .gap(space::SM)
            .items_center()
            .child(avatar_at(s, k, &person.name, 22.0))
            .child(words(shown, body_style(), t.ink).w(0.0).grow(1.0).min_w(0.0).truncate());
        if open {
            top = top.child(quiet(k, "reviewer-remove", "Remove", "", move |s, _| s.plan_remove_reviewer(person.clone())));
        }
        let mut entry = col().key(format!("reviewer-{i}")).w_full().gap(space::XS).px(space::LG).py(space::MD).child(top);
        let mut vote = row().w_full().gap(space::SM).items_center();
        if reviewer.required {
            vote = vote.child(chip(k, "Required"));
        }
        vote = vote.child(if reviewer.declined {
            words("Declined", body_style(), t.second)
        } else if reviewer.vote == Vote::NoVote {
            words(vote_label(reviewer.vote), body_style(), t.second)
        } else {
            vote_mark(k, Some(reviewer.vote))
        });
        entry = entry.child(vote);
        entries.push(entry);
    }
    let mut body = col().w_full().child(rows(k, entries));
    if open {
        body = body.child(rule(k)).child(padded(input(
            k,
            "reviewer-search",
            "Add a reviewer",
            "Type a name",
            &s.pulls.person,
            |s| Some(&mut s.pulls.person),
            App::seek_reviewer,
            |_| (),
        )));
        let typed = s.pulls.person.text.trim();
        if typed.chars().count() >= 2 {
            let place = o.pr.key().place;
            let hits = s.match_people(&place, typed);
            let mut found: Vec<El> = Vec::new();
            if hits.is_empty() {
                found.push(padded(note(k, s.people_note(&place, typed)).key("reviewer-none")));
            }
            for (i, person) in
                hits.into_iter().filter(|p| !p.id.is_empty() && !o.reviewers.iter().any(|r| r.person.id == p.id)).take(6).enumerate()
            {
                let (must, may) = (person.clone(), person.clone());
                found.push(
                    col()
                        .key(format!("reviewer-hit-{i}"))
                        .w_full()
                        .gap(space::SM)
                        .px(space::LG)
                        .py(space::MD)
                        .child(
                            row().w_full().gap(space::SM).items_center().child(avatar_at(s, k, &person.name, 22.0)).child(
                                col()
                                    .w(0.0)
                                    .grow(1.0)
                                    .min_w(0.0)
                                    .child(words(person.name.clone(), body_style(), t.ink).truncate())
                                    .child(words(person.unique, body_style(), t.second).truncate()),
                            ),
                        )
                        .child(
                            row()
                                .w_full()
                                .gap(space::SM)
                                .items_center()
                                .flex_wrap()
                                .child(quiet(k, "add-optional", "Add optional", "", move |s, _| s.plan_reviewer(may.clone(), false)))
                                .child(quiet(k, "add-required", "Add required", "", move |s, _| s.plan_reviewer(must.clone(), true))),
                        ),
                );
            }
            if !found.is_empty() {
                body = body.child(rows(k, found));
            }
        }
    }
    section(k, "Reviewers", Some(o.reviewers.len()), "pr-reviewers", Vec::new(), body)
}

pub(crate) fn overview_missing(s: &App, k: &Kit) -> Option<El> {
    let t = tone(k.dark);
    if s.pulls.overview.is_some() {
        return None;
    }
    Some(match &s.pulls.error {
        Some(error) => col()
            .key("overview-error")
            .w_full()
            .grow(1.0)
            .items_center()
            .justify_center()
            .gap(space::MD)
            .child(words("The overview did not load", body_long_style(), t.ink))
            .child(words(error.clone(), body_style(), t.danger).wrap())
            .child(pill(k, "Try again", Look::Outline).on_press(|s: &mut App| s.need_overview()).build(k).key("overview-retry")),
        None => empty(k, "Reading the pull request", "Reviewers, policies and commits show here."),
    })
}

pub fn overview(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    if let Some(missing) = overview_missing(s, k) {
        return missing;
    }
    let t = tone(k.dark);
    let o = s.pulls.overview.as_ref().expect("overview checked above");
    let notes = o.notes.iter().enumerate().map(|(i, n)| words(n.clone(), body_style(), t.danger).key(format!("overview-note-{i}")).wrap());
    let sidebar = if s.window >= 1250.0 { 252.0 } else { 220.0 };
    let main = col()
        .key("pr-main")
        .w(0.0)
        .grow(1.0)
        .min_w(0.0)
        .gap(space::XL)
        .child(text(s, k, o))
        .child(items(s, k, o))
        .child(crate::pull_requests::pr_comments_view::comments(s, k, layer));
    let columns = row()
        .key("pr-columns")
        .w_full()
        .gap(space::XXXL)
        .items_start()
        .child(main)
        .child(col().key("pr-sidebar").w(sidebar).child(reviewers(s, k, o)));
    let body = col()
        .key("pr-overview-body")
        .w_full()
        .gap(space::XL)
        .child(state_line(s, k, o))
        .children((o.status == PrStatus::Active && has_conflicts(o)).then(|| conflict_panel(s, k, o)))
        .children(notes)
        .child(columns);
    col()
        .key("pr-overview")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .role("document")
        .label("Pull request overview")
        .focusable(true)
        .px(space::XL)
        .py(space::XL)
        .child(body)
}
