//! The Board screen: the canvas and, on its right, the decisions.

use rune::{El, Tx, col, row};
use xtstack_kit::base::Kit;

use crate::app::App;
use crate::board::{board_canvas, decision_cards_view};
use crate::shell::sync_view::no_account;
use crate::shell::window_view::TOP_H;
use xtstack_kit::buttons::quiet;
use xtstack_kit::controls::{rule, screen_title, words};
use xtstack_kit::theme::{space, tone};
use xtstack_kit::type_styles::data_style;

const HEAD_H: f32 = 56.0;

pub fn view(s: &App, k: &Kit, size: (f32, f32)) -> El {
    let t = tone(k.dark);
    let page = col().key("board").w_full().grow(1.0).min_h(0.0);
    if s.needs_account() {
        return page.child(no_account(k));
    }
    let main = size.0 - s.rail_w(size.0);
    let side = if main >= 1100.0 { 360.0 } else { 300.0 };
    let pane = [(main - side).max(1.0), (size.1 - TOP_H - 1.0 - HEAD_H - 1.0).max(1.0)];
    let canvas = board_canvas::board(s, k, pane);
    let head = row()
        .key("board-head")
        .w_full()
        .h(HEAD_H)
        .px(space::XL)
        .gap(space::MD)
        .items_center()
        .child(screen_title("Board", t.ink).key("screen-title").role("heading"))
        .child(row().grow(1.0))
        .child(quiet(k, "board-out", "\u{2212}", "Zoom out (-)", |s: &mut App, tx| s.zoom.zoom_by(1.0 / 1.2, tx)))
        .child(words(format!("{:.0}%", s.zoom.scale() * 100.0), data_style(), t.second).key("board-scale"))
        .child(quiet(k, "board-in", "+", "Zoom in (+)", |s: &mut App, tx| s.zoom.zoom_by(1.2, tx)))
        .child(quiet(k, "board-fit", "Fit", "Show the whole board (0)", |s: &mut App, tx: &mut Tx| s.zoom.fit(tx)));
    page.child(head).child(rule(k)).child(
        row()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .child(col().w(0.0).grow(1.0).min_w(0.0).h_full().child(canvas))
            .child(decision_cards_view::panel(s, k, side)),
    )
}
