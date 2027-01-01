//! What every chart shares: the surface it draws on, its axes, its legend and its colours. A chart
//! has a fixed size in points. It draws its marks as one shape and its words as text on top, and
//! assistive technology reads it as one picture whose name has all the values.

use rune::text::measure;
use rune::{Color, El, LineCap, Shape, TextStyle, el};
use rune_kit::Kit;

use crate::connector_lines::dashes;
use crate::controls::words;
use crate::design_tokens::{Role, RoleTone, corner};
use crate::theme::{active, contrast, over, space, tone};
use crate::theme_palettes::{Hex, SNOW, Tone};
use crate::type_styles::{body_small_style, data_style};
use xtstack_core::storage::saved_settings::ThemeChoice;

pub type Point = [f32; 2];
/// Left, top, width and height.
pub type Rect = [f32; 4];
/// A name and its value.
pub type Item<'a> = (&'a str, f32);
/// A name and its values.
pub type Series<'a> = (&'a str, &'a [f32]);

/// The order of the hues. Neighbours differ in lightness too, and red comes last because the app
/// uses it for errors.
const HUES: [Role; 8] = [Role::Blue, Role::Orange, Role::Teal, Role::Pink, Role::Purple, Role::Green, Role::Brown, Role::Red];

const LINE_H: f32 = 18.0;
/// The room of the names below the horizontal axis.
const FOOT: f32 = 22.0;

/// Which part of a text sits on its point.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum At {
    Start,
    Middle,
    End,
}

pub(crate) fn width(text: &str, font: TextStyle) -> f32 {
    measure(text, &[], font, None).0.ceil() + 1.0
}

/// The text, cut with an ellipsis when it is wider than the room.
pub(crate) fn fit(text: &str, font: TextStyle, room: f32) -> String {
    if width(text, font) <= room {
        return text.to_owned();
    }
    let mut kept = text.to_owned();
    while kept.pop().is_some() {
        let short = format!("{}\u{2026}", kept.trim_end());
        if !kept.is_empty() && width(&short, font) <= room {
            return short;
        }
    }
    String::new()
}

/// A value as short text: 1.2M, 12k, 48, 3.5.
pub(crate) fn short(v: f32) -> String {
    let (value, unit) = match v.abs() {
        size if size >= 1_000_000.0 => (v / 1_000_000.0, "M"),
        size if size >= 10_000.0 => (v / 1_000.0, "k"),
        _ => (v, ""),
    };
    let places = if value.abs() < 1.0 { 2 } else { 1 };
    let text = format!("{value:.places$}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    format!("{}{unit}", if matches!(text, "-0" | "") { "0" } else { text })
}

/// The values as words, for the name of the picture.
pub(crate) fn read<'a>(items: impl IntoIterator<Item = Item<'a>>) -> String {
    items.into_iter().map(|(name, value)| format!("{name} {}", short(value))).collect::<Vec<_>>().join(", ")
}

/// The largest finite value, and zero when there is none.
pub(crate) fn most(values: impl IntoIterator<Item = f32>) -> f32 {
    values.into_iter().filter(|v| v.is_finite()).fold(0.0, f32::max)
}

pub(crate) fn sum(values: impl IntoIterator<Item = f32>) -> f32 {
    values.into_iter().filter(|v| v.is_finite()).sum()
}

/// A value axis with round ends and round steps.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Scale {
    pub lo: f32,
    pub hi: f32,
    pub ticks: Vec<f32>,
}

impl Scale {
    /// The scale of the values. Bars and areas need `zero`: their length is the value.
    pub fn new(values: impl IntoIterator<Item = f32>, zero: bool) -> Scale {
        Scale::steps(values, zero, 4)
    }

    /// A scale with about this many steps.
    pub fn steps(values: impl IntoIterator<Item = f32>, zero: bool, count: usize) -> Scale {
        let start = if zero { (0.0, 0.0) } else { (f32::INFINITY, f32::NEG_INFINITY) };
        let (lo, hi) = values.into_iter().filter(|v| v.is_finite()).fold(start, |(lo, hi), v| (lo.min(v), hi.max(v)));
        let (lo, hi) = if lo > hi { (0.0, 1.0) } else { (lo, hi) };
        let hi = if (hi - lo).abs() < f32::EPSILON { lo + 1.0 } else { hi };
        let raw = (hi - lo) / count.max(1) as f32;
        let power = 10f32.powf(raw.log10().floor());
        let step = power * [1.0, 2.0, 5.0, 10.0].into_iter().find(|s| raw / power <= *s + 1e-4).unwrap_or(10.0);
        let (first, last) = ((lo / step + 1e-4).floor(), (hi / step - 1e-4).ceil());
        let ticks = (0..=(last - first) as usize).map(|i| (first + i as f32) * step).collect();
        Scale { lo: first * step, hi: last * step, ticks }
    }

    /// The place of a value: 0 at the low end and 1 at the high end.
    pub fn part(&self, v: f32) -> f32 {
        ((v - self.lo) / (self.hi - self.lo)).clamp(0.0, 1.0)
    }
}

/// The field inside the axes.
pub(crate) struct Field {
    pub area: Rect,
    pub scale: Scale,
}

impl Field {
    pub fn y(&self, v: f32) -> f32 {
        self.area[1] + (1.0 - self.scale.part(v)) * self.area[3]
    }

    /// The middle of band `i` of `n`.
    pub fn x(&self, i: usize, n: usize) -> f32 {
        self.area[0] + (i as f32 + 0.5) * self.band(n)
    }

    pub fn band(&self, n: usize) -> f32 {
        self.area[2] / n.max(1) as f32
    }

    pub fn foot(&self) -> f32 {
        self.area[1] + self.area[3]
    }
}

pub(crate) struct Plot {
    pub size: [f32; 2],
    pub t: Tone,
    theme: ThemeChoice,
    dark: bool,
    shape: Shape,
    top: Vec<El>,
}

impl Plot {
    pub fn new(k: &Kit, size: [f32; 2]) -> Plot {
        Plot { size, t: tone(k.dark), theme: active().theme, dark: k.dark, shape: Shape::new(), top: Vec::new() }
    }

    pub fn hue(&self, i: usize) -> RoleTone {
        HUES[i % HUES.len()].tone(self.theme, self.dark)
    }

    /// One hue from pale to full, for a value between 0 and 1.
    pub fn ramp(&self, part: f32) -> Color {
        over(self.hue(0).solid.alpha(0.08 + 0.88 * part.clamp(0.0, 1.0)), self.t.panel)
    }

    /// Black or white, which reads better on this ground.
    pub fn on(&self, ground: Color) -> Color {
        let (black, white) = (Hex(0x000000).color(), SNOW.color());
        if contrast(black, ground) >= contrast(white, ground) { black } else { white }
    }

    pub fn draw(&mut self, add: impl FnOnce(Shape) -> Shape) {
        self.shape = add(std::mem::take(&mut self.shape));
    }

    pub fn line(&mut self, a: Point, b: Point, width: f32, color: Color) {
        self.draw(|shape| shape.line(a, b, width, LineCap::Butt, color));
    }

    pub fn path(&mut self, points: Vec<Point>, width: f32, color: Color) {
        if points.len() > 1 {
            self.draw(|shape| shape.stroke(points, width, color));
        }
    }

    pub fn dashed(&mut self, points: &[Point], width: f32, color: Color) {
        self.draw(|shape| dashes(shape, points, width, color));
    }

    pub fn fill(&mut self, points: Vec<Point>, color: Color) {
        if points.len() > 2 {
            self.draw(|shape| shape.fill(points, color));
        }
    }

    /// A filled area with a thin edge in the colour of the ground, so that two areas never touch.
    pub fn slice(&mut self, points: Vec<Point>, color: Color) {
        let edge = self.t.panel;
        if points.len() > 2 {
            self.draw(|shape| shape.fill(points.clone(), color).stroke_with(points, true, 1.5, LineCap::Round, edge));
        }
    }

    pub fn block(&mut self, rect: Rect, radius: f32, color: Color) {
        let [x, y, w, h] = rect;
        if w > 0.0 && h > 0.0 {
            self.draw(|shape| shape.rounded_rect([x, y, w, h], radius.min(w / 2.0).min(h / 2.0), color));
        }
    }

    pub fn disc(&mut self, at: Point, r: f32, color: Color) {
        self.block([at[0] - r, at[1] - r, 2.0 * r, 2.0 * r], r, color);
    }

    /// A dot with an edge in the colour of the ground, so that it shows on a line or on a dot.
    pub fn mark(&mut self, at: Point, r: f32, color: Color) {
        self.disc(at, r + 1.5, self.t.panel);
        self.disc(at, r, color);
    }

    /// A bar from the base to a value. Only the end at the value is round.
    pub fn bar(&mut self, x: f32, wide: f32, base: f32, end: f32, color: Color) {
        let r = corner::MARK.min(wide / 2.0).min((base - end).abs());
        let (y, radii) = if end <= base { (end, [r, r, 0.0, 0.0]) } else { (base, [0.0, 0.0, r, r]) };
        self.draw(|shape| shape.rounded_rect_corners([x, y, wide, (base - end).abs()], radii, color));
    }

    /// A bar that lies down, from `x` to the right.
    pub fn lying(&mut self, rect: Rect, color: Color) {
        let r = corner::MARK.min(rect[3] / 2.0).min(rect[2]);
        self.draw(|shape| shape.rounded_rect_corners(rect, [0.0, r, r, 0.0], color));
    }

    /// A word in any text style. `at` is the middle of its line.
    pub fn put(&mut self, at: Point, side: At, text: &str, font: TextStyle, color: Color) {
        if text.is_empty() {
            return;
        }
        let wide = width(text, font);
        let x = match side {
            At::Start => at[0],
            At::Middle => at[0] - wide / 2.0,
            At::End => at[0] - wide,
        };
        let x = x.min(self.size[0] - wide).max(0.0);
        let high = font.line_height;
        self.top.push(words(text.to_owned(), font, color).absolute(x, at[1] - high / 2.0).w(wide).a11y_hidden());
    }

    /// A word. `at` is the middle of its line.
    pub fn text(&mut self, at: Point, side: At, text: &str, color: Color) {
        self.put(at, side, text, body_small_style(), color);
    }

    /// A word that is cut when it is wider than the room.
    pub fn text_in(&mut self, at: Point, side: At, text: &str, room: f32, color: Color) {
        self.put(at, side, &fit(text, body_small_style(), room), body_small_style(), color);
    }

    /// A word in the middle of a mark. It brings the colour of the mark as its own ground, so that a
    /// contrast check sees what is behind the word.
    pub fn on_mark(&mut self, at: Point, text: &str, font: TextStyle, ground: Color) {
        let (wide, high, ink) = (width(text, font), font.line_height, self.on(ground));
        let word = words(text.to_owned(), font, ink).fill(ground);
        self.top.push(word.absolute(at[0] - wide / 2.0, at[1] - high / 2.0).w(wide).a11y_hidden());
    }

    /// A value, in the font of the numbers.
    pub fn number(&mut self, at: Point, side: At, text: &str, color: Color) {
        self.put(at, side, text, data_style(), color);
    }

    /// An area that says its value while the pointer rests on it.
    pub fn hot(&mut self, [x, y, w, h]: Rect, says: String) {
        let hover = self.t.ink.alpha(0.06);
        self.top.push(el().absolute(x, y).size(w.max(1.0), h.max(1.0)).radius(corner::MARK).hover_fill(hover).help(says).a11y_hidden());
    }

    /// A box with a word in its corner or in its middle.
    pub fn cell(&mut self, rect: Rect, ground: Color, edge: Option<Color>, child: Option<El>, says: String) {
        let [x, y, w, h] = rect;
        let mut out = el().absolute(x, y).size(w, h).radius(corner::MARK).clip_rounded(corner::MARK).fill(ground).help(says).a11y_hidden();
        if let Some(edge) = edge {
            out = out.border(1.0, edge);
        }
        self.top.push(out.children(child));
    }

    pub fn add(&mut self, child: El) {
        self.top.push(child);
    }

    /// The names of the series, in rows. Returns the height that they take.
    pub fn legend<'a>(&mut self, names: impl IntoIterator<Item = (&'a str, Color)>) -> f32 {
        let (mut x, mut y) = (0.0, 0.0);
        for (name, color) in names {
            let wide = 14.0 + width(name, body_small_style());
            if x > 0.0 && x + wide > self.size[0] {
                (x, y) = (0.0, y + LINE_H);
            }
            self.block([x, y + 4.0, 10.0, 10.0], corner::MARK, color);
            self.text([x + 14.0, y + LINE_H / 2.0], At::Start, name, self.t.second);
            x += wide + space::LG;
        }
        y + LINE_H + space::SM
    }

    /// The names of the parts below each other, each with its value, beside a round chart.
    pub fn key_column(&mut self, x: f32, items: &[Item], says: impl Fn(f32) -> String) {
        let step = (self.size[1] / items.len().max(1) as f32).min(24.0);
        let start = (self.size[1] - step * items.len() as f32) / 2.0;
        for (i, (name, value)) in items.iter().enumerate() {
            let y = start + step * (i as f32 + 0.5);
            let says = says(*value);
            let room = self.size[0] - x - 16.0 - width(&says, data_style()) - space::SM;
            self.block([x, y - 5.0, 10.0, 10.0], corner::MARK, self.hue(i).solid);
            self.text_in([x + 16.0, y], At::Start, name, room, self.t.ink);
            self.number([self.size[0], y], At::End, &says, self.t.second);
        }
    }

    /// The value axis with its lines. `top` is the height of the legend.
    pub fn field(&mut self, top: f32, scale: Scale) -> Field {
        let [w, h] = self.size;
        let gutter = most(scale.ticks.iter().map(|v| width(&short(*v), data_style()))) + space::MD;
        let area = [gutter, top + space::MD, w - gutter, h - top - space::MD - FOOT];
        let field = Field { area, scale };
        for v in field.scale.ticks.clone() {
            let y = field.y(v);
            let ink = if v == 0.0 { self.t.outline } else { self.t.hairline };
            self.line([gutter, y], [w, y], 1.0, ink);
            self.number([gutter - space::MD, y], At::End, &short(v), self.t.second);
        }
        field
    }

    /// The names of the bands below the field. A name that is a little too wide is cut. When the
    /// bands are narrow, only every second or third name shows.
    pub fn bands(&mut self, field: &Field, names: &[&str]) {
        let widest = most(names.iter().map(|name| width(name, body_small_style()))) + space::XS;
        let band = field.band(names.len());
        let stride = if band >= 40.0 { 1 } else { (widest / band).ceil().max(1.0) as usize };
        let room = band * stride as f32 - space::XXS;
        for (i, name) in names.iter().enumerate().step_by(stride) {
            self.text_in([field.x(i, names.len()), field.foot() + 13.0], At::Middle, name, room, self.t.second);
        }
    }

    /// The finished picture. `reads` has the values for assistive technology.
    pub fn done(self, name: &str, reads: &str) -> El {
        let [w, h] = self.size;
        el().size(w, h)
            .role("img")
            .label(format!("{name}. {reads}"))
            .child(el().absolute(0.0, 0.0).size(w, h).a11y_hidden().shape(self.shape))
            .children(self.top)
    }
}

/// A point on a circle. `turn` goes from 0 at the top, clockwise, to 1.
pub(crate) fn around(c: Point, r: f32, turn: f32) -> Point {
    let angle = (turn - 0.25) * std::f32::consts::TAU;
    [c[0] + r * angle.cos(), c[1] + r * angle.sin()]
}

/// The points of an arc, a few for each part of the turn.
pub(crate) fn arc(c: Point, r: f32, from: f32, to: f32) -> Vec<Point> {
    let steps = ((to - from).abs() * 96.0).ceil().max(1.0) as usize;
    (0..=steps).map(|i| around(c, r, from + (to - from) * i as f32 / steps as f32)).collect()
}

/// A slice of a ring, or of a full circle when the inner radius is 0.
pub(crate) fn sector(c: Point, inner: f32, outer: f32, from: f32, to: f32) -> Vec<Point> {
    // A closed ring has no start and no end, so it keeps a gap too small to see.
    let to = to.min(from + 0.9999);
    let mut points = arc(c, outer, from, to);
    if inner <= 0.0 {
        points.push(c);
    } else {
        points.extend(arc(c, inner, to, from));
    }
    points
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scale_has_round_ends_around_the_values() {
        let scale = Scale::new([3.0, 47.0], true);
        assert_eq!((scale.lo, scale.hi), (0.0, 60.0));
        assert_eq!(scale.ticks, [0.0, 20.0, 40.0, 60.0]);
        let near = Scale::new([101.0, 109.0], false);
        assert!(near.lo > 90.0 && near.lo <= 101.0 && near.hi >= 109.0, "{near:?}");
        let under = Scale::new([-12.0, 30.0], true);
        assert!(under.lo <= -12.0 && under.ticks.contains(&0.0), "{under:?}");
    }

    #[test]
    fn a_scale_without_values_still_has_a_length() {
        for scale in [Scale::new([], true), Scale::new([], false), Scale::new([5.0, 5.0], false), Scale::new([f32::NAN], true)] {
            assert!(scale.hi > scale.lo && scale.ticks.len() > 1, "{scale:?}");
            assert!(scale.part(scale.hi) == 1.0 && scale.part(scale.lo) == 0.0);
        }
    }

    #[test]
    fn values_are_short() {
        assert_eq!([0.0, 48.0, 3.5, 0.25, 12_400.0, 1_250_000.0, -3.0].map(short), ["0", "48", "3.5", "0.25", "12.4k", "1.2M", "-3"]);
    }

    #[test]
    fn a_slice_starts_at_the_top_and_goes_clockwise() {
        let close = |a: Point, b: Point| (a[0] - b[0]).abs() < 0.01 && (a[1] - b[1]).abs() < 0.01;
        assert!(close(around([0.0, 0.0], 10.0, 0.0), [0.0, -10.0]));
        assert!(close(around([0.0, 0.0], 10.0, 0.25), [10.0, 0.0]));
        assert_eq!(sector([0.0, 0.0], 0.0, 10.0, 0.0, 0.25).last(), Some(&[0.0, 0.0]));
    }
}
