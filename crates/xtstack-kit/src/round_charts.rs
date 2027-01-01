//! Charts around a centre: parts of a whole, progress, profiles and flows between groups.

use rune::{El, LineCap};
use rune_kit::Kit;

use crate::chart_plot::{At, Item, Plot, Point, Series, arc, around, most, read, sector, short, sum, width};
use crate::controls::words;
use crate::theme::space;
use crate::type_styles::{data_style, figure_small_style};

/// The middle and the radius of a round chart at the left, with its names at the right.
fn beside(p: &Plot) -> (Point, f32) {
    let r = (p.size[1] / 2.0 - 2.0).min(p.size[0] * 0.27);
    ([r + 2.0, p.size[1] / 2.0], r)
}

fn share(v: f32, total: f32) -> String {
    format!("{}%", (v / total * 100.0).round())
}

/// The place of each item on the turn, one after the other.
fn turns(items: &[Item]) -> Vec<(f32, f32)> {
    let total = sum(items.iter().map(|i| i.1.max(0.0))).max(f32::EPSILON);
    let mut at = 0.0;
    items
        .iter()
        .map(|(_, v)| {
            let from = at;
            at += v.max(0.0) / total;
            (from, at)
        })
        .collect()
}

/// A figure and its name in the middle of a ring.
fn centre(p: &mut Plot, c: Point, figure: &str, name: &str) {
    let font = figure_small_style();
    let wide = width(figure, font);
    let ink = p.t.ink;
    p.add(words(figure.to_owned(), font, ink).absolute(c[0] - wide / 2.0, c[1] - 24.0).w(wide).a11y_hidden());
    p.text([c[0], c[1] + 15.0], At::Middle, name, p.t.second);
}

/// The parts of a total, as a ring with the total in its middle.
pub fn donut(k: &Kit, size: [f32; 2], name: &str, unit: &str, items: &[Item]) -> El {
    let mut p = Plot::new(k, size);
    let (c, r) = beside(&p);
    let total = sum(items.iter().map(|i| i.1)).max(f32::EPSILON);
    for (i, (from, to)) in turns(items).into_iter().enumerate() {
        p.slice(sector(c, r * 0.64, r, from, to), p.hue(i).solid);
    }
    centre(&mut p, c, &short(total), unit);
    p.key_column(2.0 * r + space::XXL, items, |v| share(v, total));
    p.done(name, &read(items.iter().copied()))
}

/// Slices of the same angle. The area of a slice is its value.
pub fn rose(k: &Kit, size: [f32; 2], name: &str, items: &[Item]) -> El {
    let mut p = Plot::new(k, size);
    let (c, r) = beside(&p);
    let (top, n) = (most(items.iter().map(|i| i.1)).max(f32::EPSILON), items.len().max(1) as f32);
    for part in [0.25f32, 0.5, 0.75, 1.0] {
        let ring = arc(c, r * part.sqrt(), 0.0, 1.0);
        let ink = p.t.hairline;
        p.draw(|shape| shape.stroke_with(ring, true, 1.0, LineCap::Butt, ink));
    }
    for (i, (_, v)) in items.iter().enumerate() {
        let far = r * (v.max(0.0) / top).sqrt();
        p.slice(sector(c, 0.0, far, i as f32 / n, (i + 1) as f32 / n), p.hue(i).solid);
    }
    p.key_column(2.0 * r + space::XXL, items, short);
    p.done(name, &read(items.iter().copied()))
}

/// Progress of several goals, each on its own ring. `full` is a closed ring.
pub fn radial_bars(k: &Kit, size: [f32; 2], name: &str, full: f32, items: &[Item]) -> El {
    let mut p = Plot::new(k, size);
    let (c, r) = beside(&p);
    let step = r * 0.76 / items.len().max(1) as f32;
    let thick = (step * 0.68).min(14.0);
    for (i, (_, v)) in items.iter().enumerate() {
        let far = r - step * i as f32 - thick / 2.0;
        let (part, ink, hue) = ((v / full.max(f32::EPSILON)).clamp(0.0, 0.9999), p.t.ink.alpha(0.08), p.hue(i).solid);
        p.draw(|shape| shape.stroke_with(arc(c, far, 0.0, 1.0), true, thick, LineCap::Butt, ink));
        p.path(arc(c, far, 0.0, part), thick, hue);
    }
    p.key_column(2.0 * r + space::XXL, items, |v| share(v, full));
    p.done(name, &read(items.iter().copied()))
}

/// One value on a half ring with named zones. A zone is its name and the value where it ends.
pub fn gauge(k: &Kit, size: [f32; 2], name: &str, value: f32, zones: &[Item]) -> El {
    let mut p = Plot::new(k, size);
    let full = zones.last().map_or(1.0, |zone| zone.1).max(f32::EPSILON);
    let r = (size[0] / 2.0 - 36.0).min(size[1] - 44.0);
    let c = [size[0] / 2.0, (size[1] + r) / 2.0 - 8.0];
    let turn = |v: f32| -0.25 + 0.5 * (v / full).clamp(0.0, 1.0);
    let order = [3, 1, 2, 0];
    let mut from = 0.0;
    for (i, (zone, end)) in zones.iter().enumerate() {
        let inside = value >= from && (value < *end || i + 1 == zones.len());
        let hue = p.hue(order[i % order.len()]).solid;
        p.slice(sector(c, r * 0.78, r, turn(from), turn(*end)), if inside { hue } else { hue.alpha(0.30) });
        let spot = around(c, r + 12.0, turn((from + end) / 2.0));
        let side = if spot[0] < c[0] - 20.0 {
            At::End
        } else if spot[0] > c[0] + 20.0 {
            At::Start
        } else {
            At::Middle
        };
        p.text(spot, side, zone, if inside { p.t.ink } else { p.t.second });
        from = *end;
    }
    let (tip, ink) = (around(c, r * 0.72, turn(value)), p.t.ink);
    p.path(vec![around(c, r * 0.46, turn(value)), tip], 3.0, ink);
    centre(&mut p, [c[0], c[1] - 8.0], &short(value), &format!("of {}", short(full)));
    p.done(name, &format!("{} of {}", short(value), short(full)))
}

/// Two levels of parts: the groups inside and their parts outside.
pub fn sunburst(k: &Kit, size: [f32; 2], name: &str, groups: &[(&str, &[Item])]) -> El {
    let mut p = Plot::new(k, size);
    let (c, r) = beside(&p);
    let sums: Vec<Item> = groups.iter().map(|(group, parts)| (*group, sum(parts.iter().map(|i| i.1)))).collect();
    let total = sum(sums.iter().map(|i| i.1)).max(f32::EPSILON);
    let mut reads = Vec::new();
    for (i, (from, to)) in turns(&sums).into_iter().enumerate() {
        let hue = p.hue(i).solid;
        p.slice(sector(c, r * 0.30, r * 0.64, from, to), hue);
        for (at, (a, b)) in turns(groups[i].1).into_iter().enumerate() {
            let (a, b) = (from + (to - from) * a, from + (to - from) * b);
            let shade = if at % 2 == 0 { 0.62 } else { 0.42 };
            p.slice(sector(c, r * 0.66, r, a, b), hue.alpha(shade));
        }
        reads.push(format!("{} {}: {}", groups[i].0, short(sums[i].1), read(groups[i].1.iter().copied())));
    }
    // Each group with its parts below it.
    let count = sum(groups.iter().map(|g| g.1.len() as f32 + 1.0));
    let step = (size[1] / count.max(1.0)).min(22.0);
    let (x, mut y) = (2.0 * r + space::XXL, (size[1] - step * count) / 2.0 + step / 2.0);
    for (i, (group, parts)) in groups.iter().enumerate() {
        let says = share(sums[i].1, total);
        let side = width(&says, data_style()) + space::SM;
        p.disc([x + 4.0, y], 4.0, p.hue(i).solid);
        p.text_in([x + 14.0, y], At::Start, group, size[0] - x - 14.0 - side, p.t.ink);
        p.number([size[0], y], At::End, &says, p.t.ink);
        y += step;
        for (part, v) in *parts {
            p.text_in([x + 14.0, y], At::Start, part, size[0] - x - 14.0 - side, p.t.second);
            p.number([size[0], y], At::End, &short(*v), p.t.second);
            y += step;
        }
    }
    p.done(name, &reads.join("; "))
}

/// The profile of one or more things over the same qualities, each from 0 to `full`.
pub fn radar(k: &Kit, size: [f32; 2], name: &str, axes: &[&str], full: f32, series: &[Series]) -> El {
    let mut p = Plot::new(k, size);
    let names: Vec<_> = series.iter().enumerate().map(|(i, s)| (s.0, p.hue(i).solid)).collect();
    let top = p.legend(names);
    let r = ((size[1] - top) / 2.0 - 20.0).min(size[0] / 2.0 - 40.0);
    let c = [size[0] / 2.0, top + (size[1] - top) / 2.0];
    let n = axes.len().max(3) as f32;
    let ring = |part: f32| (0..axes.len()).map(|i| around(c, r * part, i as f32 / n)).collect::<Vec<Point>>();
    let hairline = p.t.hairline;
    for part in [0.25, 0.5, 0.75, 1.0] {
        p.draw(|shape| shape.stroke_with(ring(part), true, 1.0, LineCap::Butt, hairline));
    }
    for (i, axis) in axes.iter().enumerate() {
        let turn = i as f32 / n;
        p.line(c, around(c, r, turn), 1.0, hairline);
        let spot = around(c, r + 12.0, turn);
        let side = match spot[0] - c[0] {
            x if x < -8.0 => At::End,
            x if x > 8.0 => At::Start,
            _ => At::Middle,
        };
        p.text(spot, side, axis, p.t.second);
    }
    for (i, (_, values)) in series.iter().enumerate() {
        let spot = |(at, v): (usize, &f32)| around(c, r * (v / full.max(f32::EPSILON)).clamp(0.0, 1.0), at as f32 / n);
        let points: Vec<Point> = values.iter().take(axes.len()).enumerate().map(spot).collect();
        let hue = p.hue(i).solid;
        p.fill(points.clone(), hue.alpha(0.14));
        p.draw(|shape| shape.stroke_with(points.clone(), true, 2.0, LineCap::Round, hue));
        points.into_iter().for_each(|at| p.disc(at, 3.0, hue));
    }
    let reads: Vec<String> =
        series.iter().map(|(who, values)| format!("{who}: {}", read(axes.iter().copied().zip(values.iter().copied())))).collect();
    p.done(name, &reads.join("; "))
}

/// How much goes between each two groups. `flows[a][b]` goes from a to b.
pub fn chord(k: &Kit, size: [f32; 2], name: &str, names: &[&str], flows: &[&[f32]]) -> El {
    let mut p = Plot::new(k, size);
    let (c, r) = beside(&p);
    let flow = |a: usize, b: usize| flows.get(a).and_then(|row| row.get(b)).copied().unwrap_or(0.0).max(0.0);
    let n = names.len();
    let out: Vec<Item> = names.iter().enumerate().map(|(a, name)| (*name, sum((0..n).map(|b| flow(a, b))))).collect();
    let gap = 0.012;
    let total = sum(out.iter().map(|i| i.1)).max(f32::EPSILON);
    let unit = (1.0 - gap * n as f32) / total;
    // Where each flow leaves its group.
    let mut at = 0.0;
    let mut ends = vec![vec![(0.0, 0.0); n]; n];
    let mut rims = Vec::new();
    for (a, row) in ends.iter_mut().enumerate() {
        let from = at;
        // The flow to the group before this one comes first, so that the ribbons cross less.
        for b in (1..n).map(|back| (a + n - back) % n).chain([a]) {
            row[b] = (at, at + flow(a, b) * unit);
            at = row[b].1;
        }
        rims.push((from, at));
        at += gap;
    }
    let bend = |a: Point, b: Point| {
        (1..16).map(move |i| {
            let t = i as f32 / 16.0;
            let (p, q, s) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t);
            [p * a[0] + q * c[0] + s * b[0], p * a[1] + q * c[1] + s * b[1]]
        })
    };
    let near = r * 0.88;
    for (a, b) in (0..n).flat_map(|a| (a + 1..n).map(move |b| (a, b))) {
        let (one, two) = (ends[a][b], ends[b][a]);
        if flow(a, b) + flow(b, a) <= 0.0 {
            continue;
        }
        let mut points = arc(c, near, one.0, one.1);
        points.extend(bend(around(c, near, one.1), around(c, near, two.0)));
        points.extend(arc(c, near, two.0, two.1));
        points.extend(bend(around(c, near, two.1), around(c, near, one.0)));
        // The ribbon has the colour of the group that gives more.
        let lead = if flow(a, b) >= flow(b, a) { a } else { b };
        p.fill(points, p.hue(lead).solid.alpha(0.42));
    }
    for (i, (from, to)) in rims.into_iter().enumerate() {
        p.fill(sector(c, r * 0.91, r, from, to), p.hue(i).solid);
    }
    p.key_column(2.0 * r + space::XXL, &out, short);
    let mut reads = Vec::new();
    for a in 0..n {
        reads.extend((0..n).filter(|b| flow(a, *b) > 0.0).map(|b| format!("{} to {} {}", names[a], names[b], short(flow(a, b)))));
    }
    p.done(name, &reads.join(", "))
}

/// What three sets share. `pairs` is first and second, second and third, then first and third.
pub fn venn(k: &Kit, size: [f32; 2], name: &str, sets: [&str; 3], only: [f32; 3], pairs: [f32; 3], all: f32) -> El {
    let mut p = Plot::new(k, size);
    let r = ((size[1] - 40.0) / 3.5).min(size[0] / 4.2);
    let c = [size[0] / 2.0, 20.0 + r * 1.58];
    let spread = r * 0.62;
    // The first two sets are above and the third one is below them.
    let middles = [around(c, spread, 5.0 / 6.0), around(c, spread, 1.0 / 6.0), around(c, spread, 0.5)];
    for (i, middle) in middles.iter().enumerate() {
        let hue = p.hue(i).solid;
        p.disc(*middle, r, hue.alpha(0.20));
        let ring = arc(*middle, r, 0.0, 1.0);
        p.draw(|shape| shape.stroke_with(ring, true, 1.5, LineCap::Butt, hue));
    }
    let ink = p.t.ink;
    for (i, turn) in [5.0 / 6.0, 1.0 / 6.0, 0.5].into_iter().enumerate() {
        p.number(around(c, r * 1.05, turn), At::Middle, &short(only[i]), ink);
    }
    for (i, turn) in [0.0, 1.0 / 3.0, 2.0 / 3.0].into_iter().enumerate() {
        p.number(around(c, r * 0.58, turn), At::Middle, &short(pairs[i]), ink);
    }
    p.number(c, At::Middle, &short(all), ink);
    p.text([middles[0][0] - r * 0.9, middles[0][1] - r * 0.78], At::End, sets[0], ink);
    p.text([middles[1][0] + r * 0.9, middles[1][1] - r * 0.78], At::Start, sets[1], ink);
    p.text([middles[2][0] + r * 0.9, middles[2][1] + r * 0.62], At::Start, sets[2], ink);
    let two = |a: usize, b: usize, v: f32| format!("{} and {} {}", sets[a], sets[b], short(v));
    let reads = [
        read(sets.iter().copied().zip(only)),
        two(0, 1, pairs[0]),
        two(1, 2, pairs[1]),
        two(0, 2, pairs[2]),
        format!("all three {}", short(all)),
    ];
    p.done(name, &reads.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slices_fill_one_turn() {
        let turns = turns(&[("a", 1.0), ("b", 2.0), ("c", 1.0)]);
        assert_eq!(turns[0].0, 0.0);
        assert!(turns.windows(2).all(|two| two[0].1 == two[1].0), "no gap between two slices");
        assert!((turns[2].1 - 1.0).abs() < 1e-5);
        assert_eq!(turns[1], (0.25, 0.75));
    }
}
