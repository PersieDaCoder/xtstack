use rune::{El, Tx, col, row};
use rune_kit::{Combobox, ComboboxOption, ComboboxState, Kit};

use crate::app::{App, Slot};
use crate::parts::{chevron, words};
use crate::theme::{BODY, tone};

pub fn chooser(s: &App, k: &Kit, slot: Slot, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let shut = ComboboxState::default();
    let state = s.choosers.get(&slot).unwrap_or(&shut);
    let options: Vec<ComboboxOption> = if state.is_open() { s.options_for(slot).into_iter().map(|c| ComboboxOption::new(c.id, c.name).detail(c.about)).collect() } else { Vec::new() };
    let (id, caption) = s.chosen(slot);
    let small = matches!(slot, Slot::Mention(_));
    let name = s.slot_name(slot);
    let mut trigger = row().items_center().gap(6.0).role("button").focusable(true).hover_fill(t.ink.alpha(0.06)).label(format!("{name}: {caption}"));
    trigger = if small {
        trigger.h(24.0).min_w(24.0).justify_center().radius(2.0).label("Mention a person").help("Mention a person").child(words(caption, BODY, t.second))
    } else {
        trigger.w_full().h(28.0).px(6.0).border_sides([0.0, 0.0, 1.0, 0.0], t.outline).child(col().w(0.0).grow(1.0).min_w(0.0).child(words(caption, BODY, t.ink).truncate())).child(chevron(t.second))
    };
    Combobox::new(slot.key(), state, &options, move |s: &mut App| s.choosers.entry(slot).or_default())
        .label(name)
        .external_filter(true)
        .search_placeholder(slot.hint())
        .empty_message(s.choice_note(slot))
        .current(Some(&id))
        .trigger(trigger)
        .menu_width(380.0)
        .max_height(280.0)
        .on_search_change(move |s: &mut App, _, _: &mut Tx| s.seek_choice(slot))
        .on_choose(move |s: &mut App, id, tx: &mut Tx| s.choose(slot, id, tx))
        .build(k, layer)
}

pub fn tags(s: &App, k: &Kit, slot: Slot, have: &[String], layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let mut line = row().w_full().gap(6.0).flex_wrap().py(4.0).items_center();
    for (i, tag) in have.iter().enumerate() {
        let gone = tag.clone();
        line = line.child(
            row()
                .key(format!("{}-has-{i}", slot.key()))
                .h(24.0)
                .px(6.0)
                .gap(6.0)
                .items_center()
                .radius(2.0)
                .border(1.0, t.outline)
                .hover_fill(t.ink.alpha(0.06))
                .role("button")
                .label(format!("Remove the tag {tag}"))
                .help("Remove this tag")
                .focusable(true)
                .on_press(move |s: &mut App| s.drop_tag(slot, &gone))
                .child(words(tag.clone(), BODY, t.ink))
                .child(words("\u{00D7}", BODY, t.second)),
        );
    }
    col().w_full().child(line).child(chooser(s, k, slot, layer))
}
