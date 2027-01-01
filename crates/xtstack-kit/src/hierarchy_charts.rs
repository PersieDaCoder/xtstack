//! Charts of levels, causes and loops: what is inside what, what leads to what, and what comes next.

use rune::{El, row};
use rune_kit::Kit;

use crate::chart_plot::{At, Item, Plot, Point, Rect, around, fit, most, read, short, sum, width};
use crate::connector_lines::{End, elbow, solid};
use crate::controls::words;
use crate::design_tokens::{RoleTone, corner};
use crate::graph_charts::{Link, levels};
use crate::theme::space;
use crate::type_styles::{body_small_medium_style, body_small_style, data_style};

const GAP: f32 = 2.0;

fn totals<'a>(groups: &[(&'a str, &'a [Item<'a>])]) -> Vec<Item<'a>> {
    groups.iter().map(|(group, parts)| (*group, sum(parts.iter().map(|i| i.1.max(0.0))))).collect()
}

fn read_groups(groups: &[(&str, &[Item])], sums: &[Item]) -> String {
    let each = |(group, total): (&(&str, &[Item]), &Item)| format!("{} {}: {}", group.0, short(total.1), read(group.1.iter().copied()));
    groups.iter().zip(sums).map(each).collect::<Vec<_>>().join("; ")
}

/// A box with a name in its middle.
fn named(p: &mut Plot, rect: Rect, hue: RoleTone, name: &str, says: String) {
    let text = words(fit(name, body_small_style(), rect[2] - space::MD), body_small_style(), hue.label);
    let inside = (rect[3] >= 14.0).then(|| row().w_full().h_full().items_center().justify_center().child(text));
    p.cell(rect, hue.tint, Some(hue.stroke), inside, says);
}

/// Levels from the left to the right: the whole, its groups and their parts. A height is a value.
pub fn icicle(k: &Kit, size: [f32; 2], name: &str, whole: &str, groups: &[(&str, &[Item])]) -> El {
    let mut p = Plot::new(k, size);
    let sums = totals(groups);
    let total = sum(sums.iter().map(|i| i.1)).max(f32::EPSILON);
    let (wide, unit) = (size[0] / 3.0, size[1] / total);
    let (ground, ink, edge) = (p.t.ink.alpha(0.06), p.t.ink, p.t.hairline);
    let text = words(fit(whole, body_small_medium_style(), wide - space::XL), body_small_medium_style(), ink);
    let inside = row().w_full().h_full().items_center().justify_center().child(text);
    p.cell([0.0, 0.0, wide - GAP, size[1]], ground, Some(edge), Some(inside), format!("{whole}: {}", short(total)));
    let mut y = 0.0;
    for (i, (group, parts)) in groups.iter().enumerate() {
        let hue = p.hue(i);
        named(&mut p, [wide, y, wide - GAP, sums[i].1 * unit - GAP], hue, group, format!("{group}: {}", short(sums[i].1)));
        for (part, v) in *parts {
            let high = v.max(0.0) * unit;
            if high > GAP {
                named(&mut p, [2.0 * wide, y, wide, high - GAP], hue, part, format!("{group}, {part}: {}", short(*v)));
            }
            y += high;
        }
    }
    p.done(name, &read_groups(groups, &sums))
}

fn gap(a: Point, b: Point) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Puts circles close together. Returns their middles around the middle of the circle that holds
/// them all, and the radius of that circle.
fn pack(radii: &[f32]) -> (Vec<Point>, f32) {
    let mut order: Vec<usize> = (0..radii.len()).collect();
    order.sort_by(|a, b| radii[*b].total_cmp(&radii[*a]));
    let mut at = vec![[0.0f32; 2]; radii.len()];
    for (n, i) in order.iter().copied().enumerate().skip(1) {
        let (r, placed) = (radii[i], &order[..n]);
        let free = |c: Point| placed.iter().all(|j| gap(c, at[*j]) >= r + radii[*j] - 1e-3);
        let weight = sum(placed.iter().map(|j| radii[*j].powi(2))).max(f32::EPSILON);
        let middle = [0, 1].map(|axis| placed.iter().map(|j| at[*j][axis] * radii[*j].powi(2)).sum::<f32>() / weight);
        // A circle that touches two others leaves the least room between them.
        let mut best = [at[order[0]][0] + radii[order[0]] + r, at[order[0]][1]];
        let mut near = if free(best) { gap(best, middle) } else { f32::INFINITY };
        for (x, a) in placed.iter().enumerate() {
            for b in &placed[x + 1..] {
                let (one, two, far) = (radii[*a] + r, radii[*b] + r, gap(at[*a], at[*b]));
                if far > one + two || far <= f32::EPSILON {
                    continue;
                }
                let along = (one * one - two * two + far * far) / (2.0 * far);
                let side = (one * one - along * along).max(0.0).sqrt();
                let way = [(at[*b][0] - at[*a][0]) / far, (at[*b][1] - at[*a][1]) / far];
                for side in [side, -side] {
                    let c = [at[*a][0] + way[0] * along - way[1] * side, at[*a][1] + way[1] * along + way[0] * side];
                    if gap(c, middle) < near && free(c) {
                        (best, near) = (c, gap(c, middle));
                    }
                }
            }
        }
        at[i] = best;
    }
    // The middle moves to the farthest circle, in smaller and smaller steps.
    let mut c = [0.0f32; 2];
    let farthest = |c: Point| (0..radii.len()).map(|i| (gap(c, at[i]) + radii[i], i)).fold((0.0, 0), |a, b| if b.0 > a.0 { b } else { a });
    for step in 1..=400 {
        let (_, i) = farthest(c);
        if let Some(to) = at.get(i) {
            c = [c[0] + (to[0] - c[0]) / (step as f32 + 1.0), c[1] + (to[1] - c[1]) / (step as f32 + 1.0)];
        }
    }
    let all = farthest(c).0;
    (at.iter().map(|a| [a[0] - c[0], a[1] - c[1]]).collect(), all)
}

/// Circles inside circles: the groups and their parts. An area is a value.
pub fn circle_pack(k: &Kit, size: [f32; 2], name: &str, groups: &[(&str, &[Item])]) -> El {
    let mut p = Plot::new(k, size);
    let sums = totals(groups);
    let inside: Vec<(Vec<Point>, f32)> =
        groups.iter().map(|g| pack(&g.1.iter().map(|i| i.1.max(0.0).sqrt()).collect::<Vec<_>>())).collect();
    let edge = most(inside.iter().map(|g| g.1)) * 0.06;
    let (places, all) = pack(&inside.iter().map(|g| g.1 + edge).collect::<Vec<_>>());
    let r = (size[1] / 2.0).min(size[0] * 0.36);
    let (c, unit) = ([r, size[1] / 2.0], r / all.max(f32::EPSILON));
    for (i, (group, parts)) in groups.iter().enumerate() {
        let hue = p.hue(i);
        let middle = [c[0] + places[i][0] * unit, c[1] + places[i][1] * unit];
        p.disc(middle, (inside[i].1 + edge * 0.7) * unit, hue.solid.alpha(0.20));
        for ((part, v), at) in parts.iter().zip(&inside[i].0) {
            let (spot, far) = ([middle[0] + at[0] * unit, middle[1] + at[1] * unit], v.max(0.0).sqrt() * unit);
            p.disc(spot, (far - 1.0).max(0.5), hue.solid);
            // The corners of the word stay inside the circle.
            if (width(part, body_small_style()) / 2.0).hypot(9.0) < far - 1.0 {
                p.on_mark(spot, part, body_small_style(), hue.solid);
            }
            p.hot([spot[0] - far, spot[1] - far, 2.0 * far, 2.0 * far], format!("{group}, {part}: {}", short(*v)));
        }
    }
    p.key_column(2.0 * r + space::XL, &sums, short);
    p.done(name, &read_groups(groups, &sums))
}

/// A tree around its root: name, group and the place of the parent. It has room for many leaves.
pub fn radial_tree(k: &Kit, size: [f32; 2], name: &str, nodes: &[(&str, usize, Option<usize>)]) -> El {
    let mut p = Plot::new(k, size);
    let parents: Vec<Option<usize>> = nodes.iter().map(|node| node.2).collect();
    let (spots, leaves) = levels(&parents);
    let deep = spots.iter().map(|s| s.1).max().unwrap_or(0).max(1) as f32;
    let (c, r) = ([size[0] / 2.0, size[1] / 2.0], (size[1] / 2.0 - 20.0).min(size[0] / 2.0 - 72.0));
    let turn = |i: usize| spots[i].0 / leaves.max(1) as f32;
    let far = |i: usize| r * spots[i].1 as f32 / deep;
    for (i, parent) in parents.iter().enumerate() {
        if let Some(parent) = parent.filter(|parent| *parent < nodes.len()) {
            // The root is at the middle, so its links go straight out.
            let from = if spots[parent].1 == 0 { turn(i) } else { turn(parent) };
            let line = (0..=16)
                .map(|at| at as f32 / 16.0)
                .map(|t| around(c, far(parent) + (far(i) - far(parent)) * t, from + (turn(i) - from) * t * t * (3.0 - 2.0 * t)))
                .collect();
            p.path(line, 1.5, p.hue(nodes[i].1).solid.alpha(0.6));
        }
    }
    for (i, (label, group, _)) in nodes.iter().enumerate() {
        let (at, leaf) = (around(c, far(i), turn(i)), !parents.contains(&Some(i)));
        if !leaf {
            // The links stay behind the name.
            let (wide, ground) = (width(label, body_small_style()) + space::XS, p.t.panel);
            p.block([at[0] - wide / 2.0, at[1] - 21.0, wide, 15.0], corner::MARK, ground.alpha(0.86));
        }
        p.mark(at, if leaf { 3.5 } else { 5.0 }, p.hue(*group).solid);
        let out = around(c, far(i) + 10.0, turn(i));
        let (spot, side) = match out[0] - c[0] {
            _ if !leaf => ([at[0], at[1] - 13.0], At::Middle),
            x if x > r * 0.2 => (out, At::Start),
            x if x < -r * 0.2 => (out, At::End),
            _ => ([at[0], at[1] + if at[1] < c[1] { -12.0 } else { 12.0 }], At::Middle),
        };
        p.text(spot, side, label, if leaf { p.t.second } else { p.t.ink });
        p.hot([at[0] - 7.0, at[1] - 7.0, 14.0, 14.0], (*label).to_owned());
    }
    let reads = nodes.iter().map(|(label, _, parent)| match parent.and_then(|at| nodes.get(at)) {
        Some(above) => format!("{label} under {}", above.0),
        None => (*label).to_owned(),
    });
    p.done(name, &reads.collect::<Vec<_>>().join(", "))
}

/// Levels from the top to a wide base, each with its value. The widths show the order, not the values.
pub fn pyramid(k: &Kit, size: [f32; 2], name: &str, items: &[Item]) -> El {
    let mut p = Plot::new(k, size);
    let base = (size[0] * 0.58).min(size[1] * 1.2);
    let step = size[1] / items.len().max(1) as f32;
    let half = |y: f32| base / 2.0 * y / size[1];
    let middle = base / 2.0;
    for (i, (label, v)) in items.iter().enumerate() {
        let (top, foot) = (step * i as f32, step * (i as f32 + 1.0) - 3.0);
        let (y, hue) = ((top + foot) / 2.0, p.hue(i).solid);
        p.fill(vec![[middle - half(top), top], [middle + half(top), top], [middle + half(foot), foot], [middle - half(foot), foot]], hue);
        let (x, says) = (base + space::XL, short(*v));
        p.line([middle + half(y) + space::XS, y], [x - space::XS, y], 1.0, p.t.outline);
        p.text_in([x, y], At::Start, label, size[0] - x - width(&says, data_style()) - space::SM, p.t.ink);
        p.number([size[0], y], At::End, &says, p.t.second);
        p.hot([0.0, top, size[0], foot - top], format!("{label}: {says}"));
    }
    p.done(name, &read(items.iter().copied()))
}

/// The groups of causes that lead to one effect, as the bones of a fish.
pub fn fishbone(k: &Kit, size: [f32; 2], name: &str, effect: &str, causes: &[(&str, &[&str])]) -> El {
    let mut p = Plot::new(k, size);
    let head = (width(effect, body_small_style()) + space::XL).min(size[0] * 0.3);
    let (middle, start) = (size[1] / 2.0, size[0] - head);
    let (ink, hue) = (p.t.second, p.hue(7));
    p.draw(|shape| solid(shape, vec![[0.0, middle], [start - 2.0, middle]], End::Arrow, ink));
    named(&mut p, [start, middle - 16.0, head, 32.0], hue, effect, effect.to_owned());
    let pitch = (start - space::MD) / causes.len().div_ceil(2).max(1) as f32;
    let lean = pitch * 0.28;
    for (i, (cause, reasons)) in causes.iter().enumerate() {
        let (up, hue) = (if i % 2 == 0 { -1.0 } else { 1.0 }, p.hue(i).solid);
        let foot = start - space::MD - pitch * (i / 2) as f32;
        let long = middle - 20.0;
        p.path(vec![[foot, middle], [foot - lean, middle + up * long]], 2.0, hue);
        p.text_in([foot - lean, middle + up * (long + 11.0)], At::Middle, cause, pitch, p.t.ink);
        for (at, reason) in reasons.iter().enumerate() {
            let part = (at as f32 + 1.0) / (reasons.len() as f32 + 1.0);
            let (x, y) = (foot - lean * part, middle + up * long * part);
            // The next bone at this height is one pitch away.
            let room = pitch - space::DENSE;
            p.line([x - room, y], [x, y], 1.0, p.t.outline);
            p.text_in([x - space::XS, y - 9.0], At::End, reason, room - space::XS, p.t.second);
        }
    }
    let reads: Vec<String> = causes.iter().map(|(cause, reasons)| format!("{cause} to {effect}: {}", reasons.join(", "))).collect();
    p.done(name, &reads.join("; "))
}

/// Who does each step: one lane for each person or part. A step is its name, its lane and its
/// column. A link goes to a step in a later column.
pub fn swimlanes(k: &Kit, size: [f32; 2], name: &str, lanes: &[&str], steps: &[(&str, usize, usize)], links: &[Link]) -> El {
    const BETWEEN: f32 = 18.0;
    let mut p = Plot::new(k, size);
    let left = most(lanes.iter().map(|lane| width(lane, body_small_style()))).min(size[0] * 0.3) + space::XL;
    let high = size[1] / lanes.len().max(1) as f32;
    let step = (size[0] - left) / steps.iter().map(|s| s.2 + 1).max().unwrap_or(1) as f32;
    for (i, lane) in lanes.iter().enumerate() {
        let (y, ground) = (high * i as f32, p.t.ink.alpha(0.05));
        p.block([0.0, y, size[0], high - space::XS], corner::MARK, ground);
        p.text_in([space::MD, y + high / 2.0 - 2.0], At::Start, lane, left - space::XL, p.t.second);
    }
    let boxes: Vec<Rect> = steps
        .iter()
        .map(|(_, lane, column)| {
            let tall = (high - space::XL).min(32.0);
            [left + step * *column as f32, high * (*lane as f32 + 0.5) - 2.0 - tall / 2.0, step - BETWEEN, tall]
        })
        .collect();
    let ink = p.t.second;
    for (from, to) in links {
        let (Some(a), Some(b)) = (boxes.get(*from), boxes.get(*to)) else { continue };
        let (start, end) = ([a[0] + a[2], a[1] + a[3] / 2.0], [b[0] - 1.0, b[1] + b[3] / 2.0]);
        // The line turns just before the column of the next step.
        let turn = b[0] - BETWEEN * 0.6;
        let way = if start[1] == end[1] { vec![start, end] } else { elbow(&[start, [turn, start[1]], [turn, end[1]], end], corner::MARK) };
        p.draw(|shape| solid(shape, way, End::Arrow, ink));
    }
    for ((label, lane, _), rect) in steps.iter().zip(&boxes) {
        let hue = p.hue(*lane);
        let says = format!("{label}: {}", lanes.get(*lane).copied().unwrap_or_default());
        named(&mut p, *rect, hue, label, says);
    }
    let of = |i: usize| steps.get(i).map_or("", |s| s.0);
    let who = steps.iter().map(|s| format!("{} by {}", s.0, lanes.get(s.1).copied().unwrap_or_default()));
    let next = links.iter().map(|(a, b)| format!("{} to {}", of(*a), of(*b)));
    p.done(name, &who.chain(next).collect::<Vec<_>>().join(", "))
}

/// Steps that start again after the last one.
pub fn cycle(k: &Kit, size: [f32; 2], name: &str, steps: &[&str]) -> El {
    let mut p = Plot::new(k, size);
    let wide = (most(steps.iter().map(|step| width(step, body_small_style()))) + space::XL).min(size[0] * 0.3);
    let high = 32.0;
    let reach = [size[0] / 2.0 - wide / 2.0, size[1] / 2.0 - high / 2.0];
    let at = |turn: f32| {
        let [x, y] = around([0.0, 0.0], 1.0, turn);
        [size[0] / 2.0 + reach[0] * x, size[1] / 2.0 + reach[1] * y]
    };
    let n = steps.len().max(1);
    let middle = |i: usize| at((i % n) as f32 / n as f32);
    let ink = p.t.second;
    for i in 0..steps.len() {
        // The arrow shows only between the two boxes.
        let outside = |spot: &Point| {
            [middle(i), middle(i + 1)]
                .iter()
                .all(|c| (spot[0] - c[0]).abs() > wide / 2.0 + 5.0 || (spot[1] - c[1]).abs() > high / 2.0 + 5.0)
        };
        let way: Vec<Point> = (0..=64).map(|part| at((i as f32 + part as f32 / 64.0) / n as f32)).filter(outside).collect();
        if way.len() > 1 {
            p.draw(|shape| solid(shape, way, End::Arrow, ink));
        }
    }
    for (i, step) in steps.iter().enumerate() {
        let ([x, y], hue) = (middle(i), p.hue(i));
        named(&mut p, [x - wide / 2.0, y - high / 2.0, wide, high], hue, step, (*step).to_owned());
    }
    let reads: Vec<String> = (0..steps.len()).map(|i| format!("{} to {}", steps[i], steps[(i + 1) % n])).collect();
    p.done(name, &reads.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_circles_never_overlap_and_stay_inside() {
        for radii in [vec![], vec![3.0], vec![3.0, 1.0], vec![1.0, 4.0, 2.0, 2.5, 1.5, 3.0, 0.5, 2.0]] {
            let (at, all) = pack(&radii);
            for (i, r) in radii.iter().enumerate() {
                assert!(gap(at[i], [0.0, 0.0]) + r <= all + 0.01);
                assert!((i + 1..radii.len()).all(|j| gap(at[i], at[j]) >= r + radii[j] - 0.01), "{radii:?}: {at:?}");
            }
            let area: f32 = radii.iter().map(|r| r * r).sum();
            assert!(radii.len() < 3 || area > 0.5 * all * all, "the circles fill only {} of the room", area / (all * all));
        }
    }
}
