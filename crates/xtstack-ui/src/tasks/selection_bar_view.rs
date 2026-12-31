//! The bar under a table with selected rows, and what can be done with them.

use rune::{El, row};
use rune_kit::Kit;

use crate::app::{App, Screen};
use crate::widgets::controls::{Look, pill, words};
use crate::widgets::theme::{space, tone};
use crate::widgets::type_styles::body_style;

fn frame(k: &Kit, count: usize, hint: &'static str, clear: fn(&mut App)) -> El {
    let t = tone(k.dark);
    row()
        .key("marks")
        .w_full()
        .h(44.0)
        .px(space::XL)
        .gap(space::MD)
        .items_center()
        .fill(t.panel)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.outline)
        .child(words(format!("{count} selected"), body_style(), t.ink))
        .child(words(hint, body_style(), t.second).w(0.0).grow(1.0).min_w(0.0).truncate())
        .child(pill(k, "Clear", Look::Quiet).on_press(clear).build(k).key("marks-clear"))
}

pub fn bar(s: &App, k: &Kit) -> Option<El> {
    let start = |name: &str| pill(k, name, Look::Primary).on_press(|s: &mut App| s.start_task_here()).build(k).key("marks-run");
    match s.screen {
        Screen::Work | Screen::Sprint | Screen::Query if !s.marked.is_empty() => {
            let change = pill(k, "Change fields", Look::Outline)
                .disabled(!s.can_write())
                .on_press(|s: &mut App| s.open_many())
                .build(k)
                .key("marks-change");
            let hint = "X selects the row. You check each change before it is sent.";
            Some(frame(k, s.marked.len(), hint, |s| s.marked.clear()).child(change).child(start("Start task")))
        }
        Screen::PrList if !s.pr_marked.is_empty() => {
            let hint = "X selects the row. Only active pull requests can be selected.";
            Some(frame(k, s.pr_marked.len(), hint, |s| s.pr_marked.clear()).child(start("Resolve")))
        }
        _ => None,
    }
}
