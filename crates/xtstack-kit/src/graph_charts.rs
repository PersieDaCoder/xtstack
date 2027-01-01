//! Graphs of things and the links between them: a network, arcs on a line, and a tree.

use rune::{El, Shape, row};
use rune_kit::Kit;

use crate::chart_plot::{At, Plot, Point, fit};
use crate::connector_lines::elbow;
use crate::controls::words;
use crate::design_tokens::corner;
use crate::theme::space;
use crate::type_styles::body_small_style;

/// A thing of a graph: its name and its group. The group gives the colour.
pub type Node<'a> = (&'a str, usize);
/// A link between two things, by their places in the list.
pub type Link = (usize, usize);

/// How many links each thing has.
fn degrees(n: usize, links: &[Link]) -> Vec<usize> {
    let mut out = vec![0; n];
    for (a, b) in links.iter().filter(|(a, b)| *a < n && *b < n) {
        out[*a] += 1;
        out[*b] += 1;
    }
    out
}

/// Places between 0 and 1. Linked things pull and all things push, so groups come together. The
/// result is the same for the same input.
fn places(n: usize, links: &[Link]) -> Vec<Point> {
    let mut at: Vec<Point> = (0..n)
        .map(|i| {
            // A spiral gives every thing its own start.
            let (turn, far) = (i as f32 * 2.399_963, ((i as f32 + 0.5) / n.max(1) as f32).sqrt());
            [far * turn.cos(), far * turn.sin()]
        })
        .collect();
    let want = 1.2 / (n.max(1) as f32).sqrt();
    for round in 0..240 {
        let heat = 0.12 * (1.0 - round as f32 / 240.0);
        let mut push = vec![[0.0f32; 2]; n];
        for a in 0..n {
            for b in a + 1..n {
                let (dx, dy) = (at[a][0] - at[b][0], at[a][1] - at[b][1]);
                let far = dx.hypot(dy).max(0.01);
                let force = want * want / (far * far);
                for (i, part) in [dx, dy].into_iter().enumerate() {
                    push[a][i] += part * force;
                    push[b][i] -= part * force;
                }
            }
            // A weak pull to the middle keeps parts without links near.
            push[a][0] -= at[a][0] * 0.05;
            push[a][1] -= at[a][1] * 0.05;
        }
        for (a, b) in links.iter().copied().filter(|(a, b)| *a < n && *b < n && a != b) {
            let (dx, dy) = (at[a][0] - at[b][0], at[a][1] - at[b][1]);
            let far = dx.hypot(dy).max(0.01);
            for (i, part) in [dx, dy].into_iter().enumerate() {
                push[a][i] -= part * far / want;
                push[b][i] += part * far / want;
            }
        }
        for (place, push) in at.iter_mut().zip(push) {
            let long = push[0].hypot(push[1]).max(f32::EPSILON);
            let step = long.min(heat) / long;
            place[0] += push[0] * step;
            place[1] += push[1] * step;
        }
    }
    let ends = |i: usize| at.iter().map(|p| p[i]).fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)));
    let (wide, high) = (ends(0), ends(1));
    let part = |v: f32, (lo, hi): (f32, f32)| if hi - lo < 1e-4 { 0.5 } else { (v - lo) / (hi - lo) };
    at.iter().map(|p| [part(p[0], wide), part(p[1], high)]).collect()
}

fn read_links(nodes: &[Node], links: &[Link]) -> String {
    let name = |i: usize| nodes.get(i).map_or("", |node| node.0);
    links.iter().map(|(a, b)| format!("{} to {}", name(*a), name(*b))).collect::<Vec<_>>().join(", ")
}

/// Things and their links. A thing with more links is larger.
pub fn network(k: &Kit, size: [f32; 2], name: &str, nodes: &[Node], links: &[Link]) -> El {
    let mut p = Plot::new(k, size);
    let degrees = degrees(nodes.len(), links);
    let (side, top) = (36.0, 14.0);
    let at: Vec<Point> = places(nodes.len(), links)
        .into_iter()
        .map(|[x, y]| [side + x * (size[0] - 2.0 * side), top + y * (size[1] - 2.0 * top - 18.0)])
        .collect();
    let line = p.t.outline;
    for (a, b) in links.iter().filter(|(a, b)| *a < at.len() && *b < at.len()) {
        p.line(at[*a], at[*b], 1.5, line);
    }
    for (i, (label, group)) in nodes.iter().enumerate() {
        let r = 5.0 + 1.5 * (degrees[i] as f32).min(6.0);
        p.mark(at[i], r, p.hue(*group).solid);
        p.text([at[i][0], at[i][1] + r + 10.0], At::Middle, label, p.t.ink);
        p.hot([at[i][0] - r, at[i][1] - r, 2.0 * r, 2.0 * r], format!("{label}: {} links", degrees[i]));
    }
    p.done(name, &read_links(nodes, links))
}

/// Things on one line and their links as arcs above it. It shows links between near and far things.
pub fn arcs(k: &Kit, size: [f32; 2], name: &str, nodes: &[Node], links: &[Link]) -> El {
    let mut p = Plot::new(k, size);
    let degrees = degrees(nodes.len(), links);
    let step = size[0] / nodes.len().max(1) as f32;
    // Names that do not fit side by side take two lines in turn.
    let base = size[1] - 46.0;
    let x = |i: usize| step * (i as f32 + 0.5);
    let far = links.iter().map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(1).max(1) as f32;
    for (a, b) in links.iter().filter(|(a, b)| *a < nodes.len() && *b < nodes.len()) {
        let (from, to) = (x(*a.min(b)), x(*a.max(b)));
        let (half, high) = ((to - from) / 2.0, (base - 8.0) * a.abs_diff(*b) as f32 / far);
        let points: Vec<Point> = (0..=32)
            .map(|i| std::f32::consts::PI * (1.0 - i as f32 / 32.0))
            .map(|angle| [from + half + half * angle.cos(), base - high * angle.sin()])
            .collect();
        p.path(points, 1.5, p.hue(nodes[*a.min(b)].1).solid.alpha(0.7));
    }
    for (i, (label, group)) in nodes.iter().enumerate() {
        p.mark([x(i), base], 4.0 + (degrees[i] as f32).min(4.0), p.hue(*group).solid);
        let low = if i % 2 == 0 { 20.0 } else { 36.0 };
        p.text_in([x(i), base + low], At::Middle, label, step * 1.9, p.t.ink);
        p.hot([x(i) - step / 2.0, base - 10.0, step, 20.0], format!("{label}: {} links", degrees[i]));
    }
    p.done(name, &read_links(nodes, links))
}

/// The column and the level of each thing of a tree, in leaves from the left.
pub(crate) fn levels(parents: &[Option<usize>]) -> (Vec<(f32, usize)>, usize) {
    fn walk(at: usize, level: usize, parents: &[Option<usize>], out: &mut [(f32, usize)], leaves: &mut usize) -> f32 {
        // A chain that is deeper than the list has a loop.
        let children: Vec<usize> =
            if level > parents.len() { Vec::new() } else { (0..parents.len()).filter(|i| parents[*i] == Some(at)).collect() };
        let places: Vec<f32> = children.iter().map(|child| walk(*child, level + 1, parents, out, leaves)).collect();
        let place = match (places.first(), places.last()) {
            (Some(first), Some(last)) => (first + last) / 2.0,
            _ => {
                *leaves += 1;
                *leaves as f32 - 0.5
            }
        };
        out[at] = (place, level);
        place
    }
    let mut out = vec![(0.0, 0); parents.len()];
    let mut leaves = 0;
    for root in (0..parents.len()).filter(|i| parents[*i].is_none()) {
        walk(root, 0, parents, &mut out, &mut leaves);
    }
    (out, leaves)
}

/// Who or what belongs to whom, from the top down: name, group and the place of the parent.
pub fn org_tree(k: &Kit, size: [f32; 2], name: &str, nodes: &[(&str, usize, Option<usize>)]) -> El {
    let mut p = Plot::new(k, size);
    let parents: Vec<Option<usize>> = nodes.iter().map(|node| node.2).collect();
    let (spots, leaves) = levels(&parents);
    let deep = spots.iter().map(|s| s.1).max().unwrap_or(0) + 1;
    let step = size[0] / leaves.max(1) as f32;
    let (wide, high) = ((step - space::MD).clamp(24.0, 128.0), 30.0);
    let drop = if deep > 1 { (size[1] - high) / (deep - 1) as f32 } else { 0.0 };
    let drop = drop.min(84.0);
    let top = (size[1] - high - drop * (deep - 1) as f32) / 2.0;
    let at = |i: usize| [spots[i].0 * step, top + drop * spots[i].1 as f32];
    let line = p.t.outline;
    for (i, parent) in parents.iter().enumerate() {
        if let Some(parent) = parent.filter(|parent| *parent < nodes.len()) {
            let ([a, above], [b, below]) = (at(parent), at(i));
            let half = (above + high + below) / 2.0;
            let way = if (a - b).abs() < 0.5 {
                vec![[a, above + high], [b, below]]
            } else {
                elbow(&[[a, above + high], [a, half], [b, half], [b, below]], corner::ROW)
            };
            p.draw(|shape: Shape| shape.stroke(way, 1.5, line));
        }
    }
    for (i, (label, group, _)) in nodes.iter().enumerate() {
        let ([x, y], hue) = (at(i), p.hue(*group));
        let text = words(fit(label, body_small_style(), wide - space::MD), body_small_style(), hue.label);
        let inside = row().w_full().h_full().items_center().justify_center().child(text);
        p.cell([x - wide / 2.0, y, wide, high], hue.tint, Some(hue.stroke), Some(inside), (*label).to_owned());
    }
    let reads = nodes.iter().map(|(label, _, parent)| match parent.and_then(|at| nodes.get(at)) {
        Some(above) => format!("{label} under {}", above.0),
        None => (*label).to_owned(),
    });
    p.done(name, &reads.collect::<Vec<_>>().join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_parent_sits_in_the_middle_of_its_children() {
        let (spots, leaves) = levels(&[None, Some(0), Some(0), Some(1), Some(1)]);
        assert_eq!(leaves, 3);
        assert_eq!(spots, [(1.75, 0), (1.0, 1), (2.5, 1), (0.5, 2), (1.5, 2)]);
    }

    #[test]
    fn a_network_has_no_two_things_in_one_place() {
        let links = [(0, 1), (1, 2), (2, 0), (3, 4)];
        let at = places(5, &links);
        assert_eq!(at, places(5, &links), "the same input gives the same picture");
        for a in 0..5 {
            assert!(at[a].iter().all(|v| (0.0..=1.0).contains(v)));
            assert!((a + 1..5).all(|b| (at[a][0] - at[b][0]).hypot(at[a][1] - at[b][1]) > 0.05));
        }
    }
}
