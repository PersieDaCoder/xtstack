//! Charts whose mark is a line: show a change over time, or follow one row through many scales.

use rune::El;
use rune_kit::Kit;

use crate::chart_plot::{At, Field, Plot, Point, Scale, Series, most, read, short, sum, width};
use crate::design_tokens::corner;
use crate::theme::space;
use crate::type_styles::{body_small_style, data_style};

/// One line of a line chart.
#[derive(Clone, Copy, Debug)]
pub struct Line<'a> {
    pub name: &'a str,
    /// One value for each label. A value that is not a number leaves a gap.
    pub values: &'a [f32],
    /// A plan, a target or a forecast.
    pub dashed: bool,
}

fn read_lines<'a>(labels: &[&str], lines: impl Iterator<Item = Series<'a>>) -> String {
    lines
        .map(|(name, values)| format!("{name}: {}", read(labels.iter().copied().zip(values.iter().copied()))))
        .collect::<Vec<_>>()
        .join("; ")
}

/// One or more lines over the same labels. A dashed line is a plan, so a burndown is two lines.
pub fn lines(k: &Kit, size: [f32; 2], name: &str, labels: &[&str], lines: &[Line]) -> El {
    let mut p = Plot::new(k, size);
    let hue = |p: &Plot, i: usize| if lines[i].dashed { p.t.second } else { p.hue(i).solid };
    let names: Vec<_> = lines.iter().enumerate().map(|(i, line)| (line.name, hue(&p, i))).collect();
    let top = if lines.len() > 1 { p.legend(names) } else { space::MD };
    let field = p.field(top, Scale::new(lines.iter().flat_map(|line| line.values.iter().copied()), true));
    let n = labels.len();
    for (i, line) in lines.iter().enumerate() {
        let ink = hue(&p, i);
        let spots: Vec<(usize, f32)> = line.values.iter().copied().enumerate().collect();
        for run in spots.split(|(_, v)| !v.is_finite()) {
            let points: Vec<Point> = run.iter().map(|(at, v)| [field.x(*at, n), field.y(*v)]).collect();
            if line.dashed {
                p.dashed(&points, 1.5, ink);
            } else {
                let last = points.last().copied();
                p.path(points, 2.0, ink);
                if let Some(last) = last {
                    p.mark(last, 3.5, ink);
                }
            }
        }
    }
    for (at, label) in labels.iter().enumerate() {
        let each = lines.iter().filter_map(|line| line.values.get(at).filter(|v| v.is_finite()).map(|v| (line.name, *v)));
        p.hot([field.x(at, n) - field.band(n) / 2.0, field.area[1], field.band(n), field.area[3]], format!("{label}: {}", read(each)));
    }
    p.bands(&field, labels);
    p.done(name, &read_lines(labels, lines.iter().map(|line| (line.name, line.values))))
}

/// How the areas of an area chart stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stack {
    /// On each other, from zero.
    Sum,
    /// On each other, each label up to 100%.
    Share,
    /// Around a middle line: a stream.
    Stream,
}

/// The lower and the upper edge of each series at each label.
fn layers(series: &[Series], n: usize, stack: Stack) -> Vec<Vec<(f32, f32)>> {
    let value = |s: &Series, at: usize| s.1.get(at).copied().filter(|v| v.is_finite()).unwrap_or(0.0).max(0.0);
    let totals: Vec<f32> = (0..n).map(|at| sum(series.iter().map(|s| value(s, at)))).collect();
    let mut edge: Vec<f32> = totals.iter().map(|total| if stack == Stack::Stream { -total / 2.0 } else { 0.0 }).collect();
    let mut out = Vec::new();
    for s in series {
        let layer = (0..n)
            .map(|at| {
                let unit = if stack == Stack::Share { 100.0 / totals[at].max(f32::EPSILON) } else { 1.0 };
                let low = edge[at];
                edge[at] += value(s, at) * unit;
                (low, edge[at])
            })
            .collect();
        out.push(layer);
    }
    out
}

/// Filled areas over time. One series is a plain area chart.
pub fn areas(k: &Kit, size: [f32; 2], name: &str, labels: &[&str], series: &[Series], stack: Stack) -> El {
    let mut p = Plot::new(k, size);
    let names: Vec<_> = series.iter().enumerate().map(|(i, s)| (s.0, p.hue(i).solid)).collect();
    let top = if series.len() > 1 { p.legend(names) } else { space::MD };
    let layers = layers(series, labels.len(), stack);
    let scale = Scale::new(layers.iter().flatten().flat_map(|(low, high)| [*low, *high]), true);
    let n = labels.len();
    let field = if stack == Stack::Stream {
        // The middle line of a stream has no value, so it has no value axis.
        let most = most(layers.iter().flatten().map(|edge| edge.1)).max(f32::EPSILON);
        Field { area: [0.0, top + space::MD, size[0], size[1] - top - 30.0], scale: Scale { lo: -most, hi: most, ticks: Vec::new() } }
    } else {
        p.field(top, scale)
    };
    for (i, layer) in layers.iter().enumerate() {
        let upper: Vec<Point> = layer.iter().enumerate().map(|(at, (_, high))| [field.x(at, n), field.y(*high)]).collect();
        let mut points = upper.clone();
        points.extend(layer.iter().enumerate().rev().map(|(at, (low, _))| [field.x(at, n), field.y(*low)]));
        let hue = p.hue(i).solid;
        if series.len() == 1 {
            p.fill(points, hue.alpha(0.20));
            p.path(upper, 2.0, hue);
        } else {
            p.slice(points, hue);
        }
    }
    for (at, label) in labels.iter().enumerate() {
        let each = series.iter().filter_map(|s| s.1.get(at).map(|v| (s.0, *v)));
        p.hot([field.x(at, n) - field.band(n) / 2.0, field.area[1], field.band(n), field.area[3]], format!("{label}: {}", read(each)));
    }
    p.bands(&field, labels);
    p.done(name, &read_lines(labels, series.iter().copied()))
}

/// A small line without axes for each name, with its last value and its change.
pub fn sparklines(k: &Kit, size: [f32; 2], name: &str, list: &[Series]) -> El {
    let mut p = Plot::new(k, size);
    let step = size[1] / list.len().max(1) as f32;
    let names = most(list.iter().map(|s| width(s.0, body_small_style()))).min(size[0] * 0.35) + space::LG;
    let side = 84.0;
    let mut reads = Vec::new();
    for (i, (label, values)) in list.iter().enumerate() {
        let (Some(first), Some(last)) = (values.first(), values.last()) else { continue };
        let middle = step * (i as f32 + 0.5);
        let scale = Scale::new(values.iter().copied(), false);
        let (high, room) = ((step * 0.64).min(40.0), size[0] - names - side - space::LG);
        let gap = room / (values.len().max(2) - 1) as f32;
        let points: Vec<Point> =
            values.iter().enumerate().map(|(at, v)| [names + gap * at as f32, middle + high / 2.0 - high * scale.part(*v)]).collect();
        let change = (last - first) / first.abs().max(f32::EPSILON) * 100.0;
        let change = format!("{}{}%", if change > 0.0 { "+" } else { "" }, change.round());
        let end = points[points.len() - 1];
        p.text_in([0.0, middle], At::Start, label, names - space::LG, p.t.second);
        p.path(points, 1.5, p.hue(0).solid);
        p.mark(end, 3.0, p.hue(0).solid);
        p.number([size[0] - side + 34.0, middle], At::End, &short(*last), p.t.ink);
        p.number([size[0], middle], At::End, &change, p.t.second);
        if i > 0 {
            p.line([0.0, step * i as f32], [size[0], step * i as f32], 1.0, p.t.hairline);
        }
        let says = format!("{label}: {} to {}, {change}", short(*first), short(*last));
        p.hot([0.0, step * i as f32, size[0], step], says.clone());
        reads.push(says);
    }
    p.done(name, &reads.join("; "))
}

/// The places of texts that want to be at `want`, moved apart so that no two overlap.
fn apart(want: &[f32], gap: f32, top: f32, foot: f32) -> Vec<f32> {
    let mut order: Vec<usize> = (0..want.len()).collect();
    order.sort_by(|a, b| want[*a].total_cmp(&want[*b]));
    let mut out = want.to_vec();
    let mut last = top - gap;
    for at in &order {
        out[*at] = out[*at].max(last + gap);
        last = out[*at];
    }
    let mut next = foot + gap;
    for at in order.iter().rev() {
        out[*at] = out[*at].min(next - gap);
        next = out[*at];
    }
    out
}

/// Each name at two moments: the slope of its line is its change.
pub fn slopes(k: &Kit, size: [f32; 2], name: &str, moments: [&str; 2], list: &[(&str, f32, f32)]) -> El {
    let mut p = Plot::new(k, size);
    let scale = Scale::new(list.iter().flat_map(|row| [row.1, row.2]), false);
    let (top, foot) = (30.0, size[1] - 10.0);
    let y = |v: f32| foot - (foot - top) * scale.part(v);
    let names = most(list.iter().map(|row| width(row.0, body_small_style()))).min(size[0] * 0.3);
    let value = most(list.iter().flat_map(|row| [row.1, row.2]).map(|v| width(&short(v), data_style())));
    let (left, right) = (names + value + space::XL, size[0] - value - space::DENSE);
    for (x, moment, side) in [(left, moments[0], At::Middle), (right, moments[1], At::Middle)] {
        p.text([x, 9.0], side, moment, p.t.second);
        p.line([x, 20.0], [x, size[1]], 1.0, p.t.hairline);
    }
    let starts = apart(&list.iter().map(|row| y(row.1)).collect::<Vec<_>>(), 16.0, top, foot);
    let ends = apart(&list.iter().map(|row| y(row.2)).collect::<Vec<_>>(), 16.0, top, foot);
    for (i, (label, from, to)) in list.iter().enumerate() {
        let ink = if to >= from { p.hue(0).solid } else { p.hue(1).solid };
        let (a, b) = ([left, y(*from)], [right, y(*to)]);
        p.path(vec![a, b], 2.0, ink);
        p.mark(a, 3.5, ink);
        p.mark(b, 3.5, ink);
        p.text_in([0.0, starts[i]], At::Start, label, names, p.t.ink);
        p.number([left - space::MD, starts[i]], At::End, &short(*from), p.t.second);
        p.number([right + space::MD, ends[i]], At::Start, &short(*to), p.t.ink);
    }
    let reads: Vec<String> = list.iter().map(|(label, from, to)| format!("{label} {} to {}", short(*from), short(*to))).collect();
    p.done(name, &reads.join(", "))
}

/// The first, highest, lowest and last value of one period.
#[derive(Clone, Copy, Debug)]
pub struct Candle<'a> {
    pub name: &'a str,
    pub open: f32,
    pub high: f32,
    pub low: f32,
    pub close: f32,
}

/// The range of each period. A hollow body went up and a full body went down.
pub fn candles(k: &Kit, size: [f32; 2], name: &str, list: &[Candle]) -> El {
    let mut p = Plot::new(k, size);
    let field = p.field(space::MD, Scale::new(list.iter().flat_map(|c| [c.high, c.low]), false));
    let n = list.len();
    let wide = (field.band(n) * 0.56).clamp(3.0, 16.0);
    let mut reads = Vec::new();
    for (i, c) in list.iter().enumerate() {
        let (x, up) = (field.x(i, n), c.close >= c.open);
        let ink = if up { p.hue(2).solid } else { p.hue(1).solid };
        let (high, low) = (field.y(c.open.max(c.close)), field.y(c.open.min(c.close)));
        let body = [x - wide / 2.0, high, wide, (low - high).max(2.0)];
        p.line([x, field.y(c.high)], [x, field.y(c.low)], 1.5, ink);
        p.block(body, 0.0, ink);
        if up && body[3] > 4.0 {
            p.block([body[0] + 1.5, body[1] + 1.5, wide - 3.0, body[3] - 3.0], 0.0, p.t.panel);
        }
        let says = format!("{}: open {}, high {}, low {}, close {}", c.name, short(c.open), short(c.high), short(c.low), short(c.close));
        p.hot([x - field.band(n) / 2.0, field.area[1], field.band(n), field.area[3]], says.clone());
        reads.push(says);
    }
    p.bands(&field, &list.iter().map(|c| c.name).collect::<Vec<_>>());
    p.done(name, &reads.join("; "))
}

/// One line for each row through many axes, each with its own scale. The colour is the group.
pub fn parallels(k: &Kit, size: [f32; 2], name: &str, axes: &[&str], groups: &[&str], list: &[(usize, &[f32])]) -> El {
    let mut p = Plot::new(k, size);
    let names: Vec<_> = groups.iter().enumerate().map(|(i, group)| (*group, p.hue(i).solid)).collect();
    let top = p.legend(names) + 14.0;
    let foot = size[1] - 40.0;
    let column = |at: usize| list.iter().filter_map(move |row| row.1.get(at).copied());
    let scales: Vec<Scale> = (0..axes.len()).map(|at| Scale::new(column(at), false)).collect();
    let inset = 24.0;
    let gap = (size[0] - 2.0 * inset) / (axes.len().max(2) - 1) as f32;
    for (at, axis) in axes.iter().enumerate() {
        let x = inset + gap * at as f32;
        p.line([x, top], [x, foot], 1.0, p.t.outline);
        p.number([x, top - 9.0], At::Middle, &short(scales[at].hi), p.t.second);
        p.number([x, foot + 10.0], At::Middle, &short(scales[at].lo), p.t.second);
        p.text_in([x, foot + 28.0], At::Middle, axis, gap - space::XS, p.t.ink);
    }
    for (group, values) in list {
        let spots = values.iter().zip(&scales).enumerate();
        let points: Vec<Point> = spots.map(|(at, (v, scale))| [inset + gap * at as f32, foot - (foot - top) * scale.part(*v)]).collect();
        p.path(points, 1.5, p.hue(*group).solid.alpha(0.8));
    }
    let reads: Vec<String> = list
        .iter()
        .map(|(group, values)| format!("{}: {}", groups.get(*group).unwrap_or(&""), read(axes.iter().copied().zip(values.iter().copied()))))
        .collect();
    p.done(name, &reads.join("; "))
}

/// A progress line: how much of a whole is done, with its parts.
pub fn progress(k: &Kit, size: [f32; 2], name: &str, items: &[(&str, f32)]) -> El {
    let mut p = Plot::new(k, size);
    let total = sum(items.iter().map(|i| i.1)).max(f32::EPSILON);
    let high = 20.0;
    let mut x = 0.0;
    for (i, (label, v)) in items.iter().enumerate() {
        let wide = size[0] * v / total;
        p.block([x, 0.0, wide - 1.5, high], corner::MARK, p.hue(i).solid);
        p.hot([x, 0.0, wide, high], format!("{label}: {}", short(*v)));
        x += wide;
    }
    let step = ((size[1] - high - space::LG) / items.len().max(1) as f32).min(26.0);
    for (i, (label, v)) in items.iter().enumerate() {
        let y = high + space::LG + step * (i as f32 + 0.5);
        p.block([0.0, y - 5.0, 10.0, 10.0], corner::MARK, p.hue(i).solid);
        p.text([16.0, y], At::Start, label, p.t.ink);
        p.number([size[0] - 56.0, y], At::End, &short(*v), p.t.ink);
        p.number([size[0], y], At::End, &format!("{}%", (v / total * 100.0).round()), p.t.second);
    }
    p.done(name, &read(items.iter().copied()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layers_stack_without_a_gap() {
        let series: [Series; 2] = [("a", &[1.0, 3.0]), ("b", &[3.0, 1.0])];
        let sums = layers(&series, 2, Stack::Sum);
        assert_eq!(sums, [[(0.0, 1.0), (0.0, 3.0)], [(1.0, 4.0), (3.0, 4.0)]]);
        let shares = layers(&series, 2, Stack::Share);
        assert_eq!(shares[1], [(25.0, 100.0), (75.0, 100.0)]);
        let stream = layers(&series, 2, Stack::Stream);
        assert_eq!((stream[0][0].0, stream[1][0].1), (-2.0, 2.0), "a stream is the same above and below its middle");
    }

    #[test]
    fn texts_move_apart_and_stay_inside() {
        let out = apart(&[50.0, 52.0, 99.0, 100.0], 16.0, 0.0, 100.0);
        let mut sorted = out.clone();
        sorted.sort_by(f32::total_cmp);
        assert!(sorted.windows(2).all(|two| two[1] - two[0] >= 15.99), "{out:?}");
        assert!(sorted[3] <= 100.0 && sorted[0] >= 0.0);
    }
}
