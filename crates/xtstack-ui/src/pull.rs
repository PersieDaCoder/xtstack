use rune::{El, ScrollSpec, TextEdit, Tx, col, icon, row};
use rune_kit::{Dialog, Kit, TextArea, TextInput};
use xtstack_core::model::{CheckState, PrOverview, PrStatus, Vote};
use xtstack_core::write::Finish;

use crate::app::{App, PrPage, check_name, short_time, strategy_name, vote_label};
use crate::inbox::vote_mark;
use crate::parts::{
    Look, Picker, avatar_at, chip, dot, fact, field, label, note, person_avatar, picker_combobox,
    picker_full, pill, rule, section_title, words,
};
use crate::review::{primary_or_outline, quiet, quiet_if};
use crate::theme::{
    body_long_style, body_medium_style, body_small_style, body_style, data_style, heading_style,
    space, tone,
};
use crate::work::empty;

/// A Saira section head with an optional mono count, plus trailing quiet tools. The head sits on
/// the canvas so the hairline rows or field below carry the separation.
fn section(k: &Kit, title: &str, count: Option<usize>, key: &'static str, tools: Vec<El>) -> El {
    let t = tone(k.dark);
    let mut head = row()
        .w_full()
        .min_h(30.0)
        .gap(space::MD)
        .items_center()
        .child(section_title(title.to_owned(), t.ink));
    if let Some(n) = count {
        head = head.child(words(n.to_string(), data_style(), t.second));
    }
    col()
        .key(key)
        .w_full()
        .gap(space::MD)
        .child(head.child(row().grow(1.0)).children(tools))
}

fn line(k: &Kit, key: String) -> El {
    row()
        .key(key)
        .w_full()
        .min_h(32.0)
        .py(space::XS)
        .gap(space::LG)
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], tone(k.dark).hairline)
}

pub fn check_box(
    k: &Kit,
    key: &'static str,
    name: &'static str,
    on: bool,
    flip: fn(&mut App),
) -> El {
    let t = tone(k.dark);
    row()
        .key(key)
        .h(28.0)
        .gap(space::MD)
        .items_center()
        .role("checkbox")
        .checked(on)
        .label(name)
        .focusable(true)
        .on_press(move |s: &mut App| flip(s))
        .child(
            row()
                .size(16.0, 16.0)
                .items_center()
                .justify_center()
                .radius(2.0)
                .border(1.0, if on { t.ink } else { t.outline })
                .children(on.then(|| dot(t.marker))),
        )
        .child(words(name, body_style(), t.ink))
}

pub fn input(
    k: &Kit,
    key: &'static str,
    name: &'static str,
    hint: &'static str,
    edit: &TextEdit,
    get: fn(&mut App) -> Option<&mut TextEdit>,
    changed: fn(&mut App),
    enter: fn(&mut App),
) -> El {
    let input = TextInput::new(edit)
        .plain()
        .width(None)
        .placeholder(hint)
        .label(name)
        .on_edit_opt(move |s: &mut App| get(s))
        .on_change(move |s: &mut App, _| changed(s))
        .on_key_preview(move |s: &mut App, ev, _: &mut Tx| {
            let hit = ev.key == rune::Key::Enter && !ev.mods.cmd;
            if hit {
                enter(s);
            }
            hit
        })
        .build(k)
        .key(key)
        .label(name);
    field(k, edit.focused, input).clip_x()
}

pub fn area(
    k: &Kit,
    key: &'static str,
    name: &'static str,
    hint: &'static str,
    edit: &TextEdit,
    get: fn(&mut App) -> Option<&mut TextEdit>,
    rows: (usize, usize),
) -> El {
    let input = TextArea::new(edit)
        .plain()
        .width(None)
        .auto_grow(rows.0, rows.1)
        .return_inserts_newline(true)
        .label(name)
        .placeholder(hint)
        .on_edit_opt(move |s: &mut App| get(s))
        .build(k)
        .key(key)
        .label(name);
    field(k, edit.focused, input)
}

fn check_color(k: &Kit, state: CheckState) -> (rune::Color, rune::Color) {
    let t = tone(k.dark);
    match state {
        CheckState::Approved => (t.active_dot, t.active),
        CheckState::Rejected | CheckState::Broken => (t.danger, t.danger),
        CheckState::NotApplicable => (t.second, t.second),
        _ => (t.ink, t.ink),
    }
}

fn has_conflicts(o: &PrOverview) -> bool {
    if o.merge.is_empty() {
        o.pr.conflicts
    } else {
        o.merge == "conflicts"
    }
}

/// A quiet destructive action: sentence case, danger ink, no ring, with a soft danger tint on
/// hover. Abandon stays a secondary action but is visibly different from neutral chrome.
fn quiet_danger(
    k: &Kit,
    key: &'static str,
    name: &'static str,
    help: &'static str,
    act: impl Fn(&mut App, &mut Tx) + 'static,
) -> El {
    let t = tone(k.dark);
    let action = row()
        .key(key)
        .min_w(28.0)
        .h(28.0)
        .px(space::XS)
        .items_center()
        .radius(2.0)
        .hover_fill(t.danger.alpha(if k.dark { 0.08 } else { 0.06 }))
        .role("button")
        .label(name.to_owned())
        .focusable(true)
        .on_press(act)
        .child(words(name.to_owned(), body_medium_style(), t.danger));
    if help.is_empty() {
        action
    } else {
        action.help(help)
    }
}

/// The explicit Auto-complete row. It always states On/Off/Not available — the old state line
/// only drew a chip when auto-complete was on, so its absence was indistinguishable from "off".
/// The button is a real Turn on / Turn off control: Turn on opens the merge-options dialog and
/// then the write preview; Turn off opens the cancel preview. Completed and abandoned pull
/// requests say why the control is unavailable, and draft pull requests say to publish first.
fn auto_line(s: &App, k: &Kit, o: &PrOverview, blockers: usize, falling: bool) -> El {
    let t = tone(k.dark);
    let active = o.status == PrStatus::Active;
    let on = active && !o.pr.draft && o.auto_complete.is_some();
    let state = if !active {
        "Not available"
    } else if on {
        "On"
    } else {
        "Off"
    };
    let chip = row()
        .key("pr-auto-state")
        .h(20.0)
        .px(space::MD)
        .gap(space::XS)
        .items_center()
        .radius(2.0)
        .fill(if on {
            t.active.alpha(if k.dark { 0.12 } else { 0.09 })
        } else {
            t.ink.alpha(if k.dark { 0.05 } else { 0.04 })
        })
        .border(1.0, if on { t.active.alpha(0.42) } else { t.hairline });
    let chip = if on {
        chip.child(dot(t.active))
    } else if active {
        chip.child(row().size(6.0, 6.0).radius(3.0).border(1.0, t.third))
    } else {
        chip.child(row().w(6.0).h(1.5).fill(t.third))
    };
    let chip = chip.child(label(state, if active { t.ink } else { t.second }));
    let mut help = match o.status {
        PrStatus::Completed => {
            "Completed pull requests cannot be auto-completed or abandoned.".to_owned()
        }
        PrStatus::Abandoned => {
            "This pull request is abandoned. Reactivate it to change auto-complete or abandon it."
                .to_owned()
        }
        PrStatus::Active if on => {
            let by = o
                .auto_complete
                .as_ref()
                .map(|p| p.name.clone())
                .unwrap_or_else(|| "someone".into());
            if falling {
                format!("Set by {by}. Blocked by merge conflicts.")
            } else if blockers > 0 {
                format!(
                    "Set by {by}. {blockers} required {} still pending.",
                    if blockers == 1 {
                        "check is"
                    } else {
                        "checks are"
                    }
                )
            } else {
                format!("Set by {by}. Azure DevOps completes it when its policies pass.")
            }
        }
        PrStatus::Active if o.pr.draft => {
            "Publish this draft before setting auto-complete.".to_owned()
        }
        PrStatus::Active => {
            "Off. Turn it on to let Azure DevOps complete this pull request when its policies pass."
                .to_owned()
        }
    };
    if active && !s.can_write() {
        help.push_str(" This window cannot write.");
    }
    let mut out = row()
        .key("pr-auto")
        .w_full()
        .gap(space::MD)
        .items_center()
        .role("group")
        .label("Auto-complete")
        .child(label("Auto-complete", t.second))
        .child(chip);
    out = out.child(
        col()
            .w(0.0)
            .grow(1.0)
            .min_w(0.0)
            .child(words(help, body_style(), t.second).wrap()),
    );
    if s.can_write() && active {
        out = if o.pr.draft {
            out.child(
                pill(k, "Turn on", Look::Outline)
                    .disabled(true)
                    .help("Publish this draft before setting auto-complete.")
                    .on_press(|_: &mut App| {})
                    .build(k)
                    .key("pr-auto-set"),
            )
        } else if on {
            out.child(
                pill(k, "Turn off", Look::Outline)
                    .help("Cancel auto-complete; the pull request stays active and becomes manual.")
                    .on_press(|s: &mut App| s.plan_finish(Finish::CancelAutoComplete))
                    .build(k)
                    .key("pr-auto-cancel"),
            )
        } else {
            out.child(
                pill(k, "Turn on", Look::Outline)
                    .help("Auto-complete: choose merge options, then confirm in the write preview.")
                    .on_press(|s: &mut App| s.start_merge(true))
                    .build(k)
                    .key("pr-auto-set"),
            )
        };
    }
    out
}

fn state_line(s: &App, k: &Kit, o: &PrOverview) -> El {
    let t = tone(k.dark);
    let blockers = o.blockers().count();
    let falling = has_conflicts(o);
    let text = match o.status {
        PrStatus::Completed => "Completed".to_owned(),
        PrStatus::Abandoned => "Abandoned".to_owned(),
        PrStatus::Active if falling => "Merge conflicts".to_owned(),
        PrStatus::Active if o.pr.draft => "Draft".to_owned(),
        PrStatus::Active if blockers > 0 => format!(
            "{blockers} required {} not passed",
            if blockers == 1 {
                "check has"
            } else {
                "checks have"
            }
        ),
        PrStatus::Active => "Ready to complete".to_owned(),
    };
    let bad = o.status == PrStatus::Active
        && (falling || o.checks.iter().any(|c| c.blocking && c.failed()));
    let mut out = row()
        .key("pr-state")
        .w_full()
        .gap(space::MD)
        .items_center()
        .flex_wrap()
        .child(words(text, body_long_style(), if bad { t.danger } else { t.ink }).key("pr-status"));
    if o.status == PrStatus::Active && o.pr.draft && falling {
        out = out.child(chip(k, "Draft").key("pr-draft-chip"));
    }
    out = out.child(row().grow(1.0));
    if s.can_write() {
        match o.status {
            PrStatus::Active => {
                out = out.child(quiet(
                    k,
                    "pr-draft",
                    if o.pr.draft {
                        "Publish"
                    } else {
                        "Mark as draft"
                    },
                    "",
                    |s, _| s.plan_draft(),
                ));
                out = out.child(quiet_danger(
                    k,
                    "pr-abandon",
                    "Abandon",
                    "Abandon this pull request. It can be reactivated while it stays open here.",
                    |s, _| s.plan_finish(Finish::Abandon),
                ));
                if !o.pr.draft {
                    let ready = blockers == 0 && !falling;
                    out = out.child(
                        pill(k, "Complete", Look::Outline)
                            .disabled(!ready)
                            .on_press(|s: &mut App| s.start_merge(false))
                            .build(k)
                            .key("pr-complete"),
                    );
                }
            }
            PrStatus::Abandoned => {
                out = out.child(
                    pill(k, "Reactivate", Look::Outline)
                        .help("Reactivate this pull request so it is active again")
                        .on_press(|s: &mut App| s.plan_finish(Finish::Reactivate))
                        .build(k)
                        .key("pr-reactivate"),
                );
            }
            PrStatus::Completed => {}
        }
    }
    col()
        .w_full()
        .gap(space::MD)
        .child(out)
        .child(auto_line(s, k, o, blockers, falling))
}

fn text(s: &App, k: &Kit, o: &PrOverview) -> El {
    let t = tone(k.dark);
    if let Some((title, body)) = &s.pulls.words {
        let problem = s.words_problem();
        return section(k, "Title and description", None, "pr-text", Vec::new())
            .child(input(
                k,
                "pr-title-edit",
                "Title",
                "Enter a title",
                title,
                |s| s.pulls.words.as_mut().map(|w| &mut w.0),
                |_| (),
                |_| (),
            ))
            .child(area(
                k,
                "pr-description-edit",
                "Description",
                "Markdown text",
                body,
                |s| s.pulls.words.as_mut().map(|w| &mut w.1),
                (6, 24),
            ))
            .children(
                problem
                    .as_ref()
                    .map(|p| words(p.clone(), body_style(), t.danger)),
            )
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
                    .child(quiet(k, "pr-words-cancel", "Discard", "", |s, _| {
                        s.pulls.words = None
                    })),
            );
    }
    let edit = (s.can_write() && o.status == PrStatus::Active)
        .then(|| quiet(k, "pr-words", "Edit", "", |s, _| s.edit_words()));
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
    let out = section(
        k,
        "Description",
        None,
        "pr-text",
        edit.into_iter().collect(),
    );
    out.child(crate::text::prose(s, k, &o.description, body_long_style()).key("pr-description"))
}

fn reviewers(s: &App, k: &Kit, o: &PrOverview) -> El {
    let t = tone(k.dark);
    let open = s.can_write() && o.status == PrStatus::Active;
    let mut out = col()
        .key("pr-reviewers")
        .w_full()
        .fill(t.panel)
        .border(1.0, t.hairline)
        .child(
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
        out = out.child(
            row()
                .w_full()
                .px(space::LG)
                .py(space::MD)
                .child(note(k, "No reviewers.")),
        );
    }
    for (i, reviewer) in o.reviewers.iter().enumerate() {
        let person = reviewer.person.clone();
        let shown = if reviewer.me {
            format!("{} (you)", person.name)
        } else {
            person.name.clone()
        };
        let mut top = row()
            .w_full()
            .gap(space::SM)
            .items_center()
            .child(avatar_at(s, k, &person.name, 22.0))
            .child(
                words(shown, body_style(), t.ink)
                    .w(0.0)
                    .grow(1.0)
                    .min_w(0.0)
                    .truncate(),
            );
        if open {
            top = top.child(quiet(k, "reviewer-remove", "Remove", "", move |s, _| {
                s.plan_remove_reviewer(person.clone())
            }));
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
            out = out.child(
                row()
                    .w_full()
                    .px(space::LG)
                    .pb(space::MD)
                    .child(note(k, s.people_note(&place, typed)).key("reviewer-none")),
            );
        }
        for (i, person) in hits
            .into_iter()
            .filter(|p| !p.id.is_empty() && !o.reviewers.iter().any(|r| r.person.id == p.id))
            .take(6)
            .enumerate()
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
                        row()
                            .w_full()
                            .gap(space::SM)
                            .items_center()
                            .child(avatar_at(s, k, &person.name, 22.0))
                            .child(
                                col()
                                    .w(0.0)
                                    .grow(1.0)
                                    .min_w(0.0)
                                    .child(
                                        words(person.name.clone(), body_style(), t.ink).truncate(),
                                    )
                                    .child(words(person.unique, body_style(), t.second).truncate()),
                            ),
                    )
                    .child(
                        row()
                            .w_full()
                            .gap(space::SM)
                            .items_center()
                            .flex_wrap()
                            .child(quiet(k, "add-optional", "Add optional", "", move |s, _| {
                                s.plan_reviewer(may.clone(), false)
                            }))
                            .child(quiet(k, "add-required", "Add required", "", move |s, _| {
                                s.plan_reviewer(must.clone(), true)
                            })),
                    ),
            );
        }
    }
    out
}

fn checks(s: &App, k: &Kit, o: &PrOverview) -> El {
    let t = tone(k.dark);
    let builds: Vec<_> = o.checks.iter().filter(|c| c.build.is_some()).collect();
    let extra = s
        .pulls
        .builds
        .iter()
        .filter(|b| builds.iter().all(|c| c.build != Some(b.id)))
        .count();
    let mut out = section(
        k,
        "Builds",
        Some(builds.len() + extra),
        "pr-checks",
        Vec::new(),
    );
    if builds.is_empty() && extra == 0 {
        out = out.child(note(k, "No builds."));
    }
    let mut order = builds.clone();
    order.sort_by_key(|c| (!c.failed(), c.passes(), !c.blocking));
    for (i, check) in order.into_iter().enumerate() {
        let (mark, ink) = check_color(k, check.state);
        let mut entry = line(k, format!("check-{i}"))
            .child(
                row()
                    .w(112.0)
                    .gap(space::SM)
                    .items_center()
                    .child(dot(mark))
                    .child(words(check_name(check.state), body_style(), ink)),
            )
            .child(
                col()
                    .w(0.0)
                    .grow(1.0)
                    .min_w(0.0)
                    .child(words(check.name.clone(), body_style(), t.ink).wrap()),
            )
            .children((!check.blocking).then(|| words("Optional", body_style(), t.second)));
        let url = check.url.clone().or_else(|| {
            check
                .build
                .and_then(|id| s.pulls.builds.iter().find(|b| b.id == id))
                .map(|b| b.url.clone())
        });
        if let Some(url) = url {
            entry = entry.child(quiet(k, "check-open", "Open", "", move |s, tx| {
                crate::item::browse(s, tx, &url)
            }));
        }
        out = out.child(entry);
    }
    for build in &s.pulls.builds {
        if builds.iter().any(|c| c.build == Some(build.id)) {
            continue;
        }
        let bad = build.result == "failed";
        let result = if build.result.is_empty() {
            build.status.clone()
        } else {
            build.result.clone()
        };
        let url = build.url.clone();
        out = out.child(
            line(k, format!("build-{}", build.id))
                .child(
                    row()
                        .w(112.0)
                        .gap(space::SM)
                        .items_center()
                        .child(dot(if bad { t.danger } else { t.active_dot }))
                        .child(
                            words(result, body_style(), if bad { t.danger } else { t.ink })
                                .truncate(),
                        ),
                )
                .child(
                    col().w(0.0).grow(1.0).min_w(0.0).child(
                        words(
                            format!("{} {}", build.name, build.number),
                            body_style(),
                            t.ink,
                        )
                        .truncate(),
                    ),
                )
                .child(words(short_time(&build.finished), data_style(), t.second))
                .child(quiet(k, "build-open", "Open", "", move |s, tx| {
                    crate::item::browse(s, tx, &url)
                })),
        );
    }
    out
}

fn items(s: &App, k: &Kit, o: &PrOverview) -> El {
    let t = tone(k.dark);
    let mut out = section(k, "Work items", Some(o.items.len()), "pr-items", Vec::new());
    if o.items.is_empty() {
        out = out.child(note(k, "No linked work items."));
    }
    for (i, item) in o.items.iter().enumerate() {
        let (open, cut) = (item.clone(), item.clone());
        let mut entry = line(k, format!("pr-item-{i}"))
            .child(words(item.id.to_string(), data_style(), t.second))
            .child(
                col()
                    .w(0.0)
                    .grow(1.0)
                    .min_w(0.0)
                    .child(words(item.title.clone(), body_style(), t.ink).wrap()),
            )
            .child(crate::parts::status(k, &item.state))
            .child(quiet(k, "pr-item-open", "Open", "", move |s, tx| {
                s.open_reference(&open, tx)
            }));
        if s.can_write() {
            entry = entry.child(quiet(k, "pr-item-cut", "Unlink", "", move |s, _| {
                s.plan_unlink(&cut)
            }));
        }
        out = out.child(entry);
    }
    if s.can_write() {
        out = out.child(
            row()
                .w_full()
                .gap(space::MD)
                .items_center()
                .child(col().w(0.0).grow(1.0).min_w(0.0).child(input(
                    k,
                    "pr-link",
                    "Link work items",
                    "Link work items: IDs or URLs",
                    &s.pulls.link,
                    |s| Some(&mut s.pulls.link),
                    |_| (),
                    App::plan_link_items,
                )))
                .child(quiet_if(
                    k,
                    "pr-link-add",
                    "Link",
                    "",
                    !s.pulls.link.text.trim().is_empty(),
                    |s, _| s.plan_link_items(),
                )),
        );
    }
    out
}

fn commits(s: &App, k: &Kit, o: &PrOverview) -> El {
    let t = tone(k.dark);
    let mut out = section(
        k,
        "Commits",
        Some(o.commits.len()),
        "pr-commits",
        Vec::new(),
    );
    for (i, commit) in o.commits.iter().take(40).enumerate() {
        out = out.child(
            line(k, format!("commit-{i}"))
                .child(words(
                    commit.sha.get(..8).unwrap_or(&commit.sha).to_owned(),
                    data_style(),
                    t.second,
                ))
                .child(
                    col()
                        .w(0.0)
                        .grow(1.0)
                        .min_w(0.0)
                        .child(
                            words(
                                commit.message.lines().next().unwrap_or_default().to_owned(),
                                body_style(),
                                t.ink,
                            )
                            .truncate(),
                        )
                        .child(person_avatar(
                            s,
                            k,
                            &commit.author,
                            body_style(),
                            t.second,
                            22.0,
                        )),
                )
                .child(words(short_time(&commit.when), data_style(), t.second)),
        );
    }
    out
}

fn pushes(s: &App, k: &Kit, o: &PrOverview) -> El {
    let t = tone(k.dark);
    let latest = o.latest();
    let mut out = section(
        k,
        "Pushes",
        Some(o.iterations.len()),
        "pr-pushes",
        Vec::new(),
    );
    for push in o.iterations.iter().rev().take(20) {
        let id = push.id;
        let mut entry = line(k, format!("push-{id}"))
            .child(words(format!("Push {id}"), body_style(), t.ink))
            .child(col().w(0.0).grow(1.0).min_w(0.0).child(person_avatar(
                s,
                k,
                &push.author.name,
                body_style(),
                t.second,
                22.0,
            )));
        if o.reviewed == Some(id) {
            entry = entry.child(chip(k, "Your last comment"));
        }
        entry = entry.child(words(short_time(&push.when), data_style(), t.second));
        if id < latest && !s.pr_loading {
            entry = entry.child(quiet(k, "push-since", "Changes since", "", move |s, _| {
                s.show_page(PrPage::Files);
                s.compare(id, latest);
            }));
        }
        out = out.child(entry);
    }
    out
}

fn overview_missing(s: &App, k: &Kit) -> Option<El> {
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
            .child(
                pill(k, "Try again", Look::Outline)
                    .on_press(|s: &mut App| s.need_overview())
                    .build(k)
                    .key("overview-retry"),
            ),
        None => empty(
            k,
            "Reading the pull request",
            "Reviewers, policies and commits show here.",
        ),
    })
}

fn conflict_label(kind: &str) -> &'static str {
    match kind {
        "editEdit" => "Edited in both branches",
        "addAdd" => "Added in both branches",
        "renameRename" => "Renamed in both branches",
        "editDelete" | "deleteEdit" => "Edited on one branch, deleted on the other",
        "renameDelete" | "deleteRename" => "Renamed on one branch, deleted on the other",
        "fileDirectory" | "directoryFile" | "folderFile" | "fileFolder" => "File and folder clash",
        _ => "Conflicting change",
    }
}

const CONFLICT_FILES_SHOWN: usize = 5;

fn conflict_panel(s: &App, k: &Kit, o: &PrOverview) -> El {
    let t = tone(k.dark);
    let total = o.conflicts.total.max(o.conflicts.files.len() as u32);
    let heading = match total {
        0 => "Merge conflicts".to_owned(),
        1 => format!("1 file conflicts with {}", o.pr.target_branch),
        n => format!("{n} files conflict with {}", o.pr.target_branch),
    };
    let heading_help = heading.clone();
    let mut panel = col()
        .key("pr-conflict-panel")
        .w_full()
        .gap(space::MD)
        .px(space::LG)
        .py(space::DENSE)
        .fill(t.panel)
        // A flat Night Band field with the blocker's 2px error rule; no tinted, rounded box.
        // The hairline rows below carry the bottom edge, so the alarm colour only marks the rule.
        .border_sides([0.0, 0.0, 0.0, 2.0], t.danger)
        .child(
            row()
                .w_full()
                .gap(space::MD)
                .items_center()
                .child(icon(&crate::icons::WARNING, 15.0).color(t.danger))
                .child(words(heading, heading_style(), t.danger).key("pr-conflict-heading").w(0.0).grow(1.0).min_w(0.0).wrap_anywhere().help(heading_help)),
        )
        .child(words("This pull request cannot merge until the conflicts are resolved.", body_style(), t.ink).key("pr-conflict-summary").wrap())
        .child(
            words(
                format!(
                    "Resolve the conflicts on {} against {}, commit the resolution and push the branch. Azure DevOps checks the merge again automatically.",
                    o.pr.source_branch, o.pr.target_branch
                ),
                body_style(),
                t.second,
            )
            .key("pr-conflict-fix")
            .wrap(),
        );
    if o.pr.draft {
        panel = panel.child(words("This pull request is also a draft. Publish it when the conflicts are resolved and it is ready for review.", body_style(), t.second).key("pr-conflict-draft").wrap());
    }
    let files = &o.conflicts.files;
    let shown = if s.pulls.conflicts_open {
        files.len()
    } else {
        files.len().min(CONFLICT_FILES_SHOWN)
    };
    let capped = files.len() < total as usize;
    let toggle = if !files.is_empty() && files.len() > shown {
        let label = if capped {
            format!("Show all {} listed files", files.len())
        } else {
            format!("Show all {} files", files.len())
        };
        Some((label, true))
    } else if files.len() > CONFLICT_FILES_SHOWN && s.pulls.conflicts_open {
        Some(("Show fewer".to_owned(), false))
    } else {
        None
    };
    let mut actions = row()
        .w_full()
        .gap(space::MD)
        .items_center()
        .child(row().grow(1.0));
    if let Some((label, open_all)) = toggle {
        actions = actions.child(quiet(k, "pr-conflicts-toggle", &label, "", move |s, _| {
            s.pulls.conflicts_open = open_all
        }));
    }
    let url = o.url.clone();
    actions = actions.child(quiet(
        k,
        "pr-conflicts-open",
        "Open in Azure DevOps",
        "Resolve the merge conflicts on the source branch, then push it",
        move |s, tx| crate::item::browse(s, tx, &url),
    ));
    panel = panel.child(actions);
    if !files.is_empty() {
        let mut list = col().key("pr-conflict-files").w_full();
        for (i, file) in files.iter().take(shown).enumerate() {
            let path = file.path.clone();
            list = list.child(
                row()
                    .key(format!("conflict-file-{i}"))
                    .w_full()
                    .min_w(0.0)
                    .py(space::XS)
                    .gap(space::LG)
                    .items_center()
                    .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
                    .child(
                        words(path.clone(), data_style(), t.ink)
                            .w(0.0)
                            .grow(1.0)
                            .min_w(0.0)
                            .truncate()
                            .help(path),
                    )
                    .child(
                        words(conflict_label(&file.kind), body_small_style(), t.second).truncate(),
                    ),
            );
        }
        panel = panel.child(list);
    }
    if capped && !files.is_empty() {
        panel = panel.child(
            words(format!("Only the first {} of {total} conflicting files could be read. Open the pull request in Azure DevOps for the rest.", files.len()), body_small_style(), t.second).key("pr-conflict-more").wrap(),
        );
    }
    panel
}

pub fn overview(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    if let Some(missing) = overview_missing(s, k) {
        return missing;
    }
    let t = tone(k.dark);
    let o = s.pulls.overview.as_ref().expect("overview checked above");
    let notes = o.notes.iter().enumerate().map(|(i, n)| {
        words(n.clone(), body_style(), t.danger)
            .key(format!("overview-note-{i}"))
            .wrap()
    });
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
        .child(crate::review::comments(s, k, layer));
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
        .children(
            (o.status == PrStatus::Active && has_conflicts(o)).then(|| conflict_panel(s, k, o)),
        )
        .children(notes)
        .child(columns);
    col()
        .key("pr-overview")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .role("document")
        .label("Pull request overview")
        .focusable(true)
        .px(space::XL)
        .py(space::XL)
        .child(body)
}

pub fn activity(s: &App, k: &Kit, _: &mut Vec<El>) -> El {
    if let Some(missing) = overview_missing(s, k) {
        return missing;
    }
    let o = s.pulls.overview.as_ref().expect("overview checked above");
    let body = col()
        .w_full()
        .gap(space::XL)
        .child(checks(s, k, o))
        .child(pushes(s, k, o))
        .child(commits(s, k, o));
    col()
        .key("pr-activity")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .role("document")
        .label("Pull request activity")
        .focusable(true)
        .px(space::XL)
        .py(space::XL)
        .child(body)
}

pub fn merge_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    if s.plan.is_some() {
        return;
    }
    let t = tone(k.dark);
    let (Some(merge), Some(o)) = (&s.pulls.merge, &s.pulls.overview) else {
        return;
    };
    let choices: Vec<_> = o
        .strategies
        .iter()
        .map(|x| (strategy_name(*x).to_owned(), *x == merge.strategy))
        .collect();
    let choose = Picker {
        key: "merge-type",
        name: "Merge type",
        caption: strategy_name(merge.strategy).into(),
        options: choices,
        choose: |s, i| {
            if let (Some(strategy), Some(merge)) = (
                s.pulls
                    .overview
                    .as_ref()
                    .and_then(|o| o.strategies.get(i).copied()),
                &mut s.pulls.merge,
            ) {
                merge.strategy = strategy;
            }
        },
    };
    let kind = picker_combobox(s, k, choose, layer);
    let waiting = o.blockers().map(|c| c.name.clone()).collect::<Vec<_>>();
    let conflicts = has_conflicts(o);
    let body = col()
        .key("merge-body")
        .w_full()
        .px(space::XXL)
        .pb(space::XXL)
        .gap(space::LG)
        .child(
            words(
                format!("{} into {}", o.pr.source_branch, o.pr.target_branch),
                body_long_style(),
                t.ink,
            )
            .wrap(),
        )
        .children(conflicts.then(|| {
            words(
                "Merge conflicts: this pull request cannot merge until they are resolved.",
                body_style(),
                t.danger,
            )
            .key("merge-conflicts")
            .wrap()
        }))
        .children((!waiting.is_empty()).then(|| {
            words(
                format!("Not passed yet: {}.", waiting.join(", ")),
                body_style(),
                t.second,
            )
            .wrap()
        }))
        .child(fact(k, "Merge type", row().child(kind)))
        .child(check_box(
            k,
            "merge-delete",
            "Delete source branch",
            merge.delete_source,
            |s| {
                if let Some(m) = &mut s.pulls.merge {
                    m.delete_source = !m.delete_source;
                }
            },
        ))
        .child(check_box(
            k,
            "merge-close",
            "Complete linked work items",
            merge.close_items,
            |s| {
                if let Some(m) = &mut s.pulls.merge {
                    m.close_items = !m.close_items;
                }
            },
        ))
        .child(
            col()
                .w_full()
                .gap(space::XS)
                .child(label("Merge message", t.second))
                .child(area(
                    k,
                    "merge-message",
                    "Merge message",
                    "Empty uses the message of Azure DevOps",
                    &merge.message,
                    |s| s.pulls.merge.as_mut().map(|m| &mut m.message),
                    (2, 8),
                )),
        );
    let foot = row()
        .w_full()
        .gap(space::MD)
        .child(row().grow(1.0))
        .child(quiet(k, "merge-cancel", "Cancel", "", |s, _| s.pulls.merge = None).autofocus())
        .child(
            pill(k, "Review", Look::Primary)
                .on_press(|s: &mut App| s.plan_merge())
                .build(k)
                .key("merge-review"),
        );
    Dialog::new(
        "merge",
        if merge.auto {
            "AUTO-COMPLETE"
        } else {
            "COMPLETE"
        },
    )
    .open(true)
    .width(560.0)
    .fit()
    .body_scrollable(true)
    .child(body)
    .footer(foot)
    .on_close(|s: &mut App| s.pulls.merge = None)
    .build(k, layer);
}

fn branch_box(
    s: &App,
    k: &Kit,
    key: &'static str,
    name: &'static str,
    chosen: &str,
    edit: &TextEdit,
    source: bool,
) -> El {
    let t = tone(k.dark);
    if !chosen.is_empty() {
        let change = quiet(k, format!("{key}-change"), "Change", "", move |s, tx| {
            if let Some(new) = &mut s.pulls.new {
                if source {
                    new.source.clear()
                } else {
                    new.target.clear()
                }
            }
            tx.focus_when_shown(key, true);
        });
        return fact(
            k,
            name,
            row()
                .w_full()
                .gap(space::MD)
                .items_center()
                .child(words(chosen.to_owned(), data_style(), t.ink).key(format!("{key}-chosen")))
                .child(change),
        );
    }
    let get: fn(&mut App) -> Option<&mut TextEdit> = if source {
        |s| s.pulls.new.as_mut().map(|n| &mut n.branch)
    } else {
        |s| s.pulls.new.as_mut().map(|n| &mut n.onto)
    };
    let changed: fn(&mut App) = if source {
        |s| s.seek_branch(true)
    } else {
        |s| s.seek_branch(false)
    };
    let enter: fn(&mut App) = if source {
        |s| s.pick_branch(true, 0)
    } else {
        |s| s.pick_branch(false, 0)
    };
    let mut out = col().w_full().child(input(
        k,
        key,
        name,
        "Type a part of the branch name",
        edit,
        get,
        changed,
        enter,
    ));
    for (i, branch) in s.branches(&edit.text).into_iter().enumerate() {
        out = out.child(
            row()
                .key(format!("{key}-{i}"))
                .w_full()
                .h(28.0)
                .px(space::SM)
                .items_center()
                .hover_fill(t.ink.alpha(0.06))
                .role("button")
                .label(branch.clone())
                .focusable(true)
                .on_press(move |s: &mut App| s.pick_branch(source, i))
                .child(words(branch, data_style(), t.ink).truncate()),
        );
    }
    fact(k, name, out)
}

pub fn create_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    if s.plan.is_some() || !s.pulls.open {
        return;
    }
    let t = tone(k.dark);
    let Some(new) = &s.pulls.new else { return };
    let places = s
        .projects
        .iter()
        .map(|p| {
            (
                format!("{} / {}", p.org, p.project),
                p.org == new.place.org && p.project == new.place.project,
            )
        })
        .collect();
    let place = picker_full(
        s,
        k,
        Picker {
            key: "pull-place",
            name: "Project",
            caption: format!("{} / {}", new.place.org, new.place.project),
            options: places,
            choose: |s, i| s.set_pull_place(i),
        },
        layer,
        498.0,
    );
    let repos = s
        .pull_repos()
        .iter()
        .map(|r| (r.name.clone(), r.name == new.repo))
        .collect();
    let choose = |s: &mut App, i: usize| {
        if let Some(name) = s.pull_repos().get(i).map(|r| r.name.clone()) {
            s.set_pull_repo(&name);
        }
    };
    let repo = picker_full(
        s,
        k,
        Picker {
            key: "pull-repo",
            name: "Repository",
            caption: if new.repo.is_empty() {
                "Choose".into()
            } else {
                new.repo.clone()
            },
            options: repos,
            choose,
        },
        layer,
        498.0,
    );
    let mut body = col()
        .key("pull-body")
        .w_full()
        .px(space::XXL)
        .pb(space::XXL)
        .gap(space::LG)
        .child(fact(k, "Project", row().w_full().child(place)))
        .child(fact(k, "Repository", row().w_full().child(repo)));
    if let Some(error) = s.repos_problem() {
        body = body.child(
            words(error, body_style(), t.danger)
                .key("pull-repos-error")
                .wrap(),
        );
    }
    if !new.repo.is_empty() {
        body = body
            .child(branch_box(
                s,
                k,
                "pull-source",
                "From",
                &new.source,
                &new.branch,
                true,
            ))
            .child(branch_box(
                s,
                k,
                "pull-target",
                "Into",
                &new.target,
                &new.onto,
                false,
            ));
    }
    body = body
        .child(rule(k))
        .child(input(
            k,
            "pull-title",
            "Title",
            "Enter a title",
            &new.title,
            |s| s.pulls.new.as_mut().map(|n| &mut n.title),
            |_| (),
            |_| (),
        ))
        .child(area(
            k,
            "pull-description",
            "Description",
            "Description in Markdown",
            &new.description,
            |s| s.pulls.new.as_mut().map(|n| &mut n.description),
            (4, 14),
        ))
        .child(input(
            k,
            "pull-items",
            "Work items",
            "Work item IDs",
            &new.items,
            |s| s.pulls.new.as_mut().map(|n| &mut n.items),
            |_| (),
            |_| (),
        ));
    let mut people = col().w_full().gap(space::XS);
    for (i, (person, required)) in new.reviewers.iter().enumerate() {
        let kind = if *required { "Required" } else { "Optional" };
        people = people.child(
            row()
                .key(format!("pull-person-{i}"))
                .gap(space::MD)
                .items_center()
                .child(person_avatar(s, k, &person.name, body_style(), t.ink, 22.0))
                .child(
                    row()
                        .key("pull-person-kind")
                        .h(24.0)
                        .px(space::SM)
                        .gap(space::XS)
                        .items_center()
                        .radius(2.0)
                        .border(1.0, t.outline)
                        .hover_fill(t.ink.alpha(0.05))
                        .role("button")
                        .label(kind.to_owned())
                        .focusable(true)
                        .on_press(move |s: &mut App| {
                            if let Some(r) =
                                s.pulls.new.as_mut().and_then(|n| n.reviewers.get_mut(i))
                            {
                                r.1 = !r.1;
                            }
                        })
                        .child(label(kind, t.ink)),
                )
                .child(quiet(k, "pull-person-remove", "Remove", "", move |s, _| {
                    if let Some(new) = &mut s.pulls.new {
                        new.reviewers.remove(i);
                    }
                })),
        );
    }
    people = people.child(input(
        k,
        "pull-person",
        "Reviewers",
        "Add a reviewer: type a name",
        &new.person,
        |s| s.pulls.new.as_mut().map(|n| &mut n.person),
        App::seek_pull_person,
        App::take_pull_person,
    ));
    let typed = new.person.text.trim();
    if typed.chars().count() >= 2 {
        let hits: Vec<_> = s
            .match_people(&new.place, typed)
            .into_iter()
            .filter(|p| !p.id.is_empty())
            .take(5)
            .collect();
        if hits.is_empty() {
            people = people.child(note(k, s.people_note(&new.place, typed)));
        }
        for (i, person) in hits.into_iter().enumerate() {
            let name = format!("{} ({})", person.name, person.unique);
            let face = avatar_at(s, k, &person.name, 22.0);
            people = people.child(
                row()
                    .key(format!("pull-hit-{i}"))
                    .w_full()
                    .h(28.0)
                    .px(space::SM)
                    .gap(space::SM)
                    .items_center()
                    .hover_fill(t.ink.alpha(0.06))
                    .role("button")
                    .label(name.clone())
                    .focusable(true)
                    .on_press(move |s: &mut App| s.add_pull_person(person.clone()))
                    .child(face)
                    .child(words(name, body_style(), t.ink).truncate()),
            );
        }
    }
    body = body.child(fact(k, "Reviewers", people)).child(check_box(
        k,
        "pull-draft",
        "Create as draft",
        new.draft,
        |s| {
            if let Some(new) = &mut s.pulls.new {
                new.draft = !new.draft;
            }
        },
    ));
    let problem = s.pull_problem();
    let foot = row()
        .w_full()
        .gap(space::MD)
        .items_center()
        .child(
            col()
                .w(0.0)
                .grow(1.0)
                .min_w(0.0)
                .children(problem.as_ref().map(|p| {
                    words(p.clone(), body_style(), t.second)
                        .key("pull-problem")
                        .wrap()
                })),
        )
        .child(quiet(
            k,
            "pull-close",
            "Close",
            "The text is kept",
            |s, _| s.hide_pull(),
        ))
        .child(
            primary_or_outline(k, "Review", problem.is_none())
                .disabled(problem.is_some())
                .on_press(|s: &mut App| s.plan_pull())
                .build(k)
                .key("pull-review"),
        );
    Dialog::new("pull", "NEW PULL REQUEST")
        .open(true)
        .width(680.0)
        .fit()
        .body_scrollable(true)
        .child(body)
        .footer(foot)
        .on_close(|s: &mut App| s.hide_pull())
        .build(k, layer);
}
