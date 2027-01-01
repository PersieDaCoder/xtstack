use rune::{El, Tx};
use xtstack_kit::base::Kit;
use xtstack_kit::split_layout::{Side, hide_pane, show_pane, split_layout};

use crate::app::App;
use crate::shell::split_panes_state::Pane;

pub fn split(s: &App, k: &Kit, pane: Pane, window: f32, span: f32, main: El, side: El) -> El {
    if s.widths.hides(pane, window) {
        return main.w_full().grow(1.0).min_h(0.0);
    }
    let place = Side {
        key: pane.key(),
        label: pane.label(),
        leads: pane.leads(),
        width: s.widths.get(pane, window),
        least: pane.limits().0,
        main_least: pane.main_min(),
        ruled: pane != Pane::Home,
    };
    split_layout(k, span, place, main, side, move |s: &mut App, width| s.widths.set(pane, width))
}

fn name(pane: Pane) -> (&'static str, &'static str) {
    if pane == Pane::Files { ("files", "F") } else { ("threads", "Shift+T") }
}

pub fn hide(k: &Kit, pane: Pane) -> El {
    let (name, press) = name(pane);
    hide_pane(k, pane.leads(), name, press, move |s: &mut App, tx: &mut Tx| s.toggle_pane(pane, tx))
}

pub fn show(k: &Kit, pane: Pane, caption: String) -> El {
    let (name, press) = name(pane);
    show_pane(k, pane.leads(), name, press, caption, move |s: &mut App, tx: &mut Tx| s.toggle_pane(pane, tx))
}

pub fn shown(s: &App, pane: Pane, window: f32, span: f32) -> f32 {
    if s.widths.hides(pane, window) {
        return 0.0;
    }
    let (least, _) = pane.limits();
    s.widths.get(pane, window).min((span - 1.0 - pane.main_min()).max(least))
}
