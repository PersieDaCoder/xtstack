use std::sync::OnceLock;

use rune::tok::Family;
use rune::color::{srgb_decode, srgb_encode};
use rune::{Anim, Color, Curve, Easing, TextStyle};
use rune_kit::diff::DiffLook;
use rune_kit::{
    BySize, ButtonMetrics, ControlSize, DialogMetrics, FieldMetrics, FocusRingMetrics, Kit, MenuMetrics, PaletteSeed,
    PopupRowMetrics, Radius, SegmentedLook, SegmentedMetrics, StateColors, TableStyle,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hex(pub u32);

impl Hex {
    pub fn color(self) -> Color {
        let part = |shift: u32| srgb_decode(((self.0 >> shift) & 0xFF) as f32 / 255.0);
        Color { r: part(16), g: part(8), b: part(0), a: 1.0 }
    }

    pub fn alpha(self, a: f32) -> Color {
        self.color().alpha(a)
    }
}

pub const NIGHT: Hex = Hex(0x030813);
pub const NIGHT_BAND: Hex = Hex(0x07101F);
pub const NAVY_INK: Hex = Hex(0x0B1A33);
pub const SNOW: Hex = Hex(0xFFFFFF);
pub const ICE: Hex = Hex(0xF3F5F9);
pub const MIST: Hex = Hex(0xA9B4CC);
pub const DIM_NIGHT: Hex = Hex(0x76839F);
pub const SLATE: Hex = Hex(0x4A5670);
pub const DIM_TEXT: Hex = Hex(0x6D7585);
pub const BRAND_NAVY: Hex = Hex(0x103060);
pub const AMBER: Hex = Hex(0xF8C000);
pub const AMBER_HI: Hex = Hex(0xFFD23D);
pub const GLACIER: Hex = Hex(0x2E6BF0);
pub const GLACIER_INK: Hex = Hex(0x2766EF);
pub const LIMB_MID: Hex = Hex(0x6F9AF5);
pub const LIMB_PALE: Hex = Hex(0xDBE6FD);
pub const ERROR: Hex = Hex(0xFF9A7A);
pub const EMBER: Hex = Hex(0xFF6B45);
pub const DEEP_RED: Hex = Hex(0xB42318);

pub const SANS: &str = "Host Grotesk Light";
pub const MONO: &str = "Martian Mono SemiExpanded";
pub const DISPLAY: &str = "Saira Thin";

pub static SAIRA_FONT: &[u8] = include_bytes!("../../../assets/fonts/saira-latin-wdth-normal.woff2");
pub static HOST_FONT: &[u8] = include_bytes!("../../../assets/fonts/host-grotesk-latin-wght-normal.woff2");
pub static MARTIAN_FONT: &[u8] = include_bytes!("../../../assets/fonts/martian-mono-latin-wdth-normal.woff2");
pub static FONTS: &[&[u8]] = &[HOST_FONT, MARTIAN_FONT, SAIRA_FONT];

const fn saira_w(size: f32, weight: f32, line: f32, tracking: f32) -> TextStyle {
    TextStyle::new(size, weight).family(Family::Named(DISPLAY)).lh(line).tracking(tracking).variations("'wdth' 125")
}

/// Initials on a square Brand Navy avatar. Saira at a size that fits 18–40px squares.
pub fn avatar_text(size: f32) -> TextStyle {
    saira_w(size, 760.0, size * 0.92, 0.0)
}

/// The current/attention marker when it sits on a Brand Navy field (the Home survey).
/// Amber at night; Limb Pale in daylight, where amber is never UI colour.
pub fn on_navy(dark: bool) -> Color {
    if dark { AMBER.color() } else { LIMB_PALE.color() }
}

const fn saira(size: f32, line: f32, tracking: f32) -> TextStyle {
    saira_w(size, 700.0, line, tracking)
}

const fn host(size: f32, weight: f32, line: f32) -> TextStyle {
    TextStyle::new(size, weight).family(Family::Named(SANS)).lh(line)
}

const fn martian(size: f32, weight: f32, line: f32, tracking: f32) -> TextStyle {
    TextStyle::new(size, weight).family(Family::Named(MONO)).lh(line).tracking(tracking).variations("'wdth' 100")
}

pub const VIEW_TITLE: TextStyle = saira(20.0, 24.0, -0.2);
/// Dialog titles and raised panel headings: Saira 125% uppercase.
pub const PANEL_TITLE: TextStyle = saira_w(14.0, 760.0, 20.0, 0.32);
/// The PR number in the review header: a large Saira route tag.
pub const PR_ROUTE: TextStyle = saira_w(30.0, 800.0, 36.0, -0.35);
pub const PR_ROUTE_NARROW: TextStyle = saira_w(24.0, 800.0, 30.0, -0.25);
/// The pull request title, mixed case at 125% width.
pub const PR_TITLE: TextStyle = saira_w(24.0, 760.0, 29.0, -0.2);
pub const PR_TITLE_NARROW: TextStyle = saira_w(20.0, 760.0, 24.0, -0.15);
/// Section headings inside the review screen: small Saira caps.
pub const SECTION_TITLE: TextStyle = saira_w(13.0, 700.0, 18.0, 0.45);
/// A work-item title or a loading/empty heading: mixed-case Saira.
pub const ITEM_TITLE: TextStyle = saira_w(22.0, 760.0, 28.0, -0.15);
/// The title of a screen: mixed-case Saira at 125% width.
pub const SCREEN_TITLE: TextStyle = saira_w(30.0, 780.0, 36.0, -0.3);
pub const SCREEN_TITLE_NARROW: TextStyle = saira_w(24.0, 780.0, 30.0, -0.2);
pub const BODY: TextStyle = host(13.0, 400.0, 20.0);
pub const BODY_LONG: TextStyle = host(14.0, 400.0, 22.0);
pub const BODY_SMALL: TextStyle = host(12.0, 400.0, 18.0);
pub const LABEL: TextStyle = martian(11.0, 500.0, 16.0, 0.44);
pub const BUTTON: TextStyle = martian(12.0, 500.0, 16.0, 0.36);
pub const DATA: TextStyle = martian(11.0, 400.0, 16.0, 0.0).features("'tnum' 1");
pub const MICRO: TextStyle = martian(10.0, 400.0, 14.0, 0.5);
pub const CODE: TextStyle = martian(11.0, 400.0, 20.0, 0.0);

pub const HEADING: TextStyle = host(15.0, 500.0, 22.0);
/// Survey figures take Saira's heavy display voice. Digits are tabular through the font's own figures.
pub const FIGURE_BIG: TextStyle = saira_w(88.0, 760.0, 92.0, -2.6);
pub const FIGURE: TextStyle = saira_w(60.0, 760.0, 64.0, -1.6);
pub const FIGURE_SMALL: TextStyle = saira_w(28.0, 760.0, 32.0, -0.4);

pub const HAIRLINE: f32 = 1.0;
pub const ROW_H: f32 = 44.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MissingFont {
    pub family: &'static str,
}

pub fn register_fonts() -> Result<(), MissingFont> {
    for (family, bytes) in [(SANS, HOST_FONT), (MONO, MARTIAN_FONT), (DISPLAY, SAIRA_FONT)] {
        let names = rune::text::add_static_font(bytes);
        if !names.iter().any(|n| n == family) {
            eprintln!("xtstack: font file for {family:?} registered {names:?}");
            return Err(MissingFont { family });
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug)]
pub struct Tone {
    pub dark: bool,
    pub canvas: Color,
    pub panel: Color,
    pub lift: Color,
    pub float: Color,
    pub chosen: Color,
    pub ink: Color,
    pub second: Color,
    pub third: Color,
    pub hairline: Color,
    pub marker: Color,
    pub danger: Color,
    pub active: Color,
    pub active_dot: Color,
    pub code: Color,
    pub fill: Color,
    pub on_fill: Color,
    pub outline: Color,
}

pub fn tone(dark: bool) -> Tone {
    if dark {
        Tone {
            dark,
            canvas: NIGHT.color(),
            panel: NIGHT_BAND.color(),
            lift: NAVY_INK.color(),
            float: NIGHT_BAND.color(),
            chosen: NAVY_INK.color(),
            ink: SNOW.color(),
            second: MIST.color(),
            third: DIM_NIGHT.color(),
            hairline: SNOW.alpha(0.12),
            marker: AMBER.color(),
            danger: ERROR.color(),
            active: LIMB_MID.color(),
            active_dot: GLACIER.color(),
            code: LIMB_MID.color(),
            fill: SNOW.color(),
            on_fill: NAVY_INK.color(),
            outline: SNOW.alpha(0.32),
        }
    } else {
        Tone {
            dark,
            canvas: SNOW.color(),
            panel: ICE.color(),
            lift: ICE.color(),
            float: SNOW.color(),
            chosen: SNOW.color(),
            ink: NAVY_INK.color(),
            second: SLATE.color(),
            third: SLATE.color(),
            hairline: NAVY_INK.alpha(0.12),
            marker: BRAND_NAVY.color(),
            danger: DEEP_RED.color(),
            active: GLACIER_INK.color(),
            active_dot: GLACIER.color(),
            code: BRAND_NAVY.color(),
            fill: BRAND_NAVY.color(),
            on_fill: SNOW.color(),
            outline: NAVY_INK.alpha(0.32),
        }
    }
}

pub fn kit(dark: bool) -> &'static Kit {
    static KITS: [OnceLock<Kit>; 2] = [const { OnceLock::new() }; 2];
    KITS[usize::from(dark)].get_or_init(|| build(dark))
}

fn build(dark: bool) -> Kit {
    let t = tone(dark);
    let mut k = Kit::from_palette(PaletteSeed { bg: t.canvas, fg: t.ink, accent: t.active });
    let state = |fg: Color| StateColors { bg: t.panel, fg, border: fg, icon: fg };
    let c = &mut k.c;
    c.page = t.canvas;
    c.bg_base = t.canvas;
    c.bg_deep = t.canvas;
    c.layer_01 = t.panel;
    c.layer_02 = t.lift;
    c.layer_03 = t.lift;
    c.layer_04 = t.lift;
    c.bg_contrast = t.fill;
    c.bg_accent = t.fill;
    c.text_base = t.ink;
    c.text_strong = t.ink;
    c.text_muted = t.second;
    c.text_weak = t.second;
    c.text_faint = t.third;
    c.text_contrast = t.on_fill;
    c.text_accent = t.active;
    c.std_text = t.ink;
    c.icon_base = t.ink;
    c.icon_muted = t.second;
    c.icon_faint = t.third;
    c.border_muted = t.hairline;
    c.border_base = t.hairline;
    c.border_weak = t.hairline;
    c.border_strong = t.outline;
    c.border_focus = t.marker;
    c.std_border = t.outline;
    c.hover = t.ink.alpha(if dark { 0.06 } else { 0.05 });
    c.pressed = t.ink.alpha(if dark { 0.10 } else { 0.08 });
    c.scrim = if dark { NIGHT.alpha(0.6) } else { NAVY_INK.alpha(0.4) };
    c.surface_float = t.float;
    c.surface_raised = t.panel;
    c.success = state(t.active);
    c.info = state(t.active);
    c.warning = state(t.ink);
    c.danger = state(t.danger);
    k.ty.ui = BODY;
    k.ty.ui_medium = TextStyle { weight: 500.0, ..BODY };
    k.ty.ui_compact = BODY;
    k.ty.small = BODY_SMALL;
    k.ty.small_medium = TextStyle { weight: 500.0, ..BODY_SMALL };
    k.ty.body = BODY_LONG;
    k.ty.body_medium = TextStyle { weight: 500.0, ..BODY_LONG };
    k.ty.text_small = BODY;
    k.ty.text_small_medium = LABEL;
    k.ty.text_xsmall = BODY_SMALL;
    k.ty.text_xsmall_medium = LABEL;
    k.ty.mono = DATA;
    k.radius = Radius { xs: 2.0, sm: 0.0, md: 0.0, lg: 0.0, xl: 0.0 };
    k.elevation.floating = Vec::new();
    k.elevation.overlay = Vec::new();
    k.elevation.button_neutral = Vec::new();
    k.elevation.button_contrast = Vec::new();
    k.elevation.elements = Vec::new();
    k.elevation.md = Vec::new();
    k.elevation = k.elevation.clone().with_input(Vec::new());
    let ui = Easing::cubic(0.445, 0.05, 0.55, 0.95);
    let swift = Anim::new(Curve::tween(0.16, ui));
    k.motion = k.motion.hover_motion(swift, swift).press_motion(swift, swift);
    let pill = |height: f32, padding_x: f32| ButtonMetrics { height, padding_x, radius: 999.0, icon: 14.0 };
    k.metrics.button = Some(BySize {
        mini: pill(20.0, 10.0),
        small: pill(24.0, 12.0),
        regular: pill(28.0, 14.0),
        large: pill(32.0, 18.0),
        extra_large: pill(36.0, 20.0),
    });
    k.metrics.focus_ring = Some(FocusRingMetrics { width: 2.0, offset: 3.0 });
    k.metrics.field = Some(FieldMetrics { height: 28.0, large_height: 32.0, padding_x: 0.0, radius: 0.0, focus_width: 0.0, focus_offset: 0.0 });
    k.metrics.segmented = Some(SegmentedMetrics { height: 28.0, padding_x: 14.0, radius: 999.0, inset: 0.0, gap: 0.0 });
    k.metrics.segmented_look = Some(SegmentedLook {
        track_fill: t.canvas,
        track_border_width: 1.0,
        track_border_color: t.outline,
        indicator_fill: t.fill,
        indicator_border_width: 0.0,
        active_ink: t.on_fill,
        inactive_ink: t.second,
        hover_fill: t.second,
        ..SegmentedLook::flat(&k)
    });
    k.metrics.dialog = Some(DialogMetrics {
        radius: 0.0,
        padding: 20.0,
        title: Some(PANEL_TITLE),
        fill: Some(t.float),
        border_width: 1.0,
        border_color: Some(t.outline),
        close_button_size: Some(ControlSize::Regular),
    });
    k.metrics.menu = Some(MenuMetrics { border_width: 1.0, border_color: Some(t.outline), fill: Some(t.float), ..MenuMetrics::kit(&k) });
    k.metrics.popup_row = Some(PopupRowMetrics { height: 28.0, radius: 0.0, selected_fill: Some(t.lift) });
    k
}

pub fn table_style(k: &Kit) -> TableStyle {
    let t = tone(k.dark);
    TableStyle {
        row_height: ROW_H,
        header_height: ROW_H,
        cell_pad: 8.0,
        font: BODY,
        mono: DATA,
        header_font: LABEL,
        text: t.ink,
        muted: t.second,
        header_text: t.second,
        rule: t.hairline,
        selected: t.lift,
        stripe: Color::TRANSPARENT,
    }
}

pub fn diff_grounds(dark: bool) -> [(&'static str, Color); 7] {
    let t = tone(dark);
    let mix = |hue: Color, share: f32| over(hue.alpha(share), t.canvas);
    let [add, cut] = if dark { [[0.16, 0.24, 0.38], [0.10, 0.15, 0.22]] } else { [[0.08, 0.14, 0.24], [0.07, 0.12, 0.20]] };
    [
        ("canvas", t.canvas),
        ("added line", mix(GLACIER.color(), add[0])),
        ("added gutter", mix(GLACIER.color(), add[1])),
        ("added word", mix(GLACIER.color(), add[2])),
        ("removed line", mix(t.danger, cut[0])),
        ("removed gutter", mix(t.danger, cut[1])),
        ("removed word", mix(t.danger, cut[2])),
    ]
}

pub fn diff_look(k: &Kit) -> DiffLook {
    let t = tone(k.dark);
    let ground = |i: usize| diff_grounds(k.dark)[i].1;
    DiffLook::from_kit(k)
        .bg(t.canvas)
        .text(t.ink)
        .muted(t.second)
        .faint(t.third)
        .border(t.hairline)
        .header(t.panel)
        .added(ground(1), ground(2), ground(3))
        .added_bar(GLACIER.color())
        .added_number(t.ink)
        .added_count(t.active)
        .removed(ground(4), ground(5), ground(6))
        .removed_bar(t.danger)
        .removed_number(t.ink)
        .removed_count(t.danger)
        .gap(t.panel)
        .accent(t.fill, t.on_fill)
        .code_font(CODE)
}

pub fn contrast(a: Color, b: Color) -> f32 {
    let (la, lb) = (a.luminance(), b.luminance());
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

pub fn over(top: Color, under: Color) -> Color {
    let m = |a: f32, b: f32| srgb_decode(srgb_encode(a) * top.a + srgb_encode(b) * (1.0 - top.a));
    Color { r: m(top.r, under.r), g: m(top.g, under.g), b: m(top.b, under.b), a: 1.0 }
}
