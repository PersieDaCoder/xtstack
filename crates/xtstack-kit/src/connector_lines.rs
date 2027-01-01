//! The lines of the board: curves, rounded elbows, dashes and arrowheads. Every function takes
//! points of the canvas and adds to one `Shape`, so all connectors are one paint pass.

use rune::{Color, Shape};

type Point = [f32; 2];

const WIDTH: f32 = 1.5;
const HEAD: f32 = 6.0;
const DASH: (f32, f32) = (5.0, 4.0);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum End {
    Plain,
    Arrow,
}

fn mix(a: Point, b: Point, t: f32) -> Point {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

fn gap(a: Point, b: Point) -> f32 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

/// A cubic curve that leaves `a` and reaches `b` horizontally.
pub fn curve(a: Point, b: Point) -> Vec<Point> {
    let reach = (b[0] - a[0]) * 0.5;
    let (c, d) = ([a[0] + reach, a[1]], [b[0] - reach, b[1]]);
    (0..=24)
        .map(|i| {
            let t = i as f32 / 24.0;
            let (p, q, r) = (mix(a, c, t), mix(c, d, t), mix(d, b, t));
            mix(mix(p, q, t), mix(q, r, t), t)
        })
        .collect()
}

/// A line through `corners` with round elbows.
pub fn elbow(corners: &[Point], radius: f32) -> Vec<Point> {
    let mut out: Vec<Point> = corners.first().copied().into_iter().collect();
    for three in corners.windows(3) {
        let [a, b, c] = [three[0], three[1], three[2]];
        let (before, after) = (gap(a, b), gap(b, c));
        if before <= f32::EPSILON || after <= f32::EPSILON {
            continue;
        }
        let r = radius.min(before / 2.0).min(after / 2.0);
        let (from, to) = (mix(b, a, r / before), mix(b, c, r / after));
        out.extend((0..=8).map(|i| {
            let t = i as f32 / 8.0;
            mix(mix(from, b, t), mix(b, to, t), t)
        }));
    }
    out.extend(corners.last().filter(|_| corners.len() > 1));
    out
}

/// The two ends of an arrowhead at the tip, 35 degrees to each side of the last direction.
fn barbs(line: &[Point]) -> Option<[Point; 2]> {
    let tip = *line.last()?;
    let back = *line.iter().rev().find(|p| gap(**p, tip) > 0.5)?;
    let angle = (tip[1] - back[1]).atan2(tip[0] - back[0]);
    let side = |turn: f32| [tip[0] - HEAD * (angle + turn).cos(), tip[1] - HEAD * (angle + turn).sin()];
    Some([side(0.61), side(-0.61)])
}

fn head(shape: Shape, line: &[Point], color: Color) -> Shape {
    match (barbs(line), line.last()) {
        (Some([a, b]), Some(tip)) => shape.stroke(vec![a, *tip, b], WIDTH, color),
        _ => shape,
    }
}

pub fn solid(shape: Shape, line: Vec<Point>, end: End, color: Color) -> Shape {
    let shape = if end == End::Arrow { head(shape, &line, color) } else { shape };
    shape.stroke(line, WIDTH, color)
}

/// A dashed line with an arrowhead: the way back in a loop.
pub fn dashed(shape: Shape, line: &[Point], color: Color) -> Shape {
    head(dashes(shape, line, WIDTH, color), line, color)
}

/// The dashes of a line, without an arrowhead.
pub(crate) fn dashes(mut shape: Shape, line: &[Point], width: f32, color: Color) -> Shape {
    let (on, off) = DASH;
    let mut at = 0.0;
    let mut dash: Vec<Point> = Vec::new();
    for pair in line.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let length = gap(a, b);
        let mut done = 0.0;
        while done < length {
            let phase = at % (on + off);
            let drawn = phase < on;
            let step = (if drawn { on - phase } else { on + off - phase }).max(0.01).min(length - done);
            if drawn {
                if dash.is_empty() {
                    dash.push(mix(a, b, done / length));
                }
                dash.push(mix(a, b, (done + step) / length));
            }
            done += step;
            at += step;
            if drawn && phase + step >= on - 0.01 {
                shape = shape.stroke(std::mem::take(&mut dash), width, color);
            }
        }
    }
    if dash.len() > 1 {
        shape = shape.stroke(dash, width, color);
    }
    shape
}

pub fn left(r: [f32; 4]) -> Point {
    [r[0], r[1] + r[3] / 2.0]
}

pub fn right(r: [f32; 4]) -> Point {
    [r[0] + r[2], r[1] + r[3] / 2.0]
}

pub fn top(r: [f32; 4]) -> Point {
    [r[0] + r[2] / 2.0, r[1]]
}

pub fn foot(r: [f32; 4]) -> Point {
    [r[0] + r[2] / 2.0, r[1] + r[3]]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_curve_starts_and_ends_horizontally_on_its_anchors() {
        let line = curve([10.0, 20.0], [110.0, 80.0]);
        assert_eq!((line[0], line[line.len() - 1]), ([10.0, 20.0], [110.0, 80.0]));
        let slope = |a: Point, b: Point| ((b[1] - a[1]) / (b[0] - a[0])).abs();
        assert!(slope(line[0], line[1]) < 0.15 && slope(line[line.len() - 2], line[line.len() - 1]) < 0.15);
    }

    #[test]
    fn an_elbow_keeps_its_ends_and_never_cuts_past_half_a_side() {
        let line = elbow(&[[0.0, 0.0], [10.0, 0.0], [10.0, 40.0]], 12.0);
        assert_eq!((line[0], line[line.len() - 1]), ([0.0, 0.0], [10.0, 40.0]));
        assert!(line.iter().all(|p| (0.0..=10.0).contains(&p[0]) && (0.0..=40.0).contains(&p[1])));
        assert_eq!(line[1], [5.0, 0.0], "the radius is limited to half of the short side");
    }

    #[test]
    fn an_arrowhead_points_along_the_last_part_of_the_line() {
        let [a, b] = barbs(&[[0.0, 0.0], [0.0, 50.0]]).unwrap();
        assert!((a[1] - b[1]).abs() < 0.001 && a[1] < 50.0, "both barbs sit behind a tip that points down");
        assert!((a[0] + b[0]).abs() < 0.001, "the barbs mirror each other");
        assert!(barbs(&[[1.0, 1.0]]).is_none());
    }
}
