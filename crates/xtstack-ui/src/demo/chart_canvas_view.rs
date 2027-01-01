//! The chart canvas of the Components screen: a list of charts by purpose, and a surface that moves
//! and zooms with the chosen ones on it.

use rune::{El, ScrollSpec, Tx, col, el, row};
use xtstack_kit::base::{Canvas, Kit};
use xtstack_kit::buttons::quiet;
use xtstack_kit::controls::{card, section_title, words};
use xtstack_kit::diagrams::diagram;
use xtstack_kit::surfaces::{dot_grid, empty};
use xtstack_kit::theme::{corner, kit, space, tone};
use xtstack_kit::type_styles::{body_medium_style, body_small_style, body_style, code_style, data_style};

use crate::app::App;
use crate::demo::chart_examples::{Art, EXAMPLES, Purpose};

const LIST_W: f32 = 208.0;
const HIGH: f32 = 620.0;
/// The bar above the canvas.
const BAR_H: f32 = 40.0;
/// The size of a chart beside others, and alone.
const SMALL: [f32; 2] = [344.0, 232.0];
const LARGE: [f32; 2] = [640.0, 380.0];
/// The widest diagram beside others, and alone.
const DIAGRAM_W: [f32; 2] = [440.0, 860.0];
const GAP: f32 = 20.0;
/// What a frame adds to its chart: padding, the two lines of its head and the line at its foot.
const AROUND: [f32; 2] = [2.0 * space::XL, 2.0 * space::XL + 40.0 + 20.0 + 2.0 * space::LG];
/// The smallest side of a button on the screen.
const TARGET: f32 = 24.5;
const SCALES: [f32; 2] = [0.15, 4.0];

/// What the canvas shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    All,
    Group(Purpose),
    /// One example, by its place in the list.
    One(usize),
}

impl Shown {
    fn examples(self) -> Vec<usize> {
        match self {
            Shown::All => (0..EXAMPLES.len()).collect(),
            Shown::Group(purpose) => purpose.examples().collect(),
            Shown::One(at) => vec![at],
        }
    }

    /// The group that is open in the list.
    fn open(self) -> Option<Purpose> {
        match self {
            Shown::All => None,
            Shown::Group(purpose) => Some(purpose),
            Shown::One(at) => EXAMPLES.get(at).map(|example| example.purpose),
        }
    }
}

fn show(s: &mut App, shown: Shown, tx: &mut Tx) {
    s.showcase.chart = shown;
    s.showcase.charts.fit(tx);
}

/// One chart in its card: its name, what it is for and the component that draws it.
fn frame(k: &Kit, at: usize, alone: bool) -> (El, [f32; 2]) {
    let t = tone(k.dark);
    let example = &EXAMPLES[at];
    let (art, [w, h]) = match example.art {
        Art::Chart(draw) => {
            let size = if alone { LARGE } else { SMALL };
            (draw(k, size, example.name), size)
        }
        Art::Diagram(source) => diagram(k, DIAGRAM_W[usize::from(alone)], example.name, source)
            .unwrap_or_else(|| (empty(k, "No diagram", "The text has no diagram."), SMALL)),
    };
    // A narrow diagram still has room for the words of its card.
    let inner = w.max(260.0);
    let size = [inner + AROUND[0], h + AROUND[1]];
    let title = row().h(20.0).items_center().child(section_title(example.name, t.ink));
    let head = col().w_full().h(40.0).items_start().child(title).child(words(example.what, body_small_style(), t.second));
    let foot = words(example.part, code_style(), t.second).key(format!("part-{}", example.part));
    let card = card(k)
        .key(format!("chart-{at}"))
        .size(size[0], size[1])
        .px(space::XL)
        .py(space::XL)
        .gap(space::LG)
        .role("group")
        .label(example.name)
        .child(head)
        .child(row().w_full().h(h).justify_center().child(art))
        .child(foot);
    (card, size)
}

/// The button over the head of a card. It opens the chart, or the group when the chart is alone. It
/// is never smaller than a target for a finger, at any scale of the canvas.
fn opener(k: &Kit, at: usize, alone: bool, [w, h]: [f32; 2], scale: f32) -> El {
    let t = tone(k.dark);
    let least = TARGET / scale.max(0.01);
    let size = [w - 2.0 * space::MD, h - 2.0 * space::MD];
    el().key(format!("chart-open-{at}"))
        .size(size[0], least.max(40.0 + space::MD).min(size[1]))
        .radius(corner::MARK)
        .role("button")
        .label(EXAMPLES[at].name)
        .focusable(true)
        .focus_ring(2.0, 2.0, t.marker)
        .hover_fill(t.ink.alpha(0.06))
        // A drag that starts here moves the canvas, like everywhere else on it.
        .on_drag(|s: &mut App, drag, tx: &mut Tx| s.showcase.charts.handle_drag(drag, tx))
        .on_press(move |s: &mut App, tx: &mut Tx| show(s, if alone { Shown::Group(EXAMPLES[at].purpose) } else { Shown::One(at) }, tx))
}

/// Puts the frames in rows that are at most `wide`. Returns their places and the size of all.
fn shelves(sizes: &[[f32; 2]], wide: f32) -> (Vec<[f32; 2]>, [f32; 2]) {
    let (mut x, mut y, mut high) = (0.0f32, 0.0f32, 0.0f32);
    let mut world = [0.0f32; 2];
    let mut places = Vec::new();
    for [w, h] in sizes {
        if x > 0.0 && x + w > wide {
            (x, y, high) = (0.0, y + high + GAP, 0.0);
        }
        places.push([x, y]);
        world = [world[0].max(x + w), world[1].max(y + h)];
        high = high.max(*h);
        x += w + GAP;
    }
    (places, world)
}

/// The rows that let the frames be largest in the pane.
fn arrange(sizes: &[[f32; 2]], pane: [f32; 2]) -> (Vec<[f32; 2]>, [f32; 2]) {
    let scale = |world: [f32; 2]| (pane[0] / world[0].max(1.0)).min(pane[1] / world[1].max(1.0));
    let mut wide = 0.0;
    let mut best = shelves(sizes, f32::MAX);
    for [w, _] in sizes {
        wide += w + GAP;
        let next = shelves(sizes, wide - GAP);
        if scale(next.1) > scale(best.1) {
            best = next;
        }
    }
    best
}

fn choice(k: &Kit, key: String, name: &str, count: Option<usize>, on: bool, shown: Shown) -> El {
    let t = tone(k.dark);
    let group = count.is_some();
    let label = count.map_or_else(|| name.to_owned(), |n| format!("{name} {n}"));
    let (font, ink) = if group { (body_medium_style(), t.ink) } else { (body_style(), if on { t.ink } else { t.second }) };
    let mut out = row()
        .key(key)
        .w_full()
        .h(28.0)
        .pl(if group { space::MD } else { space::XXL })
        .pr(space::MD)
        .gap(space::SM)
        .items_center()
        .radius(corner::ROW)
        .role("button")
        .label(label)
        .focusable(true)
        .focus_ring(2.0, -2.0, t.marker)
        .hover_fill(t.ink.alpha(0.04))
        .on_press(move |s: &mut App, tx: &mut Tx| show(s, shown, tx))
        .child(words(name.to_owned(), font, ink).w(0.0).grow(1.0).min_w(0.0).truncate())
        .children(count.map(|n| words(n.to_string(), data_style(), t.second)));
    if on {
        out = out.fill(t.ink.alpha(if k.dark { 0.10 } else { 0.06 })).a11y_selected(true);
    }
    out
}

fn list(s: &App, k: &Kit) -> El {
    let now = s.showcase.chart;
    let mut out = col()
        .key("chart-list")
        .w(LIST_W)
        .h_full()
        .px(space::SM)
        .py(space::SM)
        .gap(space::XXS)
        .border_sides([0.0, 1.0, 0.0, 0.0], tone(k.dark).hairline)
        .scroll(ScrollSpec { stick_bottom: false })
        .role("group")
        .label("Charts")
        .child(choice(k, "chart-all".into(), "All charts", Some(EXAMPLES.len()), now == Shown::All, Shown::All));
    for (i, purpose) in Purpose::ALL.into_iter().enumerate() {
        let shown = Shown::Group(purpose);
        out = out.child(choice(k, format!("chart-group-{i}"), purpose.name(), Some(purpose.examples().count()), now == shown, shown));
        if now.open() == Some(purpose) {
            out = out.children(purpose.examples().map(|at| {
                let shown = Shown::One(at);
                choice(k, format!("chart-pick-{at}"), EXAMPLES[at].name, None, now == shown, shown)
            }));
        }
    }
    out
}

pub(super) fn view(s: &App, k: &Kit, room: f32) -> El {
    let t = tone(k.dark);
    let pane = [(room - LIST_W - 2.0).max(200.0), HIGH - BAR_H - 2.0];
    let shown = s.showcase.chart;
    let (list_of, alone) = (shown.examples(), matches!(shown, Shown::One(_)));
    let (frames, sizes): (Vec<El>, Vec<[f32; 2]>) = list_of.iter().map(|at| frame(k, *at, alone)).unzip();
    let (places, world) = arrange(&sizes, pane);
    let dark = k.dark;
    let content = move |scale: f32| {
        let k = kit(dark);
        let openers = list_of.iter().zip(&sizes).map(|(at, size)| opener(k, *at, alone, *size, scale));
        let cards = frames.into_iter().zip(openers).zip(&places);
        el().children(cards.flat_map(|((frame, opener), [x, y])| [frame.absolute(*x, *y), opener.absolute(x + space::MD, y + space::MD)]))
    };
    let view = Canvas::scaled(|s: &mut App| &mut s.showcase.charts, world, content)
        .key("chart-canvas")
        .label("Chart canvas. Plus and minus zoom, 0 fits")
        .padding(space::XL)
        .min_scale(SCALES[0])
        .max_scale(SCALES[1])
        .build(&s.showcase.charts, pane)
        .role("document")
        .focus_ring(2.0, -2.0, t.marker);
    let name = match shown {
        Shown::All => "All charts",
        Shown::Group(purpose) => purpose.name(),
        Shown::One(at) => EXAMPLES[at].name,
    };
    let bar = row()
        .w_full()
        .h(BAR_H)
        .px(space::MD)
        .gap(space::XXS)
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.hairline)
        .child(section_title(name, t.ink).key("chart-shown").w(0.0).grow(1.0).min_w(0.0).truncate())
        .child(quiet(k, "chart-zoom-out", "Smaller", "Zoom out (-)", |s: &mut App, tx| s.showcase.charts.zoom_by(0.8, tx)))
        .child(quiet(k, "chart-zoom-in", "Larger", "Zoom in (+)", |s: &mut App, tx| s.showcase.charts.zoom_by(1.25, tx)))
        .child(quiet(k, "chart-fit", "Fit", "Show everything (0)", |s: &mut App, tx| s.showcase.charts.fit(tx)));
    let surface = col().w_full().h(pane[1]).clip_soft(0.0).child(dot_grid(k).absolute(0.0, 0.0).size(pane[0], pane[1])).child(view);
    let side = col().w(0.0).grow(1.0).min_w(0.0).h_full().child(bar).child(surface);
    card(k).h(HIGH).child(row().w_full().h_full().child(list(s, k)).child(side))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_never_overlap_and_use_the_pane() {
        let sizes = [[300.0, 200.0], [500.0, 340.0], [300.0, 220.0], [420.0, 200.0], [300.0, 300.0]];
        let (places, world) = arrange(&sizes, [900.0, 600.0]);
        for a in 0..sizes.len() {
            assert!(places[a][0] + sizes[a][0] <= world[0] && places[a][1] + sizes[a][1] <= world[1]);
            for b in a + 1..sizes.len() {
                let apart = |i: usize| places[a][i] + sizes[a][i] <= places[b][i] || places[b][i] + sizes[b][i] <= places[a][i];
                assert!(apart(0) || apart(1), "{a} and {b} overlap");
            }
        }
        assert!(world[0] < 1500.0, "one long row is smaller in the pane: {world:?}");
    }

    #[test]
    fn every_purpose_has_charts_and_every_chart_has_a_purpose() {
        assert!(Purpose::ALL.iter().all(|purpose| purpose.examples().count() > 2));
        assert_eq!(Purpose::ALL.iter().map(|purpose| purpose.examples().count()).sum::<usize>(), EXAMPLES.len());
    }
}
