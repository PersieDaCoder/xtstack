//! Charts that put values in a pattern: pairs, places, dense points and words.

use std::collections::BTreeMap;

use rune::{El, TextStyle, row};
use rune_kit::Kit;

use crate::chart_plot::{At, Item, Plot, Point, Rect, around, fit, most, read, short, width};
use crate::controls::words;
use crate::design_tokens::corner;
use crate::graph_charts::{Link, Node};
use crate::point_charts::{cross, spot};
use crate::theme::{over, space};
use crate::type_styles::{
    body_long_medium_style, body_small_style, data_style, item_title_style, pr_title_style, screen_title_style, search_style,
};

const GAP: f32 = 2.0;
/// The line of the column names.
const FOOT: f32 = 22.0;

fn name_column(names: &[&str], size: [f32; 2]) -> f32 {
    most(names.iter().map(|name| width(name, body_small_style()))).min(size[0] * 0.35) + space::MD
}

/// How strongly each pair of values belongs together, from -1 to 1. Blue rises together, and orange
/// goes the other way.
pub fn correlations(k: &Kit, size: [f32; 2], name: &str, names: &[&str], values: &[&[f32]]) -> El {
    let mut p = Plot::new(k, size);
    let left = name_column(names, size);
    let n = names.len().max(1) as f32;
    let (wide, high) = ((size[0] - left) / n, (size[1] - FOOT) / n);
    let mut reads = Vec::new();
    for (i, one) in names.iter().enumerate() {
        let y = high * i as f32;
        p.text_in([left - space::MD, y + high / 2.0], At::End, one, left - space::MD, p.t.second);
        p.text_in([left + wide * (i as f32 + 0.5), size[1] - 9.0], At::Middle, one, wide - GAP, p.t.second);
        for (at, two) in names.iter().enumerate() {
            let v = values.get(i).and_then(|row| row.get(at)).copied().unwrap_or(0.0).clamp(-1.0, 1.0);
            let hue = p.hue(usize::from(v < 0.0)).solid;
            let ground = over(hue.alpha(0.06 + 0.86 * v.abs()), p.t.panel);
            let says = short(v);
            let inside = (width(&says, data_style()) + 4.0 <= wide && high >= 18.0)
                .then(|| row().w_full().h_full().items_center().justify_center().child(words(says.clone(), data_style(), p.on(ground))));
            p.cell([left + wide * at as f32, y, wide - GAP, high - GAP], ground, None, inside, format!("{one} and {two}: {says}"));
            if at > i {
                reads.push(format!("{one} and {two} {says}"));
            }
        }
    }
    p.done(name, &reads.join(", "))
}

/// A dot for each row and column. Its area is the value.
pub fn punch_card(k: &Kit, size: [f32; 2], name: &str, rows: &[&str], columns: &[&str], values: &[&[f32]]) -> El {
    let mut p = Plot::new(k, size);
    let left = name_column(rows, size);
    let (wide, high) = ((size[0] - left) / columns.len().max(1) as f32, (size[1] - FOOT) / rows.len().max(1) as f32);
    let top = most(values.iter().flat_map(|row| row.iter().copied())).max(f32::EPSILON);
    let far = wide.min(high) / 2.0 - 1.0;
    let mut reads = Vec::new();
    for (i, row_name) in rows.iter().enumerate() {
        let y = high * (i as f32 + 0.5);
        p.line([left, y], [size[0], y], 1.0, p.t.hairline);
        p.text_in([left - space::MD, y], At::End, row_name, left - space::MD, p.t.second);
        for (at, column) in columns.iter().enumerate() {
            let v = values.get(i).and_then(|row| row.get(at)).copied().unwrap_or(0.0).max(0.0);
            let x = left + wide * (at as f32 + 0.5);
            if v > 0.0 {
                p.disc([x, y], (far * (v / top).sqrt()).max(1.5), p.hue(0).solid);
            }
            p.hot([x - wide / 2.0, y - high / 2.0, wide, high], format!("{row_name}, {column}: {}", short(v)));
            reads.push(format!("{row_name} {column} {}", short(v)));
        }
    }
    for (at, column) in columns.iter().enumerate() {
        p.text_in([left + wide * (at as f32 + 0.5), size[1] - 9.0], At::Middle, column, wide, p.t.second);
    }
    p.done(name, &reads.join(", "))
}

/// A map with one equal tile for each place: short name, column, row and value. A small country is
/// as easy to read as a large one.
pub fn tile_map(k: &Kit, size: [f32; 2], name: &str, tiles: &[(&str, usize, usize, f32)]) -> El {
    let mut p = Plot::new(k, size);
    let columns = tiles.iter().map(|t| t.1 + 1).max().unwrap_or(1) as f32;
    let rows = tiles.iter().map(|t| t.2 + 1).max().unwrap_or(1) as f32;
    let step = (size[0] / columns).min((size[1] - FOOT) / rows);
    let left = (size[0] - step * columns) / 2.0;
    let top = most(tiles.iter().map(|t| t.3)).max(f32::EPSILON);
    for (place, column, line, v) in tiles {
        let ground = p.ramp(v / top);
        let text = words(fit(place, body_small_style(), step - GAP), body_small_style(), p.on(ground));
        let inside = row().w_full().h_full().items_center().justify_center().child(text);
        let rect: Rect = [left + step * *column as f32, step * *line as f32, step - GAP, step - GAP];
        p.cell(rect, ground, None, Some(inside), format!("{place}: {}", short(*v)));
    }
    // The key goes from the lowest to the highest colour.
    let (y, says) = (size[1] - 9.0, short(top));
    let mut x = size[0] - width(&says, data_style()) - 5.0 * 14.0 - space::XS;
    p.number([x - space::SM, y], At::End, "0", p.t.second);
    for part in [0.0, 0.25, 0.5, 0.75, 1.0] {
        p.block([x, y - 6.0, 12.0, 12.0], corner::MARK, p.ramp(part));
        x += 14.0;
    }
    p.number([size[0], y], At::End, &says, p.t.second);
    p.done(name, &read(tiles.iter().map(|t| (t.0, t.3))))
}

/// The links of a graph as a table: a full cell is a link. It stays clear with many links.
pub fn link_matrix(k: &Kit, size: [f32; 2], name: &str, nodes: &[Node], links: &[Link]) -> El {
    let mut p = Plot::new(k, size);
    let names: Vec<String> = nodes.iter().enumerate().map(|(i, node)| format!("{} {}", node.0, i + 1)).collect();
    let left = name_column(&names.iter().map(String::as_str).collect::<Vec<_>>(), size);
    let (n, head) = (nodes.len().max(1) as f32, 20.0);
    let step = ((size[0] - left) / n).min((size[1] - head) / n);
    let start = (size[0] - left - step * n) / 2.0 + left;
    for (i, label) in names.iter().enumerate() {
        let middle = step * (i as f32 + 0.5);
        p.text_in([start - space::MD, head + middle], At::End, label, left - space::MD, p.t.second);
        p.number([start + middle, 9.0], At::Middle, &(i + 1).to_string(), p.t.second);
        for at in 0..nodes.len() {
            let linked = links.iter().any(|(a, b)| (*a, *b) == (i, at) || (*a, *b) == (at, i));
            let color = match linked {
                true if nodes[i].1 == nodes[at].1 => p.hue(nodes[i].1).solid,
                true => p.t.second,
                false => p.t.ink.alpha(0.06),
            };
            let rect = [start + step * at as f32, head + step * i as f32, step - GAP, step - GAP];
            p.block(rect, corner::MARK, color);
            if linked {
                p.hot(rect, format!("{} and {}", nodes[i].0, nodes[at].0));
            }
        }
    }
    let name_of = |i: usize| nodes.get(i).map_or("", |node| node.0);
    let reads: Vec<String> = links.iter().map(|(a, b)| format!("{} to {}", name_of(*a), name_of(*b))).collect();
    p.done(name, &reads.join(", "))
}

/// The middle of the hexagon of radius `r` that holds the point, and its place in the pattern.
fn hexagon([x, y]: Point, r: f32) -> ((i32, i32), Point) {
    let (wide, high) = (r * 3f32.sqrt(), r * 1.5);
    let near = (y / high).round() as i32;
    let middle = |line: i32| {
        let shift = if line.rem_euclid(2) == 1 { 0.5 } else { 0.0 };
        let column = (x / wide - shift).round();
        ((column as i32, line), [(column + shift) * wide, line as f32 * high])
    };
    let far = |at: &((i32, i32), Point)| (at.1[0] - x).hypot(at.1[1] - y);
    let first = middle(near);
    [near - 1, near + 1].into_iter().map(middle).fold(first, |best, next| if far(&next) < far(&best) { next } else { best })
}

/// How many points are in each part of the field. Use it when a scatter plot has too many dots.
pub fn hexagons(k: &Kit, size: [f32; 2], name: &str, axes: [&str; 2], points: &[Point]) -> El {
    let mut p = Plot::new(k, size);
    let (field, scale) = cross(&mut p, 0.0, axes, points);
    let r = (size[0] / 36.0).clamp(7.0, 16.0);
    let mut found: BTreeMap<(i32, i32), (Point, usize)> = BTreeMap::new();
    for at in points.iter().filter(|at| at[0].is_finite() && at[1].is_finite()) {
        let (key, middle) = hexagon(spot(&field, &scale, *at), r);
        found.entry(key).or_insert((middle, 0)).1 += 1;
    }
    let top = found.values().map(|cell| cell.1).max().unwrap_or(0);
    for (middle, count) in found.values() {
        let shape = (0..6).map(|i| around(*middle, r - 0.75, i as f32 / 6.0)).collect();
        p.fill(shape, p.ramp(0.12 + 0.88 * *count as f32 / top.max(1) as f32));
        p.hot([middle[0] - r * 0.7, middle[1] - r * 0.7, r * 1.4, r * 1.4], format!("{count} points"));
    }
    p.done(name, &format!("{} against {}. {} points, at most {top} in one cell", axes[1], axes[0], points.len()))
}

/// The places of boxes around the middle of the room, in their order. A box that has no place left
/// gets none.
fn scattered(boxes: &[[f32; 2]], size: [f32; 2]) -> Vec<Option<Rect>> {
    let mut out: Vec<Option<Rect>> = Vec::new();
    for [w, h] in boxes {
        let place = (0..2400).find_map(|i| {
            let (turn, far) = (i as f32 * 0.31, 0.16 * i as f32);
            let (x, y) = (size[0] / 2.0 + 1.5 * far * turn.cos() - w / 2.0, size[1] / 2.0 + far * turn.sin() - h / 2.0);
            let inside = x >= 0.0 && y >= 0.0 && x + w <= size[0] && y + h <= size[1];
            let free = || out.iter().flatten().all(|[a, b, c, d]| x + w <= *a || a + c <= x || y + h <= *b || b + d <= y);
            (inside && free()).then_some([x, y, *w, *h])
        });
        out.push(place);
    }
    out
}

/// Words that are larger when their value is higher.
pub fn word_cloud(k: &Kit, size: [f32; 2], name: &str, items: &[Item]) -> El {
    let mut p = Plot::new(k, size);
    let mut list = items.to_vec();
    list.sort_by(|a, b| b.1.total_cmp(&a.1));
    let top = most(list.iter().map(|i| i.1)).max(f32::EPSILON);
    let font = |v: f32| -> TextStyle {
        match v / top {
            part if part > 0.7 => screen_title_style(),
            part if part > 0.55 => pr_title_style(),
            part if part > 0.35 => item_title_style(),
            part if part > 0.2 => search_style(),
            _ => body_long_medium_style(),
        }
    };
    let boxes: Vec<[f32; 2]> = list.iter().map(|(word, v)| [width(word, font(*v)) + space::MD, font(*v).line_height * 0.86]).collect();
    for (i, ((word, v), place)) in list.iter().zip(scattered(&boxes, size)).enumerate() {
        if let Some([x, y, w, h]) = place {
            p.put([x + w / 2.0, y + h / 2.0], At::Middle, word, font(*v), p.hue(i).label);
            p.hot([x, y, w, h], format!("{word}: {}", short(*v)));
        }
    }
    p.done(name, &read(list))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_is_in_the_hexagon_that_is_nearest() {
        let r = 10.0;
        for at in [[0.0, 0.0], [3.0, 14.0], [44.0, 21.0], [91.5, 60.2], [17.0, 7.4]] {
            let (key, middle) = hexagon(at, r);
            assert!((middle[0] - at[0]).hypot(middle[1] - at[1]) <= r + 0.01, "{at:?} is outside {middle:?}");
            assert_eq!(hexagon(middle, r).0, key, "the middle is in its own hexagon");
        }
    }

    #[test]
    fn the_words_of_a_cloud_never_overlap() {
        let boxes = [[120.0, 36.0], [90.0, 28.0], [80.0, 28.0], [60.0, 20.0], [60.0, 20.0], [50.0, 18.0], [900.0, 20.0]];
        let places = scattered(&boxes, [344.0, 232.0]);
        assert_eq!(places.iter().filter(|place| place.is_none()).count(), 1, "only the box that is too wide has no place");
        let found: Vec<Rect> = places.into_iter().flatten().collect();
        for (i, a) in found.iter().enumerate() {
            for b in &found[i + 1..] {
                assert!(a[0] + a[2] <= b[0] || b[0] + b[2] <= a[0] || a[1] + a[3] <= b[1] || b[1] + b[3] <= a[1]);
            }
        }
    }
}
