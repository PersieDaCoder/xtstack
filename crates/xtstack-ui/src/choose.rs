use rune::{El, Tx, col, row};
use rune_kit::{Combobox, ComboboxOption, ComboboxState, Kit};

use crate::app::{App, Slot};
use crate::parts::{avatar_at, avatar_fallback, chevron, words};
use crate::theme::{body_style, space, tone};
use std::collections::HashMap;

pub fn chooser(s: &App, k: &Kit, slot: Slot, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let shut = ComboboxState::default();
    let state = s.choosers.get(&slot).unwrap_or(&shut);
    let open = state.is_open();
    let options: Vec<ComboboxOption> = if open {
        s.options_for(slot)
            .into_iter()
            .map(|c| ComboboxOption::new(c.id, c.name).detail(c.about))
            .collect()
    } else {
        Vec::new()
    };
    let (id, caption) = s.chosen(slot);
    let small = matches!(slot, Slot::Mention(_));
    let name = s.slot_name(slot);
    let person = slot.is_person();
    let has_person = person && !caption.is_empty() && caption != "Nobody" && caption != "Not set";
    // A quiet field-style trigger: one bottom hairline (marker while its list is open), a soft
    // hover tint, and a square avatar for people. No box, no outline.
    let mut trigger = row()
        .key(slot.key())
        .items_center()
        .gap(space::SM)
        .role("button")
        .focusable(true)
        .hover_fill(t.ink.alpha(0.06))
        .label(format!("{name}: {caption}"));
    trigger = if small {
        trigger
            .h(24.0)
            .min_w(24.0)
            .justify_center()
            .radius(2.0)
            .label("Mention a person")
            .help("Mention a person")
            .child(words(caption, body_style(), t.second))
    } else {
        let mut trigger = trigger.w_full().h(30.0).px(space::SM).border_sides(
            [0.0, 0.0, 1.0, 0.0],
            if open { t.marker } else { t.outline },
        );
        if has_person {
            trigger = trigger.child(avatar_at(s, k, &caption, 22.0));
        }
        trigger
            .child(
                col()
                    .w(0.0)
                    .grow(1.0)
                    .min_w(0.0)
                    .child(words(caption, body_style(), t.ink).truncate()),
            )
            .child(chevron(if open { t.ink } else { t.second }))
    };
    let leading_k = k.clone();
    let mut combo = Combobox::new(slot.key(), state, &options, move |s: &mut App| {
        s.choosers.entry(slot).or_default()
    })
    .label(name)
    .external_filter(true)
    .search_placeholder(slot.hint())
    .empty_message(s.choice_note(slot))
    .current(Some(&id))
    .trigger(trigger)
    .menu_width(380.0)
    .max_height(280.0)
    .on_search_change(move |s: &mut App, _, _: &mut Tx| s.seek_choice(slot))
    .on_choose(move |s: &mut App, id, tx: &mut Tx| s.choose(slot, id, tx));
    if person {
        let avatars: HashMap<String, rune::Image> = s.pictures();
        combo = combo.option_leading(move |option| {
            let label = option.label.as_str();
            if label.is_empty() || label == "Nobody" || label == "Not set" {
                return None;
            }
            let key = format!("avatar:{}", label.trim().to_lowercase());
            Some(if let Some(image) = avatars.get(&key) {
                rune::el()
                    .size(18.0, 18.0)
                    .radius(0.0)
                    .clip_rounded(0.0)
                    .a11y_hidden()
                    .pixels_fit(image.pixels(), rune::SurfaceFit::Fill)
            } else {
                avatar_fallback(&leading_k, label, 18.0)
            })
        });
    }
    combo.build(k, layer)
}

pub fn tags(s: &App, k: &Kit, slot: Slot, have: &[String], layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let mut line = row()
        .w_full()
        .gap(space::SM)
        .flex_wrap()
        .py(space::XS)
        .items_center();
    for (i, tag) in have.iter().enumerate() {
        let gone = tag.clone();
        line = line.child(
            row()
                .key(format!("{}-has-{i}", slot.key()))
                .h(24.0)
                .px(space::SM)
                .gap(space::SM)
                .items_center()
                .radius(2.0)
                .border(1.0, t.hairline)
                .hover_fill(t.ink.alpha(0.06))
                .role("button")
                .label(format!("Remove the tag {tag}"))
                .help("Remove this tag")
                .focusable(true)
                .on_press(move |s: &mut App| s.drop_tag(slot, &gone))
                .child(words(tag.clone(), body_style(), t.ink))
                .child(words("\u{00D7}", body_style(), t.second)),
        );
    }
    col().w_full().child(line).child(chooser(s, k, slot, layer))
}
