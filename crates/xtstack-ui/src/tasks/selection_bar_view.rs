//! The bar under a table with selected rows, and what can be done with them.

use rune::El;
use xtstack_kit::base::Kit;

use crate::app::{App, Screen};
use xtstack_kit::controls::{Look, pill};
use xtstack_kit::surfaces::selection_bar;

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
            Some(selection_bar(k, "marks", s.marked.len(), hint, |s: &mut App| s.marked.clear()).child(change).child(start("Start task")))
        }
        Screen::PrList if !s.pr_marked.is_empty() => {
            let hint = "X selects the row. Only active pull requests can be selected.";
            Some(selection_bar(k, "marks", s.pr_marked.len(), hint, |s: &mut App| s.pr_marked.clear()).child(start("Resolve")))
        }
        _ => None,
    }
}
