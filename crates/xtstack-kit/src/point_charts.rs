//! Charts of single points: how two values belong together, and how the values of a group spread.

use rune::El;
use rune_kit::Kit;

use crate::chart_plot::{At, Field, Plot, Point, Scale, Series, most, read, short, width};
use crate::design_tokens::corner;
use crate::theme::space;
use crate::type_styles::data_style;

/// A field with two value axes. `axes` names the horizontal and the vertical one.
pub(crate) fn cross(p: &mut Plot, top: f32, axes: [&str; 2], points: &[Point]) -> (Field, Scale) {
    p.text([0.0, top + 9.0], At::Start, &format!("\u{2191} {}", axes[1]), p.t.second);
    // The name of the horizontal axis takes one line below its numbers.
    p.size[1] -= 16.0;
    let mut field = p.field(top + 18.0, Scale::new(points.iter().map(|at| at[1]), true));
    p.size[1] += 16.0;
    p.text([p.size[0], p.size[1] - 8.0], At::End, &format!("{} \u{2192}", axes[0]), p.t.second);
    let scale = Scale::new(points.iter().map(|at| at[0]), true);
    // The last number of the axis needs half of its width at the right.
    field.area[2] -= width(&short(scale.hi), data_style()) / 2.0;
    for v in &scale.ticks {
        let x = field.area[0] + field.area[2] * scale.part(*v);
        p.number([x, field.foot() + 11.0], At::Middle, &short(*v), p.t.second);
    }
    (field, scale)
}

pub(crate) fn spot(field: &Field, scale: &Scale, at: Point) -> Point {
    [field.area[0] + field.area[2] * scale.part(at[0]), field.y(at[1])]
}

/// One dot for each pair of values. Each group has its colour.
pub fn scatter(k: &Kit, size: [f32; 2], name: &str, axes: [&str; 2], groups: &[(&str, &[Point])]) -> El {
    let mut p = Plot::new(k, size);
    let names: Vec<_> = groups.iter().enumerate().map(|(i, group)| (group.0, p.hue(i).solid)).collect();
    let top = if groups.len() > 1 { p.legend(names) } else { 0.0 };
    let all: Vec<Point> = groups.iter().flat_map(|group| group.1.iter().copied()).collect();
    let (field, scale) = cross(&mut p, top, axes, &all);
    let mut reads = Vec::new();
    for (i, (group, points)) in groups.iter().enumerate() {
        for at in *points {
            let [x, y] = spot(&field, &scale, *at);
            p.mark([x, y], 4.0, p.hue(i).solid);
            p.hot([x - 7.0, y - 7.0, 14.0, 14.0], format!("{group}: {} {}, {} {}", axes[0], short(at[0]), axes[1], short(at[1])));
        }
        reads.push(format!("{group}: {} points", points.len()));
    }
    p.done(name, &format!("{} against {}. {}", axes[1], axes[0], reads.join(", ")))
}

/// Dots whose areas are a third value: name, horizontal value, vertical value and size.
pub fn bubbles(k: &Kit, size: [f32; 2], name: &str, axes: [&str; 2], list: &[(&str, f32, f32, f32)]) -> El {
    let mut p = Plot::new(k, size);
    let top = most(list.iter().map(|b| b.3)).max(f32::EPSILON);
    // The scales go past the values, so that a large circle stays inside the field.
    let mut all: Vec<Point> = list.iter().map(|b| [b.1, b.2]).collect();
    all.push([most(list.iter().map(|b| b.1)) * 1.12, most(list.iter().map(|b| b.2)) * 1.18]);
    let (field, scale) = cross(&mut p, 0.0, axes, &all);
    let far = size[1] * 0.12;
    let mut order: Vec<usize> = (0..list.len()).collect();
    order.sort_by(|a, b| list[*b].3.total_cmp(&list[*a].3));
    for i in order {
        let (label, a, b, v) = list[i];
        let at = spot(&field, &scale, [a, b]);
        let r = (far * (v / top).max(0.0).sqrt()).max(4.0);
        let hue = p.hue(i).solid;
        p.disc(at, r, hue);
        p.disc(at, r - 1.5, p.t.panel);
        p.disc(at, r - 1.5, hue.alpha(0.28));
        p.text([at[0], at[1] - r - 9.0], At::Middle, label, p.t.ink);
        p.hot(
            [at[0] - r, at[1] - r, 2.0 * r, 2.0 * r],
            format!("{label}: {} {}, {} {}, size {}", axes[0], short(a), axes[1], short(b), short(v)),
        );
    }
    let reads: Vec<String> =
        list.iter().map(|(label, a, b, v)| format!("{label} {}, {}, size {}", short(*a), short(*b), short(*v))).collect();
    p.done(name, &format!("{} against {}. {}", axes[1], axes[0], reads.join("; ")))
}

/// The value at a share of the sorted values, between two values when it has to be.
fn at_share(sorted: &[f32], share: f32) -> f32 {
    let place = share * (sorted.len().saturating_sub(1)) as f32;
    let (low, high) = (place.floor() as usize, place.ceil() as usize);
    sorted[low] + (sorted[high] - sorted[low]) * (place - low as f32)
}

/// The finite values from low to high.
pub(crate) fn sorted(values: &[f32]) -> Vec<f32> {
    let mut out: Vec<f32> = values.iter().copied().filter(|v| v.is_finite()).collect();
    out.sort_by(f32::total_cmp);
    out
}

pub(crate) fn read_spread(groups: &[Series]) -> String {
    let each = |(name, values): &Series| {
        let list = sorted(values);
        if list.is_empty() {
            return format!("{name}: no values");
        }
        format!("{name}: {} to {}, middle {}", short(list[0]), short(list[list.len() - 1]), short(at_share(&list, 0.5)))
    };
    groups.iter().map(each).collect::<Vec<_>>().join("; ")
}

fn spread_field(p: &mut Plot, groups: &[Series]) -> Field {
    let field = p.field(space::MD, Scale::new(groups.iter().flat_map(|g| g.1.iter().copied()), true));
    p.bands(&field, &groups.iter().map(|g| g.0).collect::<Vec<_>>());
    field
}

/// Every value of each group as a dot. Dots with the same value sit side by side.
pub fn strips(k: &Kit, size: [f32; 2], name: &str, groups: &[Series]) -> El {
    let mut p = Plot::new(k, size);
    let field = spread_field(&mut p, groups);
    let r = 3.0;
    for (i, (_, values)) in groups.iter().enumerate() {
        let middle = field.x(i, groups.len());
        let mut used: Vec<Point> = Vec::new();
        for v in sorted(values) {
            let y = field.y(v);
            let free = |x: f32| used.iter().all(|at| (at[0] - x).hypot(at[1] - y) >= 2.0 * r + 0.5);
            let steps = (0..24).map(|n| middle + (n + 1) as f32 / 2.0 * if n % 2 == 0 { -1.0 } else { 1.0 } * (r + 0.5) + (r + 0.5) / 2.0);
            let x = std::iter::once(middle).chain(steps).find(|x| free(*x)).unwrap_or(middle);
            used.push([x, y]);
            p.disc([x, y], r, p.hue(i).solid);
        }
        let list = sorted(values);
        if !list.is_empty() {
            let (y, ink) = (field.y(at_share(&list, 0.5)), p.t.ink);
            p.line([middle - 22.0, y], [middle + 22.0, y], 2.0, ink);
        }
    }
    p.done(name, &read_spread(groups))
}

/// The middle half of each group as a box, its middle value as a line, and its usual range as
/// whiskers. A dot is a value far outside.
pub fn box_plot(k: &Kit, size: [f32; 2], name: &str, groups: &[Series]) -> El {
    let mut p = Plot::new(k, size);
    let field = spread_field(&mut p, groups);
    let wide = (field.band(groups.len()) * 0.46).min(44.0);
    for (i, (group, values)) in groups.iter().enumerate() {
        let list = sorted(values);
        if list.is_empty() {
            continue;
        }
        let (x, hue) = (field.x(i, groups.len()), p.hue(i));
        let [low, middle, high] = [0.25, 0.5, 0.75].map(|share| at_share(&list, share));
        let reach = 1.5 * (high - low);
        let usual = |v: &&f32| **v >= low - reach && **v <= high + reach;
        let (least, top) = (list.iter().find(usual).copied().unwrap_or(low), list.iter().rev().find(usual).copied().unwrap_or(high));
        for (from, to) in [(top, high), (low, least)] {
            p.line([x, field.y(from)], [x, field.y(to)], 1.5, hue.solid);
        }
        for end in [top, least] {
            p.line([x - wide / 4.0, field.y(end)], [x + wide / 4.0, field.y(end)], 1.5, hue.solid);
        }
        let body = [x - wide / 2.0, field.y(high), wide, field.y(low) - field.y(high)];
        p.block(body, corner::MARK, hue.solid);
        p.block([body[0] + 1.5, body[1] + 1.5, body[2] - 3.0, body[3] - 3.0], corner::MARK - 1.5, hue.tint);
        let ink = p.t.ink;
        p.line([body[0], field.y(middle)], [body[0] + wide, field.y(middle)], 2.5, ink);
        for v in list.iter().filter(|v| !usual(v)) {
            p.disc([x, field.y(*v)], 2.5, hue.solid);
        }
        let says = format!("{group}: middle {}, half of the values {} to {}", short(middle), short(low), short(high));
        p.hot([x - wide / 2.0, field.area[1], wide, field.area[3]], says);
    }
    p.done(name, &read_spread(groups))
}

/// How dense the values are around one value.
pub(crate) fn density(list: &[f32], at: f32) -> f32 {
    let n = list.len() as f32;
    let mean = list.iter().sum::<f32>() / n;
    let spread = (list.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / n).sqrt().max(f32::EPSILON);
    let reach = 0.9 * spread * n.powf(-0.2);
    list.iter().map(|v| (-0.5 * ((at - v) / reach).powi(2)).exp()).sum::<f32>() / (n * reach)
}

/// The shape of each group: wide where it has many values.
pub fn violins(k: &Kit, size: [f32; 2], name: &str, groups: &[Series]) -> El {
    let mut p = Plot::new(k, size);
    let field = spread_field(&mut p, groups);
    let half = (field.band(groups.len()) * 0.38).min(44.0);
    for (i, (_, values)) in groups.iter().enumerate() {
        let list = sorted(values);
        if list.is_empty() {
            continue;
        }
        let (x, hue, ink) = (field.x(i, groups.len()), p.hue(i).solid, p.t.ink);
        let (low, high) = (list[0], list[list.len() - 1]);
        let steps: Vec<(f32, f32)> =
            (0..=32).map(|n| low + (high - low) * n as f32 / 32.0).map(|v| (field.y(v), density(&list, v))).collect();
        let top = most(steps.iter().map(|s| s.1)).max(f32::EPSILON);
        let mut points: Vec<Point> = steps.iter().map(|(y, d)| [x + half * d / top, *y]).collect();
        points.extend(steps.iter().rev().map(|(y, d)| [x - half * d / top, *y]));
        p.fill(points.clone(), hue.alpha(0.30));
        p.draw(|shape| shape.stroke_with(points, true, 1.5, rune::LineCap::Round, hue));
        p.line([x, field.y(at_share(&list, 0.25))], [x, field.y(at_share(&list, 0.75))], 4.0, ink);
        p.mark([x, field.y(at_share(&list, 0.5))], 3.5, ink);
    }
    p.done(name, &read_spread(groups))
}

/// A range from a low to a high value for each name.
pub fn ranges(k: &Kit, size: [f32; 2], name: &str, ends: [&str; 2], list: &[(&str, f32, f32)]) -> El {
    let mut p = Plot::new(k, size);
    let (one, two, line) = (p.hue(0).solid, p.hue(1).solid, p.t.outline);
    let top = p.legend(ends.into_iter().zip([one, two]));
    let names = most(list.iter().map(|row| width(row.0, crate::type_styles::body_small_style()))).min(size[0] * 0.4) + space::LG;
    let scale = Scale::new(list.iter().flat_map(|row| [row.1, row.2]), true);
    let (step, room) = ((size[1] - top - 20.0) / list.len().max(1) as f32, size[0] - names - space::LG);
    let x = |v: f32| names + room * scale.part(v);
    for v in &scale.ticks {
        p.line([x(*v), top], [x(*v), size[1] - 20.0], 1.0, p.t.hairline);
        p.number([x(*v), size[1] - 8.0], At::Middle, &short(*v), p.t.second);
    }
    for (i, (label, from, to)) in list.iter().enumerate() {
        let y = top + step * (i as f32 + 0.5);
        p.text_in([names - space::LG, y], At::End, label, names - space::LG, p.t.second);
        p.line([x(*from), y], [x(*to), y], 3.0, line);
        p.mark([x(*from), y], 5.0, one);
        p.mark([x(*to), y], 5.0, two);
        p.hot([0.0, y - step / 2.0, size[0], step], format!("{label}: {} {}, {} {}", ends[0], short(*from), ends[1], short(*to)));
    }
    let reads: Vec<String> = list.iter().map(|row| format!("{}: {}", row.0, read(ends.into_iter().zip([row.1, row.2])))).collect();
    p.done(name, &reads.join("; "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_quarters_of_a_group_are_right() {
        let list = sorted(&[4.0, 1.0, 3.0, 2.0, 5.0, f32::NAN]);
        assert_eq!([0.0, 0.25, 0.5, 0.75, 1.0].map(|share| at_share(&list, share)), [1.0, 2.0, 3.0, 4.0, 5.0]);
        assert_eq!(at_share(&[1.0, 2.0], 0.5), 1.5);
        assert_eq!(at_share(&[7.0], 0.75), 7.0);
    }

    #[test]
    fn a_group_is_densest_where_its_values_are() {
        let list = [1.0, 5.0, 5.1, 5.2, 9.0];
        assert!(density(&list, 5.0) > density(&list, 1.0) && density(&list, 5.0) > density(&list, 9.0));
    }
}
