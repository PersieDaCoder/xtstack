use rune::{El, TextEdit, Tx, col, row};
use rune_kit::{Dialog, Kit, TextArea, TextInput};
use xtstack_core::connectors::provider::place_name;

use crate::app::App;
use crate::pull_requests::pr_page_state::strategy_name;
use crate::pull_requests::pr_status_view::has_conflicts;
use crate::widgets::buttons::{primary_or_outline, quiet};
use crate::widgets::controls::{
    Look, Picker, avatar_at, fact, field, label, note, person_avatar, picker_combobox, picker_full, pill, rule, words,
};
use crate::widgets::theme::{corner, space, tone};
use crate::widgets::type_styles::{body_long_style, body_style, data_style};

/// A labelled checkbox row. The square is `controls::check_box`.
pub fn check_box(k: &Kit, key: &'static str, name: &'static str, on: bool, flip: fn(&mut App)) -> El {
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
        .child(crate::widgets::controls::check_box(k, on, true))
        .child(words(name, body_style(), t.ink))
}

#[allow(clippy::too_many_arguments)]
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

pub fn merge_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    if s.plan.is_some() {
        return;
    }
    let t = tone(k.dark);
    let (Some(merge), Some(o)) = (&s.pulls.merge, &s.pulls.overview) else {
        return;
    };
    let choices: Vec<_> = o.strategies.iter().map(|x| (strategy_name(*x).to_owned(), *x == merge.strategy)).collect();
    let choose = Picker {
        key: "merge-type",
        name: "Merge type",
        caption: strategy_name(merge.strategy).into(),
        options: choices,
        choose: |s, i| {
            if let (Some(strategy), Some(merge)) =
                (s.pulls.overview.as_ref().and_then(|o| o.strategies.get(i).copied()), &mut s.pulls.merge)
            {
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
        .child(words(format!("{} into {}", o.pr.source_branch, o.pr.target_branch), body_long_style(), t.ink).wrap())
        .children(conflicts.then(|| {
            words("Merge conflicts: this pull request cannot merge until they are resolved.", body_style(), t.danger)
                .key("merge-conflicts")
                .wrap()
        }))
        .children((!waiting.is_empty()).then(|| words(format!("Not passed yet: {}.", waiting.join(", ")), body_style(), t.second).wrap()))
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
        .child(col().w_full().gap(space::XS).child(label("Merge message", t.second)).child(area(
            k,
            "merge-message",
            "Merge message",
            "Empty uses the usual message of the service",
            &merge.message,
            |s| s.pulls.merge.as_mut().map(|m| &mut m.message),
            (2, 8),
        )));
    let foot = row()
        .w_full()
        .gap(space::MD)
        .child(row().grow(1.0))
        .child(quiet(k, "merge-cancel", "Cancel", "", |s, _| s.pulls.merge = None).autofocus())
        .child(pill(k, "Review", Look::Primary).on_press(|s: &mut App| s.plan_merge()).build(k).key("merge-review"));
    Dialog::new("merge", if merge.auto { "Auto-complete" } else { "Complete" })
        .open(true)
        .width(560.0)
        .fit()
        .body_scrollable(true)
        .child(body)
        .footer(foot)
        .on_close(|s: &mut App| s.pulls.merge = None)
        .build(k, layer);
}

fn branch_box(s: &App, k: &Kit, key: &'static str, name: &'static str, chosen: &str, edit: &TextEdit, source: bool) -> El {
    let t = tone(k.dark);
    if !chosen.is_empty() {
        let change = quiet(k, format!("{key}-change"), "Change", "", move |s, tx| {
            if let Some(new) = &mut s.pulls.new {
                if source { new.source.clear() } else { new.target.clear() }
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
    let get: fn(&mut App) -> Option<&mut TextEdit> =
        if source { |s| s.pulls.new.as_mut().map(|n| &mut n.branch) } else { |s| s.pulls.new.as_mut().map(|n| &mut n.onto) };
    let changed: fn(&mut App) = if source { |s| s.seek_branch(true) } else { |s| s.seek_branch(false) };
    let enter: fn(&mut App) = if source { |s| s.pick_branch(true, 0) } else { |s| s.pick_branch(false, 0) };
    let mut out = col().w_full().child(input(k, key, name, "Type a part of the branch name", edit, get, changed, enter));
    for (i, branch) in s.branches(&edit.text).into_iter().enumerate() {
        out = out.child(
            row()
                .key(format!("{key}-{i}"))
                .w_full()
                .h(28.0)
                .px(space::SM)
                .items_center()
                .radius(corner::ROW)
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
        .projects_for(crate::app::Screen::PrList)
        .into_iter()
        .map(|p| (place_name(&p.org, &p.project), p.org == new.place.org && p.project == new.place.project))
        .collect();
    let place = picker_full(
        s,
        k,
        Picker {
            key: "pull-place",
            name: "Project",
            caption: place_name(&new.place.org, &new.place.project),
            options: places,
            choose: |s, i| s.set_pull_place(i),
        },
        layer,
        498.0,
    );
    let repos = s.pull_repos().iter().map(|r| (r.name.clone(), r.name == new.repo)).collect();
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
            caption: if new.repo.is_empty() { "Choose".into() } else { new.repo.clone() },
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
        body = body.child(words(error, body_style(), t.danger).key("pull-repos-error").wrap());
    }
    if !new.repo.is_empty() {
        body = body.child(branch_box(s, k, "pull-source", "From", &new.source, &new.branch, true)).child(branch_box(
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
        .child(input(k, "pull-title", "Title", "Enter a title", &new.title, |s| s.pulls.new.as_mut().map(|n| &mut n.title), |_| (), |_| ()))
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
                        .radius(corner::CHIP)
                        .border(1.0, t.outline)
                        .hover_fill(t.ink.alpha(0.05))
                        .role("button")
                        .label(kind.to_owned())
                        .focusable(true)
                        .on_press(move |s: &mut App| {
                            if let Some(r) = s.pulls.new.as_mut().and_then(|n| n.reviewers.get_mut(i)) {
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
                    .px(space::SM)
                    .gap(space::SM)
                    .items_center()
                    .radius(corner::ROW)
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
    body = body.child(fact(k, "Reviewers", people)).child(check_box(k, "pull-draft", "Create as draft", new.draft, |s| {
        if let Some(new) = &mut s.pulls.new {
            new.draft = !new.draft;
        }
    }));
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
                .children(problem.as_ref().map(|p| words(p.clone(), body_style(), t.second).key("pull-problem").wrap())),
        )
        .child(quiet(k, "pull-close", "Close", "The text is kept", |s, _| s.hide_pull()))
        .child(
            primary_or_outline(k, "Review", problem.is_none())
                .disabled(problem.is_some())
                .on_press(|s: &mut App| s.plan_pull())
                .build(k)
                .key("pull-review"),
        );
    Dialog::new("pull", "New pull request")
        .open(true)
        .width(680.0)
        .fit()
        .body_scrollable(true)
        .child(body)
        .footer(foot)
        .on_close(|s: &mut App| s.hide_pull())
        .build(k, layer);
}
