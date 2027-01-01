//! Charts whose mark is a bar: compare values, show their parts, or show how a total changes.

use rune::El;
use rune_kit::Kit;

use crate::chart_plot::{At, Item, Plot, Scale, Series, most, read, short, sum, width};
use crate::design_tokens::corner;
use crate::theme::space;
use crate::type_styles::{body_small_style, data_style};

/// The share of a band that its bar takes.
const BAR: f32 = 0.64;

/// The name column, the column of the values and the height of a row of a lying chart.
fn rows(p: &Plot, items: &[Item]) -> (f32, f32, f32) {
    let names = most(items.iter().map(|(name, _)| width(name, body_small_style()))).min(p.size[0] * 0.4);
    let values = most(items.iter().map(|(_, v)| width(&short(*v), data_style())));
    (names + space::MD, values + space::SM, p.size[1] / items.len().max(1) as f32)
}

/// Upright bars: one value for each name. Values below zero go down.
pub fn bars(k: &Kit, size: [f32; 2], name: &str, items: &[Item]) -> El {
    let mut p = Plot::new(k, size);
    let field = p.field(space::MD, Scale::new(items.iter().map(|i| i.1), true));
    let (n, wide) = (items.len(), (field.band(items.len()) * BAR).min(48.0));
    for (i, (label, v)) in items.iter().enumerate() {
        let (x, y) = (field.x(i, n), field.y(*v));
        p.bar(x - wide / 2.0, wide, field.y(0.0), y, p.hue(0).solid);
        p.number([x, if *v < 0.0 { y + 9.0 } else { y - 9.0 }], At::Middle, &short(*v), p.t.ink);
        p.hot([x - field.band(n) / 2.0, field.area[1], field.band(n), field.area[3]], format!("{label}: {}", short(*v)));
    }
    p.bands(&field, &items.iter().map(|i| i.0).collect::<Vec<_>>());
    p.done(name, &read(items.iter().copied()))
}

/// Bars that lie down, for long names.
pub fn row_bars(k: &Kit, size: [f32; 2], name: &str, items: &[Item]) -> El {
    let mut p = Plot::new(k, size);
    let (names, values, step) = rows(&p, items);
    let (top, room) = (most(items.iter().map(|i| i.1)).max(f32::EPSILON), size[0] - names - values);
    for (i, (label, v)) in items.iter().enumerate() {
        let (y, long) = (step * (i as f32 + 0.5), room * (v / top).max(0.0));
        let high = (step * BAR).min(28.0);
        p.text_in([names - space::MD, y], At::End, label, names - space::MD, p.t.second);
        p.lying([names, y - high / 2.0, long, high], p.hue(0).solid);
        p.number([names + long + space::SM, y], At::Start, &short(*v), p.t.ink);
        p.hot([0.0, y - step / 2.0, size[0], step], format!("{label}: {}", short(*v)));
    }
    p.done(name, &read(items.iter().copied()))
}

/// What a chart of many series says.
fn read_all(labels: &[&str], series: &[Series]) -> String {
    let each = |(name, values): &Series| format!("{name}: {}", read(labels.iter().copied().zip(values.iter().copied())));
    series.iter().map(each).collect::<Vec<_>>().join("; ")
}

/// Bars of several series side by side.
pub fn grouped_bars(k: &Kit, size: [f32; 2], name: &str, labels: &[&str], series: &[Series]) -> El {
    let mut p = Plot::new(k, size);
    let hues: Vec<_> = (0..series.len()).map(|i| p.hue(i).solid).collect();
    let top = p.legend(series.iter().map(|s| s.0).zip(hues.iter().copied()));
    let field = p.field(top, Scale::new(series.iter().flat_map(|s| s.1.iter().copied()), true));
    let band = field.band(labels.len());
    let wide = (band * 0.76 / series.len().max(1) as f32).min(28.0);
    for (at, label) in labels.iter().enumerate() {
        let start = field.x(at, labels.len()) - wide * series.len() as f32 / 2.0;
        for (i, (who, values)) in series.iter().enumerate() {
            let Some(v) = values.get(at).copied().filter(|v| v.is_finite()) else { continue };
            let x = start + wide * i as f32;
            p.bar(x + 1.0, wide - 2.0, field.y(0.0), field.y(v), hues[i]);
            p.hot([x, field.area[1], wide, field.area[3]], format!("{label}, {who}: {}", short(v)));
        }
    }
    p.bands(&field, labels);
    p.done(name, &read_all(labels, series))
}

/// Bars that stack their series. With `share`, every bar is 100% and shows only the mix.
pub fn stacked_bars(k: &Kit, size: [f32; 2], name: &str, labels: &[&str], series: &[Series], share: bool) -> El {
    let mut p = Plot::new(k, size);
    let hues: Vec<_> = (0..series.len()).map(|i| p.hue(i).solid).collect();
    let top = p.legend(series.iter().map(|s| s.0).zip(hues.iter().copied()));
    let value = |s: &Series, at: usize| s.1.get(at).copied().unwrap_or(0.0).max(0.0);
    let total = |at: usize| sum(series.iter().map(|s| value(s, at)));
    let scale = if share { Scale::new([100.0], true) } else { Scale::new((0..labels.len()).map(total), true) };
    let field = p.field(top, scale);
    let wide = (field.band(labels.len()) * BAR).min(48.0);
    for (at, label) in labels.iter().enumerate() {
        let x = field.x(at, labels.len()) - wide / 2.0;
        let unit = if share { 100.0 / total(at).max(f32::EPSILON) } else { 1.0 };
        let last = series.iter().rposition(|s| value(s, at) > 0.0);
        let mut done = 0.0;
        for (i, s) in series.iter().enumerate() {
            let v = value(s, at) * unit;
            if v <= 0.0 {
                continue;
            }
            let (base, end) = (field.y(done), field.y(done + v));
            // A thin line of the ground stays between two parts.
            let gap = if done > 0.0 { 1.5 } else { 0.0 };
            if last == Some(i) {
                p.bar(x, wide, base - gap, end, hues[i]);
            } else {
                p.block([x, end, wide, base - end - gap], 0.0, hues[i]);
            }
            let says = if share { format!("{}%", v.round()) } else { short(v) };
            p.hot([x, end, wide, base - end], format!("{label}, {}: {says}", s.0));
            done += v;
        }
    }
    p.bands(&field, labels);
    p.done(name, &read_all(labels, series))
}

/// A dot on a thin line for each name: a bar chart with less ink, for many rows.
pub fn lollipops(k: &Kit, size: [f32; 2], name: &str, items: &[Item]) -> El {
    let mut p = Plot::new(k, size);
    let (names, values, step) = rows(&p, items);
    let (top, room) = (most(items.iter().map(|i| i.1)).max(f32::EPSILON), size[0] - names - values - 8.0);
    for (i, (label, v)) in items.iter().enumerate() {
        let (y, end) = (step * (i as f32 + 0.5), names + room * (v / top).max(0.0));
        p.text_in([names - space::MD, y], At::End, label, names - space::MD, p.t.second);
        p.line([names, y], [end, y], 2.0, p.t.outline);
        p.disc([end, y], 5.0, p.hue(2).solid);
        p.number([end + space::DENSE, y], At::Start, &short(*v), p.t.ink);
        p.hot([0.0, y - step / 2.0, size[0], step], format!("{label}: {}", short(*v)));
    }
    p.done(name, &read(items.iter().copied()))
}

/// One row of a bullet chart.
#[derive(Clone, Copy, Debug)]
pub struct Bullet<'a> {
    pub name: &'a str,
    pub value: f32,
    pub target: f32,
    /// The end of the scale.
    pub full: f32,
}

/// A value against its target. The ground has three steps: low, fair and good.
pub fn bullets(k: &Kit, size: [f32; 2], name: &str, list: &[Bullet]) -> El {
    let mut p = Plot::new(k, size);
    let step = size[1] / list.len().max(1) as f32;
    for (i, row) in list.iter().enumerate() {
        let y = step * i as f32;
        let says = format!("{} of {}", short(row.value), short(row.target));
        let part = |v: f32| size[0] * (v / row.full.max(f32::EPSILON)).clamp(0.0, 1.0);
        let middle = y + 18.0 + (step - 18.0).min(36.0) / 2.0;
        let high = (step - 26.0).clamp(8.0, 24.0);
        let ink = p.t.ink;
        p.text_in([0.0, y + 9.0], At::Start, row.name, size[0] - width(&says, data_style()) - space::MD, ink);
        p.number([size[0], y + 9.0], At::End, &says, p.t.second);
        for (end, shade) in [(1.0, 0.06), (0.75, 0.07), (0.5, 0.08)] {
            p.block([0.0, middle - high / 2.0, size[0] * end, high], corner::MARK, ink.alpha(shade));
        }
        let hue = if row.value >= row.target { p.hue(2) } else { p.hue(1) };
        p.lying([0.0, middle - high / 5.0, part(row.value), high * 0.4], hue.solid);
        p.block([part(row.target) - 1.5, middle - high * 0.42, 3.0, high * 0.84], 0.0, ink);
        p.hot([0.0, y, size[0], step], format!("{}: {says}", row.name));
    }
    let reads: Vec<String> = list.iter().map(|r| format!("{} {} of {}", r.name, short(r.value), short(r.target))).collect();
    p.done(name, &reads.join(", "))
}

/// How a total goes up and down step by step from the first value to the last one.
pub fn waterfall(k: &Kit, size: [f32; 2], name: &str, start: Item, steps: &[Item], end: &str) -> El {
    let mut p = Plot::new(k, size);
    let mut levels = vec![start.1];
    for step in steps {
        levels.push(levels[levels.len() - 1] + step.1);
    }
    let last = levels[levels.len() - 1];
    let field = p.field(space::MD, Scale::new(levels.iter().copied(), true));
    let n = steps.len() + 2;
    let wide = (field.band(n) * BAR).min(48.0);
    let mut labels = vec![start.0];
    labels.extend(steps.iter().map(|s| s.0));
    labels.push(end);
    for (i, label) in labels.iter().enumerate() {
        let x = field.x(i, n) - wide / 2.0;
        let change = (i > 0 && i + 1 < n).then(|| steps[i - 1].1);
        let (from, to, hue) = match change {
            None => (0.0, if i == 0 { start.1 } else { last }, p.t.second),
            Some(v) => (levels[i - 1], levels[i], if v >= 0.0 { p.hue(2).solid } else { p.hue(1).solid }),
        };
        let (high, low) = (field.y(from.max(to)), field.y(from.min(to)));
        p.block([x, high, wide, (low - high).max(1.0)], corner::MARK, hue);
        if i + 1 < n {
            let y = field.y(to);
            p.line([x + wide, y], [x + field.band(n), y], 1.0, p.t.outline);
        }
        let says = change.map_or_else(|| short(to), |v| format!("{}{}", if v > 0.0 { "+" } else { "" }, short(v)));
        p.number([x + wide / 2.0, high - 9.0], At::Middle, &says, p.t.ink);
        p.hot([x, field.area[1], wide, field.area[3]], format!("{label}: {says}"));
    }
    p.bands(&field, &labels);
    p.done(name, &format!("{}, {end} {}", read([start].into_iter().chain(steps.iter().copied())), short(last)))
}

/// The bins of the values: the width of a bin, the start of each one and how many values are in it.
/// The bins start at round values, so their number is near `count`.
fn bins(values: &[f32], count: usize) -> (f32, Vec<(f32, usize)>) {
    let scale = Scale::steps(values.iter().copied(), false, count);
    let step = scale.ticks[1] - scale.ticks[0];
    let mut out: Vec<(f32, usize)> = scale.ticks[..scale.ticks.len() - 1].iter().map(|from| (*from, 0)).collect();
    for v in values.iter().filter(|v| v.is_finite()) {
        let at = (((v - scale.lo) / step) as usize).min(out.len() - 1);
        out[at].1 += 1;
    }
    (step, out)
}

/// How often each range of values occurs.
pub fn histogram(k: &Kit, size: [f32; 2], name: &str, values: &[f32], count: usize) -> El {
    let mut p = Plot::new(k, size);
    let (step, bins) = bins(values, count);
    let field = p.field(space::MD, Scale::new(bins.iter().map(|b| b.1 as f32), true));
    let band = field.band(bins.len());
    let mut reads = Vec::new();
    for (i, (from, found)) in bins.iter().enumerate() {
        let x = field.area[0] + band * i as f32;
        p.bar(x + 0.75, band - 1.5, field.y(0.0), field.y(*found as f32), p.hue(4).solid);
        let says = format!("{} to {}: {found}", short(*from), short(from + step));
        p.hot([x, field.area[1], band, field.area[3]], says.clone());
        reads.push(says);
    }
    for i in (0..=bins.len()).step_by(bins.len().div_ceil(5).max(1)) {
        let x = field.area[0] + band * i as f32;
        p.number([x, field.foot() + 13.0], At::Middle, &short(bins[0].0 + step * i as f32), p.t.second);
    }
    p.done(name, &reads.join(", "))
}

/// How many stay after each step of a process.
pub fn funnel(k: &Kit, size: [f32; 2], name: &str, items: &[Item]) -> El {
    let mut p = Plot::new(k, size);
    let (names, _, step) = rows(&p, items);
    let first = items.first().map_or(1.0, |i| i.1).max(f32::EPSILON);
    let share = |v: f32| format!("{}%", (v / first * 100.0).round());
    let side = width("100%", data_style()) + space::MD;
    let (middle, room) = (names + (size[0] - names - side) / 2.0, size[0] - names - side);
    for (i, (label, v)) in items.iter().enumerate() {
        let (y, high) = (step * i as f32, step * 0.72);
        let half = room * (v / first).clamp(0.0, 1.0) / 2.0;
        let hue = p.hue(0);
        if let Some((_, next)) = items.get(i + 1) {
            let less = room * (next / first).clamp(0.0, 1.0) / 2.0;
            let (top, foot) = (y + high, y + step);
            p.fill(vec![[middle - half, top], [middle + half, top], [middle + less, foot], [middle - less, foot]], hue.solid.alpha(0.22));
        }
        let centre = y + high / 2.0;
        p.text_in([names - space::MD, centre], At::End, label, names - space::MD, p.t.second);
        p.block([middle - half, y, half * 2.0, high], corner::MARK, hue.solid);
        let says = short(*v);
        if width(&says, data_style()) + space::MD <= half * 2.0 {
            p.on_mark([middle, centre], &says, data_style(), hue.solid);
        } else {
            p.number([middle + half + space::XS, centre], At::Start, &says, p.t.ink);
        }
        p.number([size[0], centre], At::End, &share(*v), p.t.second);
        p.hot([0.0, y, size[0], high], format!("{label}: {says}, {} of the first step", share(*v)));
    }
    p.done(name, &read(items.iter().copied()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_value_is_in_one_bin() {
        let values = [1.0, 2.0, 2.5, 9.0, 10.0, 10.0];
        let (step, bins) = bins(&values, 5);
        assert_eq!(bins.iter().map(|b| b.1).sum::<usize>(), values.len());
        assert_eq!(step, 2.0, "a bin has a round width");
        assert!(bins[0].0 <= 1.0 && bins[bins.len() - 1].0 + step >= 10.0);
    }
}
