use xtstack_core::model::{CheckState, PrOverview, PrStatus, Vote};
use xtstack_core::write::Finish;
use rune::{El, ScrollSpec, TextEdit, Tx, col, row};
use rune_kit::{Dialog, Kit, TextArea, TextInput};

use crate::app::{App, PrPage, check_name, short_time, strategy_name, vote_label};
use crate::inbox::vote_mark;
use crate::parts::{Look, Picker, avatar_at, chip, dot, fact, field, label, note, person_avatar, picker, picker_combobox, pill, rule, words};
use crate::theme::{BODY, BODY_LONG, DATA, tone};
use crate::work::empty;

fn section(k: &Kit, title: String, key: &'static str, tools: Vec<El>) -> El {
    col().key(key).w_full().gap(8.0).child(row().w_full().min_h(28.0).gap(8.0).items_center().child(label(title, tone(k.dark).second)).child(row().grow(1.0)).children(tools))
}

fn line(k: &Kit, key: String) -> El {
    row().key(key).w_full().min_h(32.0).py(4.0).gap(12.0).items_center().border_sides([0.0, 0.0, 1.0, 0.0], tone(k.dark).hairline)
}

pub fn check_box(k: &Kit, key: &'static str, name: &'static str, on: bool, flip: fn(&mut App)) -> El {
    let t = tone(k.dark);
    row()
        .key(key)
        .h(28.0)
        .gap(8.0)
        .items_center()
        .role("checkbox")
        .checked(on)
        .label(name)
        .focusable(true)
        .on_press(move |s: &mut App| flip(s))
        .child(row().size(16.0, 16.0).items_center().justify_center().radius(2.0).border(1.0, if on { t.ink } else { t.outline }).children(on.then(|| dot(t.marker))))
        .child(words(name, BODY, t.ink))
}

pub fn input(k: &Kit, key: &'static str, name: &'static str, hint: &'static str, edit: &TextEdit, get: fn(&mut App) -> Option<&mut TextEdit>, changed: fn(&mut App), enter: fn(&mut App)) -> El {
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

pub fn area(k: &Kit, key: &'static str, name: &'static str, hint: &'static str, edit: &TextEdit, get: fn(&mut App) -> Option<&mut TextEdit>, rows: (usize, usize)) -> El {
    let input = TextArea::new(edit).plain().width(None).auto_grow(rows.0, rows.1).return_inserts_newline(true).label(name).placeholder(hint).on_edit_opt(move |s: &mut App| get(s)).build(k).key(key).label(name);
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

fn state_line(s: &App, k: &Kit, o: &PrOverview) -> El {
    let t = tone(k.dark);
    let blockers = o.blockers().count();
    let text = match o.status {
        PrStatus::Completed => "Completed".to_owned(),
        PrStatus::Abandoned => "Abandoned".to_owned(),
        PrStatus::Active if o.pr.draft => "Draft".to_owned(),
        PrStatus::Active if o.merge == "conflicts" => "Merge conflicts".to_owned(),
        PrStatus::Active if blockers > 0 => format!("{blockers} required {} not passed", if blockers == 1 { "check has" } else { "checks have" }),
        PrStatus::Active => "Ready to complete".to_owned(),
    };
    let bad = o.status == PrStatus::Active && (o.merge == "conflicts" || o.checks.iter().any(|c| c.blocking && c.failed()));
    let mut out = row().key("pr-state").w_full().gap(8.0).items_center().flex_wrap().child(words(text, BODY_LONG, if bad { t.danger } else { t.ink }).key("pr-status"));
    if let Some(person) = &o.auto_complete {
        out = out.child(
            row()
                .key("pr-auto")
                .h(20.0)
                .px(6.0)
                .gap(4.0)
                .items_center()
                .radius(2.0)
                .border(1.0, t.outline)
                .child(avatar_at(s, k, &person.name, 24.0))
                .child(label(format!("Auto-complete: {}", person.name), t.ink)),
        );
    }
    out = out.child(row().grow(1.0));
    if !s.can_write() {
        return out;
    }
    let button = |name: &str, key: &'static str, look: Look, act: fn(&mut App)| pill(k, name, look).on_press(move |s: &mut App| act(s)).build(k).key(key);
    match o.status {
        PrStatus::Active => {
            out = out.child(button(if o.pr.draft { "Publish" } else { "Mark as draft" }, "pr-draft", Look::Outline, App::plan_draft));
            out = out.child(button("Abandon", "pr-abandon", Look::Outline, |s| s.plan_finish(Finish::Abandon)));
            if !o.pr.draft {
                out = if o.auto_complete.is_some() {
                    out.child(button("Cancel auto-complete", "pr-auto-cancel", Look::Outline, |s| s.plan_finish(Finish::CancelAutoComplete)))
                } else {
                    out.child(button("Auto-complete", "pr-auto-set", Look::Outline, |s| s.start_merge(true)))
                };
                let ready = blockers == 0 && o.merge != "conflicts";
                out = out.child(pill(k, "Complete", Look::Outline).disabled(!ready).on_press(|s: &mut App| s.start_merge(false)).build(k).key("pr-complete"));
            }
        }
        PrStatus::Abandoned => out = out.child(button("Reactivate", "pr-reactivate", Look::Outline, |s| s.plan_finish(Finish::Reactivate))),
        PrStatus::Completed => {}
    }
    out
}

fn text(s: &App, k: &Kit, o: &PrOverview) -> El {
    let t = tone(k.dark);
    if let Some((title, body)) = &s.pulls.words {
        let problem = s.words_problem();
        return section(k, "Title and description".into(), "pr-text", Vec::new())
            .child(input(k, "pr-title-edit", "Title", "Enter a title", title, |s| s.pulls.words.as_mut().map(|w| &mut w.0), |_| (), |_| ()))
            .child(area(k, "pr-description-edit", "Description", "Markdown text", body, |s| s.pulls.words.as_mut().map(|w| &mut w.1), (6, 24)))
            .children(problem.as_ref().map(|p| words(p.clone(), BODY, t.danger)))
            .child(
                row()
                    .gap(8.0)
                    .child(pill(k, "Review the text", Look::Primary).disabled(problem.is_some()).on_press(|s: &mut App| s.plan_words()).build(k).key("pr-words-review"))
                    .child(pill(k, "Discard", Look::Outline).on_press(|s: &mut App| s.pulls.words = None).build(k).key("pr-words-cancel")),
            );
    }
    let edit = (s.can_write() && o.status == PrStatus::Active).then(|| pill(k, "Edit", Look::Outline).on_press(|s: &mut App| s.edit_words()).build(k).key("pr-words"));
    if o.description.trim().is_empty() {
        let mut line = row()
            .key("pr-text")
            .w_full()
            .min_h(28.0)
            .gap(8.0)
            .items_center()
            .child(label("Description", t.second))
            .child(note(k, "No text."))
            .child(row().grow(1.0));
        if let Some(edit) = edit {
            line = line.child(edit);
        }
        return line;
    }
    let out = section(k, "Description".into(), "pr-text", edit.into_iter().collect());
    out.child(crate::text::prose(s, k, &o.description, BODY_LONG).key("pr-description"))
}

fn reviewers(s: &App, k: &Kit, o: &PrOverview) -> El {
    let t = tone(k.dark);
    let open = s.can_write() && o.status == PrStatus::Active;
    let mut out = section(k, format!("Reviewers {}", o.reviewers.len()), "pr-reviewers", Vec::new());
    if o.reviewers.is_empty() {
        out = out.child(note(k, "No reviewers."));
    }
    for (i, reviewer) in o.reviewers.iter().enumerate() {
        let person = reviewer.person.clone();
        let shown = if reviewer.me { format!("{} (you)", person.name) } else { person.name.clone() };
        let mut top = row()
            .w_full()
            .gap(6.0)
            .items_center()
            .child(avatar_at(s, k, &person.name, 22.0))
            .child(words(shown, BODY, t.ink).w(0.0).grow(1.0).min_w(0.0).truncate());
        if open {
            top = top.child(pill(k, "Remove", Look::Outline).on_press(move |s: &mut App| s.plan_remove_reviewer(person.clone())).build(k).key("reviewer-remove"));
        }
        let mut entry = col().key(format!("reviewer-{i}")).w_full().gap(4.0).py(8.0).border_sides([0.0, 0.0, 1.0, 0.0], t.hairline).child(top);
        let mut vote = row().w_full().gap(6.0).items_center();
        if reviewer.required {
            vote = vote.child(chip(k, "Required"));
        }
        vote = vote.child(if reviewer.declined { words("Declined", BODY, t.second) } else if reviewer.vote == Vote::NoVote { words(vote_label(reviewer.vote), BODY, t.second) } else { vote_mark(k, Some(reviewer.vote)) });
        entry = entry.child(vote);
        out = out.child(entry);
    }
    if !open {
        return out;
    }
    out = out.child(input(k, "reviewer-search", "Add a reviewer", "Type a name", &s.pulls.person, |s| Some(&mut s.pulls.person), App::seek_reviewer, |_| ()));
    let typed = s.pulls.person.text.trim();
    if typed.chars().count() >= 2 {
        let place = o.pr.key().place;
        let hits = s.match_people(&place, typed);
        if hits.is_empty() {
            out = out.child(note(k, s.people_note(&place, typed)).key("reviewer-none"));
        }
        for (i, person) in hits.into_iter().filter(|p| !p.id.is_empty() && !o.reviewers.iter().any(|r| r.person.id == p.id)).take(6).enumerate() {
            let (must, may) = (person.clone(), person.clone());
            out = out.child(
                col()
                    .key(format!("reviewer-hit-{i}"))
                    .w_full()
                    .gap(6.0)
                    .py(8.0)
                    .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
                    .child(
                        row()
                            .w_full()
                            .gap(6.0)
                            .items_center()
                            .child(avatar_at(s, k, &person.name, 22.0))
                            .child(col().w(0.0).grow(1.0).min_w(0.0).child(words(person.name.clone(), BODY, t.ink).truncate()).child(words(person.unique, BODY, t.second).truncate())),
                    )
                    .child(
                        row()
                            .w_full()
                            .gap(6.0)
                            .items_center()
                            .flex_wrap()
                            .child(pill(k, "Add optional", Look::Outline).on_press(move |s: &mut App| s.plan_reviewer(may.clone(), false)).build(k).key("add-optional"))
                            .child(pill(k, "Add required", Look::Outline).on_press(move |s: &mut App| s.plan_reviewer(must.clone(), true)).build(k).key("add-required")),
                    ),
            );
        }
    }
    out
}

fn checks(s: &App, k: &Kit, o: &PrOverview) -> El {
    let t = tone(k.dark);
    let builds: Vec<_> = o.checks.iter().filter(|c| c.build.is_some()).collect();
    let extra = s.pulls.builds.iter().filter(|b| builds.iter().all(|c| c.build != Some(b.id))).count();
    let mut out = section(k, format!("Builds {}", builds.len() + extra), "pr-checks", Vec::new());
    if builds.is_empty() && extra == 0 {
        out = out.child(note(k, "No builds."));
    }
    let mut order = builds.clone();
    order.sort_by_key(|c| (!c.failed(), c.passes(), !c.blocking));
    for (i, check) in order.into_iter().enumerate() {
        let (mark, ink) = check_color(k, check.state);
        let mut entry = line(k, format!("check-{i}"))
            .child(row().w(112.0).gap(6.0).items_center().child(dot(mark)).child(words(check_name(check.state), BODY, ink)))
            .child(col().w(0.0).grow(1.0).min_w(0.0).child(words(check.name.clone(), BODY, t.ink).wrap()))
            .children((!check.blocking).then(|| words("Optional", BODY, t.second)));
        let url = check.url.clone().or_else(|| check.build.and_then(|id| s.pulls.builds.iter().find(|b| b.id == id)).map(|b| b.url.clone()));
        if let Some(url) = url {
            entry = entry.child(pill(k, "Open", Look::Outline).on_press(move |s: &mut App, tx: &mut Tx| crate::item::browse(s, tx, &url)).build(k).key("check-open"));
        }
        out = out.child(entry);
    }
    for build in &s.pulls.builds {
        if builds.iter().any(|c| c.build == Some(build.id)) {
            continue;
        }
        let bad = build.result == "failed";
        let result = if build.result.is_empty() { build.status.clone() } else { build.result.clone() };
        let url = build.url.clone();
        out = out.child(
            line(k, format!("build-{}", build.id))
                .child(row().w(112.0).gap(6.0).items_center().child(dot(if bad { t.danger } else { t.active_dot })).child(words(result, BODY, if bad { t.danger } else { t.ink }).truncate()))
                .child(col().w(0.0).grow(1.0).min_w(0.0).child(words(format!("{} {}", build.name, build.number), BODY, t.ink).truncate()))
                .child(words(short_time(&build.finished), DATA, t.second))
                .child(pill(k, "Open", Look::Outline).on_press(move |s: &mut App, tx: &mut Tx| crate::item::browse(s, tx, &url)).build(k).key("build-open")),
        );
    }
    out
}

fn items(s: &App, k: &Kit, o: &PrOverview) -> El {
    let t = tone(k.dark);
    let mut out = section(k, format!("Work items {}", o.items.len()), "pr-items", Vec::new());
    if o.items.is_empty() {
        out = out.child(note(k, "No linked work items."));
    }
    for (i, item) in o.items.iter().enumerate() {
        let (open, cut) = (item.clone(), item.clone());
        let mut entry = line(k, format!("pr-item-{i}"))
            .child(words(item.id.to_string(), DATA, t.second))
            .child(col().w(0.0).grow(1.0).min_w(0.0).child(words(item.title.clone(), BODY, t.ink).wrap()))
            .child(crate::parts::status(k, &item.state))
            .child(pill(k, "Open", Look::Outline).on_press(move |s: &mut App, tx: &mut Tx| s.open_reference(&open, tx)).build(k).key("pr-item-open"));
        if s.can_write() {
            entry = entry.child(pill(k, "Unlink", Look::Outline).on_press(move |s: &mut App| s.plan_unlink(&cut)).build(k).key("pr-item-cut"));
        }
        out = out.child(entry);
    }
    if s.can_write() {
        out = out.child(
            row()
                .w_full()
                .gap(8.0)
                .items_center()
                .child(col().w(0.0).grow(1.0).min_w(0.0).child(input(k, "pr-link", "Link work items", "Link work items: IDs or URLs", &s.pulls.link, |s| Some(&mut s.pulls.link), |_| (), App::plan_link_items)))
                .child(pill(k, "Link", Look::Outline).disabled(s.pulls.link.text.trim().is_empty()).on_press(|s: &mut App| s.plan_link_items()).build(k).key("pr-link-add")),
        );
    }
    out
}

fn commits(s: &App, k: &Kit, o: &PrOverview) -> El {
    let t = tone(k.dark);
    let mut out = section(k, format!("Commits {}", o.commits.len()), "pr-commits", Vec::new());
    for (i, commit) in o.commits.iter().take(40).enumerate() {
        out = out.child(
            line(k, format!("commit-{i}"))
                .child(words(commit.sha.get(..8).unwrap_or(&commit.sha).to_owned(), DATA, t.second))
                .child(col().w(0.0).grow(1.0).min_w(0.0).child(words(commit.message.lines().next().unwrap_or_default().to_owned(), BODY, t.ink).truncate()).child(person_avatar(s, k, &commit.author, BODY, t.second, 22.0)))
                .child(words(short_time(&commit.when), DATA, t.second)),
        );
    }
    out
}

fn pushes(s: &App, k: &Kit, o: &PrOverview) -> El {
    let t = tone(k.dark);
    let latest = o.latest();
    let mut out = section(k, format!("Pushes {}", o.iterations.len()), "pr-pushes", Vec::new());
    for push in o.iterations.iter().rev().take(20) {
        let id = push.id;
        let mut entry = line(k, format!("push-{id}")).child(words(format!("Push {id}"), BODY, t.ink)).child(col().w(0.0).grow(1.0).min_w(0.0).child(person_avatar(s, k, &push.author.name, BODY, t.second, 22.0)));
        if o.reviewed == Some(id) {
            entry = entry.child(chip(k, "Your last comment"));
        }
        entry = entry.child(words(short_time(&push.when), DATA, t.second));
        if id < latest && !s.pr_loading {
            entry = entry.child(
                pill(k, "Changes since", Look::Outline)
                    .on_press(move |s: &mut App| {
                        s.show_page(PrPage::Files);
                        s.compare(id, latest);
                    })
                    .build(k)
                    .key("push-since"),
            );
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
                .gap(8.0)
                .child(words("The overview did not load", BODY_LONG, t.ink))
                .child(words(error.clone(), BODY, t.danger).wrap())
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
    let notes = o.notes.iter().enumerate().map(|(i, n)| words(n.clone(), BODY, t.danger).key(format!("overview-note-{i}")).wrap());
    let sidebar = if s.window >= 1250.0 { 252.0 } else { 220.0 };
    let main = col()
        .key("pr-main")
        .w(0.0)
        .grow(1.0)
        .min_w(0.0)
        .gap(24.0)
        .child(text(s, k, o))
        .child(items(s, k, o))
        .child(crate::review::comments(s, k, layer));
    let columns = row()
        .key("pr-columns")
        .w_full()
        .gap(24.0)
        .items_start()
        .child(main)
        .child(col().key("pr-sidebar").w(sidebar).child(reviewers(s, k, o)));
    let body = col()
        .key("pr-overview-body")
        .w_full()
        .gap(20.0)
        .child(state_line(s, k, o))
        .children(notes)
        .child(columns);
    col().key("pr-overview").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).role("document").label("Pull request overview").focusable(true).px(16.0).py(16.0).child(body)
}

pub fn activity(s: &App, k: &Kit, _: &mut Vec<El>) -> El {
    if let Some(missing) = overview_missing(s, k) {
        return missing;
    }
    let o = s.pulls.overview.as_ref().expect("overview checked above");
    let body = col()
        .w_full()
        .gap(24.0)
        .child(checks(s, k, o))
        .child(pushes(s, k, o))
        .child(commits(s, k, o));
    col().key("pr-activity").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).role("document").label("Pull request activity").focusable(true).px(16.0).py(16.0).child(body)
}

pub fn merge_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    if s.plan.is_some() {
        return;
    }
    let t = tone(k.dark);
    let (Some(merge), Some(o)) = (&s.pulls.merge, &s.pulls.overview) else { return };
    let choices: Vec<_> = o.strategies.iter().map(|x| (strategy_name(*x).to_owned(), *x == merge.strategy)).collect();
    let choose = Picker {
        key: "merge-type",
        name: "Merge type",
        caption: strategy_name(merge.strategy).into(),
        options: choices,
        choose: |s, i| {
            if let (Some(strategy), Some(merge)) = (s.pulls.overview.as_ref().and_then(|o| o.strategies.get(i).copied()), &mut s.pulls.merge) {
                merge.strategy = strategy;
            }
        },
    };
    let kind = picker_combobox(s, k, choose, layer);
    let waiting = o.blockers().map(|c| c.name.clone()).collect::<Vec<_>>();
    let conflicts = o.merge == "conflicts";
    let body = col()
        .key("merge-body")
        .w_full()
        .px(20.0)
        .pb(20.0)
        .gap(12.0)
        .child(words(format!("{} into {}", o.pr.source_branch, o.pr.target_branch), BODY_LONG, t.ink).wrap())
        .children(conflicts.then(|| words("Merge conflicts: this pull request cannot merge until they are resolved.", BODY, t.danger).key("merge-conflicts").wrap()))
        .children((!waiting.is_empty()).then(|| words(format!("Not passed yet: {}.", waiting.join(", ")), BODY, t.second).wrap()))
        .child(fact(k, "Merge type", row().child(kind)))
        .child(check_box(k, "merge-delete", "Delete source branch", merge.delete_source, |s| {
            if let Some(m) = &mut s.pulls.merge {
                m.delete_source = !m.delete_source;
            }
        }))
        .child(check_box(k, "merge-close", "Complete linked work items", merge.close_items, |s| {
            if let Some(m) = &mut s.pulls.merge {
                m.close_items = !m.close_items;
            }
        }))
        .child(
            col()
                .w_full()
                .gap(4.0)
                .child(label("Merge message", t.second))
                .child(area(k, "merge-message", "Merge message", "Empty uses the message of Azure DevOps", &merge.message, |s| s.pulls.merge.as_mut().map(|m| &mut m.message), (2, 8))),
        );
    let foot = row()
        .w_full()
        .gap(8.0)
        .child(row().grow(1.0))
        .child(pill(k, "Cancel", Look::Outline).on_press(|s: &mut App| s.pulls.merge = None).build(k).key("merge-cancel").autofocus())
        .child(pill(k, "Review", Look::Primary).on_press(|s: &mut App| s.plan_merge()).build(k).key("merge-review"));
    Dialog::new("merge", if merge.auto { "AUTO-COMPLETE" } else { "COMPLETE" }).open(true).width(560.0).fit().body_scrollable(true).child(body).footer(foot).on_close(|s: &mut App| s.pulls.merge = None).build(k, layer);
}

fn branch_box(s: &App, k: &Kit, key: &'static str, name: &'static str, chosen: &str, edit: &TextEdit, source: bool) -> El {
    let t = tone(k.dark);
    if !chosen.is_empty() {
        let change = pill(k, "Change", Look::Outline)
            .on_press(move |s: &mut App, tx: &mut Tx| {
                if let Some(new) = &mut s.pulls.new {
                    if source { new.source.clear() } else { new.target.clear() }
                }
                tx.focus_when_shown(key, true);
            })
            .build(k)
            .key(format!("{key}-change"));
        return fact(k, name, row().w_full().gap(8.0).items_center().child(words(chosen.to_owned(), DATA, t.ink).key(format!("{key}-chosen"))).child(change));
    }
    let get: fn(&mut App) -> Option<&mut TextEdit> = if source { |s| s.pulls.new.as_mut().map(|n| &mut n.branch) } else { |s| s.pulls.new.as_mut().map(|n| &mut n.onto) };
    let changed: fn(&mut App) = if source { |s| s.seek_branch(true) } else { |s| s.seek_branch(false) };
    let enter: fn(&mut App) = if source { |s| s.pick_branch(true, 0) } else { |s| s.pick_branch(false, 0) };
    let mut out = col().w_full().child(input(k, key, name, "Type a part of the branch name", edit, get, changed, enter));
    for (i, branch) in s.branches(&edit.text).into_iter().enumerate() {
        out = out.child(
            row().key(format!("{key}-{i}")).w_full().h(28.0).px(6.0).items_center().hover_fill(t.ink.alpha(0.06)).role("button").label(branch.clone()).focusable(true).on_press(move |s: &mut App| s.pick_branch(source, i)).child(words(branch, DATA, t.ink).truncate()),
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
    let places = s.projects.iter().map(|p| (format!("{} / {}", p.org, p.project), p.org == new.place.org && p.project == new.place.project)).collect();
    let place = picker(s, k, Picker { key: "pull-place", name: "Project", caption: format!("{} / {}", new.place.org, new.place.project), options: places, choose: |s, i| s.set_pull_place(i) }, layer);
    let repos = s.pull_repos().iter().map(|r| (r.name.clone(), r.name == new.repo)).collect();
    let choose = |s: &mut App, i: usize| {
        if let Some(name) = s.pull_repos().get(i).map(|r| r.name.clone()) {
            s.set_pull_repo(&name);
        }
    };
    let repo = picker(s, k, Picker { key: "pull-repo", name: "Repository", caption: if new.repo.is_empty() { "Choose".into() } else { new.repo.clone() }, options: repos, choose }, layer);
    let mut body = col().key("pull-body").w_full().px(20.0).pb(20.0).gap(8.0).child(fact(k, "Project", row().child(place))).child(fact(k, "Repository", row().child(repo)));
    if let Some(error) = s.repos_problem() {
        body = body.child(words(error, BODY, t.danger).key("pull-repos-error").wrap());
    }
    if !new.repo.is_empty() {
        body = body.child(branch_box(s, k, "pull-source", "From", &new.source, &new.branch, true)).child(branch_box(s, k, "pull-target", "Into", &new.target, &new.onto, false));
    }
    body = body
        .child(rule(k))
        .child(input(k, "pull-title", "Title", "Enter a title", &new.title, |s| s.pulls.new.as_mut().map(|n| &mut n.title), |_| (), |_| ()))
        .child(area(k, "pull-description", "Description", "Description in Markdown", &new.description, |s| s.pulls.new.as_mut().map(|n| &mut n.description), (4, 14)))
        .child(input(k, "pull-items", "Work items", "Work item IDs", &new.items, |s| s.pulls.new.as_mut().map(|n| &mut n.items), |_| (), |_| ()));
    let mut people = col().w_full().gap(4.0);
    for (i, (person, required)) in new.reviewers.iter().enumerate() {
        people = people.child(
            row()
                .key(format!("pull-person-{i}"))
                .gap(8.0)
                .items_center()
                .child(person_avatar(s, k, &person.name, BODY, t.ink, 24.0))
                .child(pill(k, if *required { "Required" } else { "Optional" }, Look::Outline).on_press(move |s: &mut App| {
                    if let Some(r) = s.pulls.new.as_mut().and_then(|n| n.reviewers.get_mut(i)) {
                        r.1 = !r.1;
                    }
                }).build(k).key("pull-person-kind"))
                .child(pill(k, "Remove", Look::Outline).on_press(move |s: &mut App| {
                    if let Some(new) = &mut s.pulls.new {
                        new.reviewers.remove(i);
                    }
                }).build(k).key("pull-person-remove")),
        );
    }
    people = people.child(input(k, "pull-person", "Reviewers", "Add a reviewer: type a name", &new.person, |s| s.pulls.new.as_mut().map(|n| &mut n.person), App::seek_pull_person, App::take_pull_person));
    let typed = new.person.text.trim();
    if typed.chars().count() >= 2 {
        let hits: Vec<_> = s.match_people(&new.place, typed).into_iter().filter(|p| !p.id.is_empty()).take(5).collect();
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
                    .px(6.0)
                    .gap(6.0)
                    .items_center()
                    .hover_fill(t.ink.alpha(0.06))
                    .role("button")
                    .label(name.clone())
                    .focusable(true)
                    .on_press(move |s: &mut App| s.add_pull_person(person.clone()))
                    .child(face)
                    .child(words(name, BODY, t.ink).truncate()),
            );
        }
    }
    body = body.child(fact(k, "Reviewers", people)).child(check_box(k, "pull-draft", "Create as draft", new.draft, |s| {
        if let Some(new) = &mut s.pulls.new {
            new.draft = !new.draft;
        }
    }));
    let problem = s.pull_problem();
    let foot = row()
        .w_full()
        .gap(8.0)
        .items_center()
        .child(col().w(0.0).grow(1.0).min_w(0.0).children(problem.as_ref().map(|p| words(p.clone(), BODY, t.second).key("pull-problem").wrap())))
        .child(pill(k, "Close", Look::Outline).help("The text is kept").on_press(|s: &mut App| s.hide_pull()).build(k).key("pull-close"))
        .child(pill(k, "Review", Look::Primary).disabled(problem.is_some()).on_press(|s: &mut App| s.plan_pull()).build(k).key("pull-review"));
    Dialog::new("pull", "NEW PULL REQUEST").open(true).width(680.0).fit().body_scrollable(true).child(body).footer(foot).on_close(|s: &mut App| s.hide_pull()).build(k, layer);
}
