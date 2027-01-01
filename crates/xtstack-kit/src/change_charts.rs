//! Charts of values that change or spread along one axis: steps, ranks, forecasts, ridges and
//! cumulative curves.

use rune::El;
use rune_kit::Kit;

use crate::chart_plot::{At, Plot, Point, Scale, Series, most, read, short, width};
use crate::connector_lines::curve;
use crate::point_charts::{cross, density, read_spread, sorted, spot};
use crate::theme::space;
use crate::type_styles::{body_small_style, data_style};

/// A value that stays the same until it jumps, such as a price or a limit.
pub fn steps(k: &Kit, size: [f32; 2], name: &str, labels: &[&str], values: &[f32]) -> El {
    let mut p = Plot::new(k, size);
    let field = p.field(space::MD, Scale::new(values.iter().copied(), true));
    let (n, band, hue) = (labels.len(), field.band(labels.len()), p.hue(0).solid);
    let mut points: Vec<Point> = Vec::new();
    for (i, v) in values.iter().take(n).enumerate() {
        let (x, y) = (field.area[0] + band * i as f32, field.y(*v));
        // A value that stays the same makes the last part longer.
        if points.last().is_some_and(|last| last[1] == y) {
            points.pop();
        } else {
            points.push([x, y]);
        }
        points.push([x + band, y]);
        p.hot([x, field.area[1], band, field.area[3]], format!("{}: {}", labels[i], short(*v)));
    }
    if let (Some(first), Some(last)) = (points.first().copied(), points.last().copied()) {
        let mut area = points.clone();
        area.extend([[last[0], field.y(0.0)], [first[0], field.y(0.0)]]);
        p.fill(area, hue.alpha(0.18));
        p.path(points, 2.0, hue);
    }
    p.bands(&field, labels);
    p.done(name, &read(labels.iter().copied().zip(values.iter().copied())))
}

/// The rank of each name at each moment. Rank 1 is at the top.
pub fn bumps(k: &Kit, size: [f32; 2], name: &str, moments: &[&str], list: &[(&str, &[usize])]) -> El {
    const R: f32 = 9.0;
    let mut p = Plot::new(k, size);
    let side = most(list.iter().map(|row| width(row.0, body_small_style()))).min(size[0] * 0.25) + R + space::SM;
    let last = list.iter().flat_map(|row| row.1.iter().copied()).max().unwrap_or(1).max(1);
    let (head, steps) = (22.0, moments.len().saturating_sub(1).max(1) as f32);
    let x = |at: usize| side + (size[0] - 2.0 * side) * at as f32 / steps;
    let y = |rank: usize| head + (size[1] - head) * (rank.max(1) as f32 - 0.5) / last as f32;
    for (at, moment) in moments.iter().enumerate() {
        p.text([x(at), 9.0], At::Middle, moment, p.t.second);
    }
    let mut reads = Vec::new();
    for (i, (who, ranks)) in list.iter().enumerate() {
        let hue = p.hue(i).solid;
        let spots: Vec<Point> = ranks.iter().take(moments.len()).enumerate().map(|(at, rank)| [x(at), y(*rank)]).collect();
        for pair in spots.windows(2) {
            p.path(curve(pair[0], pair[1]), 3.0, hue);
        }
        for (at, rank) in spots.iter().zip(*ranks) {
            p.disc(*at, R, hue);
            p.on_mark(*at, &rank.to_string(), data_style(), hue);
        }
        if let (Some(first), Some(last)) = (spots.first(), spots.last()) {
            let room = side - R - space::SM;
            p.text_in([side - R - space::SM, first[1]], At::End, who, room, p.t.ink);
            p.text_in([last[0] + R + space::SM, last[1]], At::Start, who, room, p.t.ink);
        }
        reads.push(format!("{who}: {}", read(moments.iter().copied().zip(ranks.iter().map(|rank| *rank as f32)))));
    }
    p.done(name, &reads.join("; "))
}

/// Measured values and then a forecast: its lowest, middle and highest value for each label.
/// `names` names the two parts.
pub fn forecast(k: &Kit, size: [f32; 2], name: &str, names: [&str; 2], labels: &[&str], values: &[f32], guess: &[[f32; 3]]) -> El {
    let mut p = Plot::new(k, size);
    let (past, next) = (p.hue(0).solid, p.hue(1).solid);
    let top = p.legend(names.into_iter().zip([past, next]));
    let field = p.field(top, Scale::new(values.iter().copied().chain(guess.iter().flatten().copied()), true));
    let n = labels.len();
    let solid: Vec<Point> = values.iter().enumerate().map(|(i, v)| [field.x(i, n), field.y(*v)]).collect();
    let part = |at: usize| -> Vec<Point> {
        // The forecast starts at the last measured value.
        let more = guess.iter().enumerate().map(|(i, three)| [field.x(values.len() + i, n), field.y(three[at])]);
        solid.last().copied().into_iter().chain(more).collect()
    };
    let mut area = part(2);
    area.extend(part(0).into_iter().rev());
    p.fill(area, next.alpha(0.20));
    p.dashed(&part(1), 2.0, next);
    p.path(solid.clone(), 2.0, past);
    if let Some(now) = solid.last() {
        p.mark(*now, 3.5, past);
    }
    for (i, label) in labels.iter().enumerate() {
        let says = match (values.get(i), i.checked_sub(values.len()).and_then(|at| guess.get(at))) {
            (Some(v), _) => short(*v),
            (None, Some([low, middle, high])) => format!("{}, between {} and {}", short(*middle), short(*low), short(*high)),
            _ => continue,
        };
        p.hot([field.x(i, n) - field.band(n) / 2.0, field.area[1], field.band(n), field.area[3]], format!("{label}: {says}"));
    }
    p.bands(&field, labels);
    let all = values.iter().copied().chain(guess.iter().map(|three| three[1]));
    p.done(name, &format!("{}. {} starts after {} values", read(labels.iter().copied().zip(all)), names[1], values.len()))
}

/// The shape of each group on the same axis, one behind the other.
pub fn ridges(k: &Kit, size: [f32; 2], name: &str, groups: &[Series]) -> El {
    let mut p = Plot::new(k, size);
    let left = most(groups.iter().map(|g| width(g.0, body_small_style()))).min(size[0] * 0.35) + space::MD;
    let scale = Scale::new(groups.iter().flat_map(|g| g.1.iter().copied()), true);
    // The last number of the axis needs half of its width at the right.
    let (wide, foot) = (size[0] - left - space::MD, size[1] - 20.0);
    for v in &scale.ticks {
        let x = left + wide * scale.part(*v);
        p.line([x, 0.0], [x, foot], 1.0, p.t.hairline);
        p.number([x, size[1] - 8.0], At::Middle, &short(*v), p.t.second);
    }
    let lists: Vec<Vec<f32>> = groups.iter().map(|g| sorted(g.1)).collect();
    let shapes: Vec<Vec<f32>> = lists
        .iter()
        .map(|list| {
            let at = |i: usize| scale.lo + (scale.hi - scale.lo) * i as f32 / 80.0;
            (0..=80).map(|i| if list.is_empty() { 0.0 } else { density(list, at(i)) }).collect()
        })
        .collect();
    let top = most(shapes.iter().flatten().copied()).max(f32::EPSILON);
    let step = foot / (groups.len() as f32 + 0.7);
    for (i, shape) in shapes.iter().enumerate() {
        let (base, hue, ground) = (step * (i as f32 + 1.7), p.hue(i).solid, p.t.panel);
        let line: Vec<Point> =
            shape.iter().enumerate().map(|(at, d)| [left + wide * at as f32 / 80.0, base - step * 1.6 * d / top]).collect();
        let mut area = line.clone();
        area.extend([[left + wide, base], [left, base]]);
        p.fill(area.clone(), ground.alpha(0.72));
        p.fill(area, hue.alpha(0.34));
        p.path(line, 1.5, hue);
        p.text_in([left - space::MD, base - 8.0], At::End, groups[i].0, left - space::MD, p.t.second);
    }
    p.done(name, &read_spread(groups))
}

/// The share of the values that are at or below each value. `unit` names the horizontal axis.
pub fn cumulative(k: &Kit, size: [f32; 2], name: &str, unit: &str, groups: &[Series]) -> El {
    let mut p = Plot::new(k, size);
    let names: Vec<_> = groups.iter().enumerate().map(|(i, g)| (g.0, p.hue(i).solid)).collect();
    let top = p.legend(names);
    let all: Vec<Point> = groups.iter().flat_map(|g| sorted(g.1)).map(|v| [v, 100.0]).collect();
    let (field, scale) = cross(&mut p, top, [unit, "Share, %"], &all);
    for (i, (_, values)) in groups.iter().enumerate() {
        let list = sorted(values);
        let mut points = vec![spot(&field, &scale, [scale.lo, 0.0])];
        for (at, v) in list.iter().enumerate() {
            let share = |count: usize| 100.0 * count as f32 / list.len() as f32;
            points.extend([spot(&field, &scale, [*v, share(at)]), spot(&field, &scale, [*v, share(at + 1)])]);
        }
        if !list.is_empty() {
            points.push(spot(&field, &scale, [scale.hi, 100.0]));
        }
        p.path(points, 2.0, p.hue(i).solid);
    }
    p.done(name, &read_spread(groups))
}
