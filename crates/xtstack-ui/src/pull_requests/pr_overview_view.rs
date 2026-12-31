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
use crate::widgets::controls::{Look, avatar_at, chip, note, pill, rule, section_title, words};
use crate::widgets::theme::{space, tone};
use crate::widgets::type_styles::{body_long_style, body_style, data_style};

/// A Saira section head with an optional mono count, plus trailing quiet tools. The head sits on
/// the canvas so the hairline rows or field below carry the separation.
pub(crate) fn section(k: &Kit, title: &str, count: Option<usize>, key: &'static str, tools: Vec<El>) -> El {
    let t = tone(k.dark);
    let mut head = row().w_full().min_h(30.0).gap(space::MD).items_center().child(section_title(title.to_owned(), t.ink));
    if let Some(n) = count {
        head = head.child(words(n.to_string(), data_style(), t.second));
    }
    col().key(key).w_full().gap(space::MD).child(head.child(row().grow(1.0)).children(tools))
}

pub(crate) fn line(k: &Kit, key: String) -> El {
    row()
        .key(key)
        .w_full()
        .min_h(32.0)
        .py(space::XS)
        .gap(space::LG)
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], tone(k.dark).hairline)
}

pub(crate) fn text(s: &App, k: &Kit, o: &PrOverview) -> El {
    let t = tone(k.dark);
    if let Some((title, body)) = &s.pulls.words {
        let problem = s.words_problem();
        return section(k, "Title and description", None, "pr-text", Vec::new())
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
    }
    let edit = (s.can_write() && o.status == PrStatus::Active).then(|| quiet(k, "pr-words", "Edit", "", |s, _| s.edit_words()));
    if o.description.trim().is_empty() {
        let mut line = row()
            .key("pr-text")
            .w_full()
            .min_h(28.0)
            .gap(space::MD)
            .items_center()
            .child(section_title("Description", t.ink))
            .child(note(k, "No text."))
            .child(row().grow(1.0));
        if let Some(edit) = edit {
            line = line.child(edit);
        }
        return line;
    }
    let out = section(k, "Description", None, "pr-text", edit.into_iter().collect());
    out.child(crate::widgets::prose_editor::prose(s, k, &o.description, body_long_style()).key("pr-description"))
}

fn reviewers(s: &App, k: &Kit, o: &PrOverview) -> El {
    let t = tone(k.dark);
    let open = s.can_write() && o.status == PrStatus::Active;
    let mut out = col().key("pr-reviewers").w_full().fill(t.panel).border(1.0, t.hairline).child(
        row()
            .w_full()
            .px(space::LG)
            .py(space::MD)
            .gap(space::SM)
            .items_center()
            .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
            .child(section_title("Reviewers", t.ink))
            .child(words(o.reviewers.len().to_string(), data_style(), t.second)),
    );
    if o.reviewers.is_empty() {
        out = out.child(row().w_full().px(space::LG).py(space::MD).child(note(k, "No reviewers.")));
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
        let mut entry = col()
            .key(format!("reviewer-{i}"))
            .w_full()
            .gap(space::XS)
            .px(space::LG)
            .py(space::MD)
            .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
            .child(top);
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
        out = out.child(entry);
    }
    if !open {
        return out;
    }
    out = out.child(row().w_full().px(space::LG).py(space::MD).child(input(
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
        if hits.is_empty() {
            out = out.child(row().w_full().px(space::LG).pb(space::MD).child(note(k, s.people_note(&place, typed)).key("reviewer-none")));
        }
        for (i, person) in
            hits.into_iter().filter(|p| !p.id.is_empty() && !o.reviewers.iter().any(|r| r.person.id == p.id)).take(6).enumerate()
        {
            let (must, may) = (person.clone(), person.clone());
            out = out.child(
                col()
                    .key(format!("reviewer-hit-{i}"))
                    .w_full()
                    .gap(space::SM)
                    .px(space::LG)
                    .py(space::MD)
                    .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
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
    }
    out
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
        .child(rule(k))
        .child(text(s, k, o))
        .child(rule(k))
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
