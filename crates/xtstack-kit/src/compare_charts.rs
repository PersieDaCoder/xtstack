//! Charts that compare names by more than one value: shares that add up, two sides, and values that
//! are not exact.

use rune::El;
use rune_kit::Kit;

use crate::chart_plot::{At, Item, Plot, Scale, Series, most, read, short, sum, width};
use crate::design_tokens::corner;
use crate::theme::space;
use crate::type_styles::{body_small_style, data_style};

/// The bars go from high to low. The line is the share that they reach together, and the dashed
/// line is 80%.
pub fn pareto(k: &Kit, size: [f32; 2], name: &str, items: &[Item]) -> El {
    let mut p = Plot::new(k, size);
    let mut list: Vec<Item> = items.iter().copied().filter(|i| i.1 > 0.0).collect();
    list.sort_by(|a, b| b.1.total_cmp(&a.1));
    let total = sum(list.iter().map(|i| i.1)).max(f32::EPSILON);
    let field = p.field(space::MD, Scale::steps([100.0], true, 5));
    let (n, wide) = (list.len(), (field.band(list.len()) * 0.64).min(48.0));
    let (limit, ink, hue) = (field.y(80.0), p.t.second, p.hue(1).solid);
    p.dashed(&[[field.area[0], limit], [size[0], limit]], 1.5, ink);
    let mut done = 0.0;
    let mut points = Vec::new();
    for (i, (label, v)) in list.iter().enumerate() {
        let (x, part) = (field.x(i, n), v / total * 100.0);
        done += part;
        p.bar(x - wide / 2.0, wide, field.y(0.0), field.y(part), p.hue(0).solid);
        points.push([x, field.y(done)]);
        let band = [x - field.band(n) / 2.0, field.area[1], field.band(n), field.area[3]];
        p.hot(band, format!("{label}: {}, {}% with those before it", short(*v), done.round()));
    }
    p.path(points.clone(), 2.0, hue);
    for at in points {
        p.mark(at, 3.5, hue);
    }
    p.bands(&field, &list.iter().map(|i| i.0).collect::<Vec<_>>());
    p.done(name, &read(list))
}

/// Two values for each name, one to the left and one to the right, on the same scale.
pub fn mirror_bars(k: &Kit, size: [f32; 2], name: &str, sides: [&str; 2], list: &[(&str, f32, f32)]) -> El {
    let mut p = Plot::new(k, size);
    let hues = [p.hue(0).solid, p.hue(1).solid];
    let names = most(list.iter().map(|row| width(row.0, body_small_style()))).min(size[0] * 0.3) + 2.0 * space::MD;
    let values = most(list.iter().flat_map(|row| [row.1, row.2]).map(|v| width(&short(v), data_style()))) + space::SM;
    let top = most(list.iter().flat_map(|row| [row.1, row.2])).max(f32::EPSILON);
    let (middle, room, head) = (size[0] / 2.0, (size[0] - names) / 2.0 - values, 22.0);
    let (left, right) = (middle - names / 2.0, middle + names / 2.0);
    p.text([left, 9.0], At::End, sides[0], p.t.second);
    p.text([right, 9.0], At::Start, sides[1], p.t.second);
    let step = (size[1] - head) / list.len().max(1) as f32;
    let high = (step * 0.72).min(28.0);
    for (i, (label, one, two)) in list.iter().enumerate() {
        let y = head + step * (i as f32 + 0.5);
        let [a, b] = [one, two].map(|v| room * (v / top).max(0.0));
        let r = corner::MARK.min(high / 2.0).min(a);
        p.draw(|shape| shape.rounded_rect_corners([left - a, y - high / 2.0, a, high], [r, 0.0, 0.0, r], hues[0]));
        p.lying([right, y - high / 2.0, b, high], hues[1]);
        p.text_in([middle, y], At::Middle, label, names - space::MD, p.t.ink);
        p.number([left - a - space::SM, y], At::End, &short(*one), p.t.second);
        p.number([right + b + space::SM, y], At::Start, &short(*two), p.t.second);
        p.hot([0.0, y - step / 2.0, size[0], step], format!("{label}: {} {}, {} {}", sides[0], short(*one), sides[1], short(*two)));
    }
    let reads: Vec<String> = list.iter().map(|row| format!("{}: {}", row.0, read(sides.into_iter().zip([row.1, row.2])))).collect();
    p.done(name, &reads.join("; "))
}

/// Columns as wide as their totals, cut by the share of each series. So each area is a value.
pub fn mosaic(k: &Kit, size: [f32; 2], name: &str, labels: &[&str], series: &[Series]) -> El {
    const GAP: f32 = 2.0;
    let mut p = Plot::new(k, size);
    let hues: Vec<_> = (0..series.len()).map(|i| p.hue(i).solid).collect();
    let top = p.legend(series.iter().map(|s| s.0).zip(hues.iter().copied())) + space::XS;
    let value = |s: &Series, at: usize| s.1.get(at).copied().unwrap_or(0.0).max(0.0);
    let totals: Vec<f32> = (0..labels.len()).map(|at| sum(series.iter().map(|s| value(s, at)))).collect();
    let all = sum(totals.iter().copied()).max(f32::EPSILON);
    let room = [size[0] - GAP * labels.len().saturating_sub(1) as f32, size[1] - top - 22.0];
    let mut x = 0.0;
    let mut reads = Vec::new();
    for (at, label) in labels.iter().enumerate() {
        let (wide, total) = (room[0] * totals[at] / all, totals[at].max(f32::EPSILON));
        let mut y = top;
        for (i, s) in series.iter().enumerate() {
            let part = value(s, at) / total;
            let high = room[1] * part;
            let says = format!("{}%", (part * 100.0).round());
            p.block([x, y, wide, high - GAP], 0.0, hues[i]);
            if width(&says, data_style()) + space::MD <= wide && high >= 20.0 {
                p.on_mark([x + wide / 2.0, y + high / 2.0], &says, data_style(), hues[i]);
            }
            p.hot([x, y, wide, high - GAP], format!("{label}, {}: {}, {says}", s.0, short(value(s, at))));
            y += high;
        }
        p.text_in([x + wide / 2.0, size[1] - 9.0], At::Middle, label, wide, p.t.second);
        reads.push(format!("{label} {}: {}", short(totals[at]), read(series.iter().map(|s| (s.0, value(s, at))))));
        x += wide + GAP;
    }
    p.done(name, &reads.join("; "))
}

/// A value for each name and the range where the true value can be: name, value, low and high.
pub fn error_bars(k: &Kit, size: [f32; 2], name: &str, list: &[(&str, f32, f32, f32)]) -> El {
    let mut p = Plot::new(k, size);
    let field = p.field(space::MD, Scale::new(list.iter().flat_map(|row| [row.1, row.2, row.3]), true));
    let mut reads = Vec::new();
    for (i, (label, v, low, high)) in list.iter().enumerate() {
        let (x, hue) = (field.x(i, list.len()), p.hue(0).solid);
        p.line([x, field.y(*low)], [x, field.y(*high)], 2.0, hue);
        for end in [low, high] {
            p.line([x - 7.0, field.y(*end)], [x + 7.0, field.y(*end)], 2.0, hue);
        }
        p.mark([x, field.y(*v)], 5.0, hue);
        let says = format!("{label}: {}, between {} and {}", short(*v), short(*low), short(*high));
        p.hot([x - field.band(list.len()) / 2.0, field.area[1], field.band(list.len()), field.area[3]], says.clone());
        reads.push(says);
    }
    p.bands(&field, &list.iter().map(|row| row.0).collect::<Vec<_>>());
    p.done(name, &reads.join("; "))
}
