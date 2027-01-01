//! Charts made of cells: a value for each pair, for each day, or for each part of a whole.

use rune::{El, row};
use rune_kit::Kit;

use crate::chart_plot::{At, Item, Plot, Rect, fit, most, read, short, sum, width};
use crate::controls::words;
use crate::design_tokens::corner;
use crate::theme::space;
use crate::type_styles::{body_small_style, data_style};

/// The space between two cells.
const GAP: f32 = 2.0;

/// A value for each row and column. A deeper colour is a higher value.
pub fn heatmap(k: &Kit, size: [f32; 2], name: &str, rows: &[&str], columns: &[&str], values: &[&[f32]]) -> El {
    let mut p = Plot::new(k, size);
    let left = most(rows.iter().map(|name| width(name, body_small_style()))).min(size[0] * 0.35) + space::MD;
    let (wide, high) = ((size[0] - left) / columns.len().max(1) as f32, (size[1] - 22.0) / rows.len().max(1) as f32);
    let top = most(values.iter().flat_map(|row| row.iter().copied())).max(f32::EPSILON);
    let mut reads = Vec::new();
    for (i, row_name) in rows.iter().enumerate() {
        let y = high * i as f32;
        p.text_in([left - space::MD, y + high / 2.0], At::End, row_name, left - space::MD, p.t.second);
        for (at, column) in columns.iter().enumerate() {
            let v = values.get(i).and_then(|row| row.get(at)).copied().unwrap_or(0.0);
            let ground = p.ramp(v / top);
            let says = short(v);
            let inside = width(&says, data_style()) + 4.0 <= wide && high >= 18.0;
            let child = inside
                .then(|| row().w_full().h_full().items_center().justify_center().child(words(says.clone(), data_style(), p.on(ground))));
            let rect = [left + wide * at as f32, y, wide - GAP, high - GAP];
            p.cell(rect, ground, None, child, format!("{row_name}, {column}: {says}"));
            reads.push(format!("{row_name} {column} {says}"));
        }
    }
    for (at, column) in columns.iter().enumerate() {
        p.text_in([left + wide * (at as f32 + 0.5), size[1] - 9.0], At::Middle, column, wide, p.t.second);
    }
    p.done(name, &reads.join(", "))
}

/// One cell for each day: a column is a week from Monday to Sunday. `months` names the week where
/// each month starts.
pub fn calendar(k: &Kit, size: [f32; 2], name: &str, days: &[f32], months: &[(usize, &str)]) -> El {
    let mut p = Plot::new(k, size);
    let (left, top, foot) = (34.0, 20.0, 26.0);
    let weeks = days.len().div_ceil(7).max(1);
    let step = ((size[0] - left) / weeks as f32).min((size[1] - top - foot) / 7.0);
    // The grid sits in the middle when the chart is higher than the seven days.
    let start = top + ((size[1] - top - foot - step * 7.0) / 2.0).max(0.0);
    let most = most(days.iter().copied()).max(f32::EPSILON);
    for (week, month) in months {
        p.text([left + step * *week as f32, start - 10.0], At::Start, month, p.t.second);
    }
    for (day, short) in [(0, "Mon"), (2, "Wed"), (4, "Fri")] {
        p.text([0.0, start + step * (day as f32 + 0.5)], At::Start, short, p.t.second);
    }
    for (i, v) in days.iter().enumerate() {
        let (x, y) = (left + step * (i / 7) as f32, start + step * (i % 7) as f32);
        let color = if *v > 0.0 { p.ramp(0.15 + 0.85 * v / most) } else { p.t.ink.alpha(0.06) };
        p.block([x, y, step - GAP, step - GAP], corner::MARK.min(step / 5.0), color);
        p.hot([x, y, step - GAP, step - GAP], format!("Week {}, day {}: {}", i / 7 + 1, i % 7 + 1, short(*v)));
    }
    let y = start + step * 7.0 + 14.0;
    let mut x = size[0] - 5.0 * 14.0 - width("More", body_small_style()) - space::SM;
    p.text([x - space::SM, y], At::End, "Less", p.t.second);
    for part in [0.0, 0.25, 0.5, 0.75, 1.0] {
        let color = if part == 0.0 { p.t.ink.alpha(0.06) } else { p.ramp(0.15 + 0.85 * part) };
        p.block([x, y - 6.0, 12.0, 12.0], corner::MARK.min(3.0), color);
        x += 14.0;
    }
    p.text([x + space::XS, y], At::Start, "More", p.t.second);
    p.done(name, &format!("{} in {} days, at most {} in one day", short(sum(days.iter().copied())), days.len(), short(most)))
}

/// Cuts a box into parts whose areas are the values, each as near to a square as it can be. The
/// values must go from high to low.
fn squares(values: &[f32], room: Rect) -> Vec<Rect> {
    let total = sum(values.iter().copied()).max(f32::EPSILON);
    let unit = room[2] * room[3] / total;
    let mut out = Vec::new();
    let mut rest = room;
    let mut at = 0;
    while at < values.len() {
        let side = rest[2].min(rest[3]).max(f32::EPSILON);
        let worst = |list: &[f32]| {
            let area = sum(list.iter().copied()) * unit;
            let long = area / side;
            list.iter().map(|v| v * unit / long).map(|other| (long / other).max(other / long)).fold(0.0, f32::max)
        };
        let mut end = at + 1;
        while end < values.len() && worst(&values[at..=end]) <= worst(&values[at..end]) {
            end += 1;
        }
        let long = sum(values[at..end].iter().copied()) * unit / side;
        let mut done = 0.0;
        for v in &values[at..end] {
            let other = v * unit / long.max(f32::EPSILON);
            out.push(if rest[2] >= rest[3] { [rest[0], rest[1] + done, long, other] } else { [rest[0] + done, rest[1], other, long] });
            done += other;
        }
        rest = if rest[2] >= rest[3] {
            [rest[0] + long, rest[1], rest[2] - long, rest[3]]
        } else {
            [rest[0], rest[1] + long, rest[2], rest[3] - long]
        };
        at = end;
    }
    out
}

/// Boxes whose areas are the values.
pub fn treemap(k: &Kit, size: [f32; 2], name: &str, items: &[Item]) -> El {
    let mut p = Plot::new(k, size);
    let mut list: Vec<Item> = items.iter().copied().filter(|i| i.1 > 0.0).collect();
    list.sort_by(|a, b| b.1.total_cmp(&a.1));
    let boxes = squares(&list.iter().map(|i| i.1).collect::<Vec<_>>(), [0.0, 0.0, size[0], size[1]]);
    for (i, ((label, v), [x, y, w, h])) in list.iter().zip(boxes).enumerate() {
        let hue = p.hue(i);
        let (wide, high) = (w - GAP, h - GAP);
        let says = short(*v);
        let mut text = rune::col().w_full().h_full().px(space::MD).py(space::SM);
        if high >= 30.0 {
            text = text.child(words(fit(label, body_small_style(), wide - 2.0 * space::MD), body_small_style(), hue.label));
        }
        if high >= 48.0 && width(&says, data_style()) + 2.0 * space::MD <= wide {
            text = text.child(words(says.clone(), data_style(), hue.label));
        }
        p.cell([x, y, wide.max(1.0), high.max(1.0)], hue.tint, Some(hue.stroke), Some(text), format!("{label}: {says}"));
    }
    p.done(name, &read(list))
}

/// One hundred cells: each one is 1% of the whole.
pub fn waffle(k: &Kit, size: [f32; 2], name: &str, items: &[Item]) -> El {
    let mut p = Plot::new(k, size);
    let total = sum(items.iter().map(|i| i.1)).max(f32::EPSILON);
    let side = size[1].min(size[0] * 0.56);
    let (step, top) = (side / 10.0, (size[1] - side) / 2.0);
    let mut ends = Vec::new();
    let mut done = 0.0;
    for (_, v) in items {
        done += v / total * 100.0;
        ends.push(done.round() as usize);
    }
    for cell in 0..100 {
        let (x, y) = (step * (cell % 10) as f32, top + step * (cell / 10) as f32);
        let color = ends.iter().position(|end| cell < *end).map_or(p.t.hairline, |i| p.hue(i).solid);
        p.block([x, y, step - GAP, step - GAP], corner::MARK.min(step / 4.0), color);
    }
    p.key_column(side + space::XXL, items, |v| format!("{}%", (v / total * 100.0).round()));
    p.done(name, &read(items.iter().copied()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_boxes_of_a_treemap_fill_the_room_and_keep_the_shares() {
        let values = [6.0, 6.0, 4.0, 3.0, 2.0, 2.0, 1.0];
        let boxes = squares(&values, [0.0, 0.0, 600.0, 400.0]);
        assert_eq!(boxes.len(), values.len());
        for (v, [x, y, w, h]) in values.iter().zip(&boxes) {
            assert!((w * h - v * 10_000.0).abs() < 1.0, "{v}: {w} by {h}");
            assert!(*x >= -0.01 && *y >= -0.01 && x + w <= 600.1 && y + h <= 400.1);
            assert!((w / h).max(h / w) < 4.0, "{w} by {h} is too thin");
        }
    }
}
