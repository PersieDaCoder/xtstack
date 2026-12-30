use rune::{El, col, row};
use rune_kit::{Dialog, Kit, TextInput};

use crate::app::{App, CREATE_TITLE, KINDS, NewItem, Pad, Slot};
use crate::choose::{chooser, tags};
use crate::parts::{
    Look, Picker, avatar_at, fact, field, icon_pill, never_enter, note, picker_full, pill, rule,
    section_title, send_key, value, words,
};
use crate::send::{mark, snag, who};
use crate::text;
use crate::theme::{body_long_style, body_style, space, tone};

fn area(
    s: &App,
    k: &Kit,
    name: &'static str,
    key: &str,
    edit: &rune::TextEdit,
    which: Pad,
    layer: &mut Vec<El>,
) -> El {
    col()
        .w_full()
        .gap(space::SM)
        .child(section_title(name, tone(k.dark).ink))
        .child(text::pad(
            s,
            k,
            which,
            key.into(),
            name,
            "",
            edit,
            (4, 14),
            layer,
        ))
}

fn line(
    k: &Kit,
    name: &'static str,
    key: &'static str,
    hint: &'static str,
    edit: &rune::TextEdit,
    of: fn(&mut NewItem) -> &mut rune::TextEdit,
    first: bool,
) -> El {
    let mut input = TextInput::new(edit)
        .plain()
        .width(None)
        .label(name)
        .placeholder(hint)
        .on_edit_opt(move |s: &mut App| s.create.as_mut().map(of))
        .on_key(App::on_confirm_key);
    if first {
        input = input.autofocus();
    }
    fact(k, name, field(k, edit.focused, input.build(k).key(key)))
}

pub fn dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let t = tone(k.dark);
    let Some(form) = &s.create else { return };
    if form.review.is_some() {
        review(s, k, form, layer);
        return;
    }
    let mut menus = Vec::new();
    let mut body = col()
        .key("create-body")
        .w_full()
        .px(space::XXL)
        .pb(space::XXL)
        .gap(space::LG);
    body = body.child(match &form.place {
        Some(place) => row()
            .key("creating-as")
            .gap(space::SM)
            .items_center()
            .child(avatar_at(s, k, &place.account, 22.0))
            .child(
                words(
                    format!(
                        "Creating as {} in {} / {}",
                        place.account, place.org, place.project
                    ),
                    body_long_style(),
                    t.ink,
                )
                .w(0.0)
                .grow(1.0)
                .min_w(0.0)
                .wrap(),
            ),
        None => words(
            "Choose the project first. It sets the account.",
            body_long_style(),
            t.ink,
        )
        .key("creating-as")
        .wrap(),
    });
    let mut facts = col().w_full();
    if s.project.is_none() && form.parent.is_none() {
        let is = |p: &crate::app::ProjectChoice| {
            form.place
                .as_ref()
                .is_some_and(|place| place.org == p.org && place.project == p.project)
        };
        let options = s
            .projects
            .iter()
            .map(|p| (format!("{} / {}", p.org, p.project), is(p)))
            .collect();
        let caption = form
            .place
            .as_ref()
            .map_or("Choose a project".to_owned(), |p| {
                format!("{} / {}", p.org, p.project)
            });
        facts = facts.child(fact(
            k,
            "Project",
            row().w_full().child(picker_full(
                s,
                k,
                Picker {
                    key: "create-project",
                    name: "Project",
                    caption,
                    options,
                    choose: App::set_create_place,
                },
                &mut menus,
                538.0,
            )),
        ));
    }
    let kinds = KINDS
        .iter()
        .map(|kind| ((*kind).to_owned(), *kind == form.kind))
        .collect();
    let set_kind = |s: &mut App, i: usize| s.set_create_kind(KINDS[i]);
    facts = facts.child(fact(
        k,
        "Type",
        row().w_full().child(picker_full(
            s,
            k,
            Picker {
                key: "create-kind",
                name: "Type",
                caption: form.kind.into(),
                options: kinds,
                choose: set_kind,
            },
            &mut menus,
            538.0,
        )),
    ));
    if let Some(parent) = s.create_parent() {
        facts = facts.child(
            fact(
                k,
                "Parent",
                value(
                    format!("{} {}", s.items[parent].id, s.items[parent].title),
                    body_style(),
                    t.ink,
                ),
            )
            .key("create-parent"),
        );
    }
    facts = facts.child(line(
        k,
        "Title",
        CREATE_TITLE,
        "Enter a title",
        &form.title,
        |f| &mut f.title,
        true,
    ));
    if form.place.is_some() {
        for slot in [
            Slot::NewAssignee,
            Slot::NewSprint,
            Slot::NewArea,
            Slot::NewPriority,
        ] {
            facts = facts.child(fact(k, slot.name(), chooser(s, k, slot, &mut menus)));
        }
        facts = facts.child(fact(
            k,
            "Tags",
            tags(s, k, Slot::NewTag, &form.tags, &mut menus),
        ));
    }
    for (at, rule) in s.needed_fields().into_iter().enumerate() {
        let missing = form
            .more
            .get(&rule.field)
            .is_none_or(|e| e.text.trim().is_empty());
        let entry = if rule.allowed.is_empty() {
            let (field_name, empty) = (rule.field.clone(), rune::TextEdit::new(""));
            let edit = form.more.get(&rule.field).unwrap_or(&empty);
            let input = TextInput::new(edit)
                .plain()
                .width(None)
                .label(rule.name.clone())
                .placeholder("Required field")
                .invalid(missing)
                .on_edit_opt(move |s: &mut App| {
                    s.create.as_mut().map(|c| {
                        c.more
                            .entry(field_name.clone())
                            .or_insert_with(|| rune::TextEdit::new(""))
                    })
                })
                .on_key(App::on_confirm_key)
                .build(k)
                .key(format!("create-more-{at}"));
            let input = field(k, edit.focused, input);
            if missing {
                col().w_full().gap(space::XXS).child(input).child(
                    words("Required: enter a value.", body_style(), t.danger)
                        .key(format!("create-more-{at}-problem")),
                )
            } else {
                input
            }
        } else {
            let chooser = chooser(s, k, Slot::NewExtra(at), &mut menus);
            if missing {
                col().w_full().gap(space::XXS).child(chooser).child(
                    words("Required: choose a value.", body_style(), t.danger)
                        .key(format!("create-extra-{at}-problem")),
                )
            } else {
                chooser
            }
        };
        facts = facts.child(fact(k, rule.name, entry));
    }
    facts = facts.child(line(
        k,
        "Estimate",
        "create-estimate",
        "Hours, for example 6",
        &form.estimate,
        |f| &mut f.estimate,
        false,
    ));
    body = body.child(facts).child(area(
        s,
        k,
        "Description",
        "create-description",
        &form.description,
        Pad::NewDescription,
        &mut menus,
    ));
    if form.has_criteria() {
        body = body.child(area(
            s,
            k,
            "Acceptance criteria",
            "create-criteria",
            &form.criteria,
            Pad::NewCriteria,
            &mut menus,
        ));
    }
    let problem = s.create_problem();
    let mut foot = row()
        .w_full()
        .gap(space::MD)
        .items_center()
        .child(mark(s, k));
    if let Some(problem) = &problem {
        foot = foot.child(words(problem.clone(), body_style(), t.second).key("create-problem"));
    }
    let foot = foot
        .child(row().grow(1.0))
        .child(
            pill(k, "Discard", Look::Quiet)
                .on_press(|s: &mut App| s.discard_create())
                .build(k)
                .key("create-discard"),
        )
        .child(
            pill(
                k,
                &format!("Review  {}", send_key()),
                if problem.is_some() {
                    Look::Outline
                } else {
                    Look::Primary
                },
            )
            .disabled(problem.is_some())
            .on_press(|s: &mut App| s.review_create())
            .build(k)
            .key("create-review-open"),
        );
    let title = if form.parent.is_some() {
        "ADD TASK"
    } else {
        "NEW ITEM"
    };
    Dialog::new("create", title)
        .open(true)
        .width(720.0)
        .fit()
        .body_scrollable(true)
        .child(body)
        .footer(foot)
        .on_close(|s: &mut App| s.close_create())
        .build(k, layer);
    layer.append(&mut menus);
}

fn review(s: &App, k: &Kit, form: &NewItem, layer: &mut Vec<El>) {
    let t = tone(k.dark);
    let Some(place) = &form.place else { return };
    let mut body = col()
        .key("create-review-body")
        .w_full()
        .px(space::XXL)
        .pb(space::XXL)
        .gap(space::LG)
        .child(who(
            s,
            k,
            &[(place.org.clone(), place.project.clone())],
            false,
        ))
        .child(
            words(
                format!(
                    "{} / {} \u{00B7} new {}",
                    place.org, place.project, form.kind
                ),
                body_style(),
                t.second,
            )
            .wrap(),
        )
        .children(snag(s, k));
    if s.create_expired() {
        body = body.child(
            words(
                "This review is older than 15 minutes. Go back and review it again.",
                body_style(),
                t.danger,
            )
            .key("expired")
            .wrap(),
        );
    }
    let hours = xtstack_core::model::Hours::parse(&form.estimate.text)
        .map_or("Not set".to_owned(), |h| format!("{h} h"));
    let mut facts = col().w_full().child(fact(
        k,
        "Title",
        value(form.title.text.trim().to_owned(), body_style(), t.ink),
    ));
    if let Some(parent) = s.create_parent() {
        facts = facts.child(fact(
            k,
            "Parent",
            value(
                format!("{} {}", s.items[parent].id, s.items[parent].title),
                body_style(),
                t.ink,
            ),
        ));
    }
    facts = facts
        .child(fact(
            k,
            "Sprint",
            value(s.create_sprint(), body_style(), t.ink),
        ))
        .child(fact(k, "Area", value(s.create_area(), body_style(), t.ink)))
        .child(fact(
            k,
            "Assignee",
            value(s.chosen(Slot::NewAssignee).1, body_style(), t.ink),
        ))
        .children(
            form.priority
                .map(|p| fact(k, "Priority", value(p.to_string(), body_style(), t.ink))),
        )
        .children(
            (!form.tags.is_empty())
                .then(|| fact(k, "Tags", value(form.tags.join("; "), body_style(), t.ink))),
        )
        .children(s.needed_fields().into_iter().map(|r| {
            fact(
                k,
                r.name.clone(),
                value(
                    form.more
                        .get(&r.field)
                        .map(|e| e.text.trim().to_owned())
                        .unwrap_or_default(),
                    body_style(),
                    t.ink,
                ),
            )
        }))
        .child(fact(
            k,
            "Estimate",
            value(hours.clone(), body_style(), t.ink),
        ))
        .child(fact(k, "Remaining", value(hours, body_style(), t.ink)));
    let text = |name: &'static str, content: &str| {
        col()
            .w_full()
            .gap(space::SM)
            .child(rule(k))
            .child(section_title(name, t.ink))
            .child(
                col()
                    .w_full()
                    .gap(space::XXS)
                    .children(content.trim_end().lines().map(|l| {
                        words(
                            if l.is_empty() {
                                " ".to_owned()
                            } else {
                                l.to_owned()
                            },
                            body_long_style(),
                            t.ink,
                        )
                        .wrap()
                    })),
            )
    };
    body = body
        .child(facts)
        .child(text("Description", &form.description.text));
    if form.has_criteria() {
        body = body.child(text("Acceptance criteria", &form.criteria.text));
    }
    let body = if s.sends() {
        body
    } else {
        body.child(
            note(
                k,
                "The button sends nothing to Azure DevOps. The text is kept.",
            )
            .key("create-note"),
        )
    };
    let ready = s.may_send(&place.org, &place.project, false) && !s.create_expired();
    let name = if form.before.is_empty() {
        "Create"
    } else {
        "Check and create"
    };
    let look = if ready { Look::Primary } else { Look::Outline };
    let foot = row()
        .w_full()
        .gap(space::MD)
        .items_center()
        .child(mark(s, k))
        .child(row().grow(1.0))
        .child({
            let back = icon_pill(k, &crate::icons::BACK, "Back", "Go back to the item fields")
                .key("create-back");
            let back = if s.is_sending() {
                back.aria_disabled(true)
            } else {
                back.on_press(|s: &mut App| s.back_to_create())
            };
            back.autofocus()
        })
        .child(never_enter(
            pill(k, &format!("{name} {}  {}", form.kind, send_key()), look)
                .disabled(!ready)
                .on_press(|s: &mut App| s.confirm_create())
                .build(k)
                .key("create-confirm"),
        ));
    Dialog::new("create-review", "REVIEW NEW ITEM")
        .open(true)
        .width(720.0)
        .fit()
        .body_scrollable(true)
        .child(body)
        .footer(foot)
        .on_close(|s: &mut App| s.back_to_create())
        .build(k, layer);
}
