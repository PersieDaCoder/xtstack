use std::cell::Cell;
use std::collections::HashMap;
use std::sync::Mutex;

use rune::{Anim, Color, Curve, Easing};
use rune_kit::diff::DiffLook;
use rune_kit::syntax::{Syntax, SyntaxTheme};
use rune_kit::{
    ButtonMetrics, BySize, ControlSize, DialogMetrics, FieldMetrics, FocusRingMetrics, KeybindMetrics, Kit, MenuMetrics, PaletteSeed,
    PopupRowMetrics, Radius, SegmentedLook, SegmentedMetrics, StateColors, TableStyle, TextAreaMetrics,
};
use xtstack_core::storage::saved_settings::{FontPrefs, ThemeChoice};

use crate::theme_fonts::{Faces, MONO, SANS, faces};
use crate::theme_palettes::Tone;
use crate::type_styles::{
    body_long_medium_style, body_long_style, body_medium_style, body_small_medium_style, body_small_style, body_style, code_style,
    data_style, field_style, label_style, panel_title_style,
};

pub use crate::design_tokens::{Role, RoleTone, corner};
pub use crate::theme_fonts::{FONTS, font_options, register_fonts};
pub use crate::theme_palettes::{AMBER, AMBER_HI, BRAND_NAVY, contrast, over, tone_for};

pub(crate) fn sans_family(faces: Faces) -> &'static str {
    faces.text.unwrap_or(SANS)
}

pub(crate) fn mono_family(faces: Faces, weight: f32) -> &'static str {
    let picked = if weight >= 450.0 { faces.data_medium } else { faces.data };
    picked.unwrap_or(MONO)
}

/// Families for the `Family::Sans` and `Family::Mono` slots, so Rune Kit controls that use the
/// default slots follow the same fonts as the app's explicit typography tokens.
pub fn runtime_font_families(fonts: &FontPrefs) -> (&'static str, &'static str) {
    let faces = faces(fonts);
    (sans_family(faces), mono_family(faces, 400.0))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Active {
    pub theme: ThemeChoice,
    pub faces: Faces,
    pub dark: bool,
}

const DEFAULT_ACTIVE: Active =
    Active { theme: ThemeChoice::NightAscent, faces: Faces { text: None, data: None, data_medium: None }, dark: true };

thread_local! {
    static ACTIVE: Cell<Active> = const { Cell::new(DEFAULT_ACTIVE) };
}

pub fn active() -> Active {
    ACTIVE.with(Cell::get)
}

pub(crate) fn active_faces() -> Faces {
    active().faces
}

/// Build one view under a theme, mode and set of fonts; restores the previous appearance when
/// the view returns. All colour and type tokens read this thread-local during the build, so the
/// hundreds of existing components keep working without a palette argument in every signature.
pub fn with_appearance<R>(theme: ThemeChoice, dark: bool, faces: Faces, build: impl FnOnce() -> R) -> R {
    struct Restore(Active);
    impl Drop for Restore {
        fn drop(&mut self) {
            ACTIVE.with(|cell| cell.set(self.0));
        }
    }
    let previous = active();
    ACTIVE.with(|cell| cell.set(Active { theme, faces, dark }));
    let _restore = Restore(previous);
    build()
}

pub const ROW_H: f32 = 44.0;

/// The spacing scale. Every gap, margin and inset in the app comes from this ladder or from a
/// named component metric below; 1px is reserved for hairlines and split handles. DENSE (10) and
/// CARD (14) are the two half-steps used only for dense card interiors and compact triggers.
pub mod space {
    pub const XXS: f32 = 2.0;
    pub const XS: f32 = 4.0;
    pub const SM: f32 = 6.0;
    pub const MD: f32 = 8.0;
    pub const DENSE: f32 = 10.0;
    pub const LG: f32 = 12.0;
    pub const CARD: f32 = 14.0;
    pub const XL: f32 = 16.0;
    pub const XXL: f32 = 20.0;
    pub const XXXL: f32 = 24.0;
    pub const HUGE: f32 = 32.0;
}

/// Form and detail facts share one label column and row height.
pub const FACT_LABEL_W: f32 = 128.0;

pub const FACT_ROW_H: f32 = 34.0;
pub const FACT_GAP: f32 = 14.0;

/// The gap between page tabs. Each tab has its own padding.
pub const PAGE_TAB_GAP: f32 = 4.0;

pub fn tone(dark: bool) -> Tone {
    tone_for(active().theme, dark)
}

/// One Kit per theme, mode and set of fonts, built on first use and kept: the views borrow it for
/// the whole frame.
pub fn kit(dark: bool) -> &'static Kit {
    static KITS: Mutex<Option<HashMap<Active, &'static Kit>>> = Mutex::new(None);
    let look = Active { dark, ..active() };
    let known = |kits: &Option<HashMap<Active, &'static Kit>>| kits.as_ref().and_then(|kits| kits.get(&look).copied());
    if let Some(kit) = known(&KITS.lock().unwrap_or_else(|e| e.into_inner())) {
        return kit;
    }
    let kit = with_appearance(look.theme, dark, look.faces, || build(dark));
    let mut kits = KITS.lock().unwrap_or_else(|e| e.into_inner());
    kits.get_or_insert_default().entry(look).or_insert_with(|| Box::leak(Box::new(kit)))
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
    c.scrim = t.scrim;
    c.surface_float = t.float;
    c.surface_raised = t.panel;
    c.success = state(t.active);
    c.info = state(t.active);
    c.warning = state(t.ink);
    c.danger = state(t.danger);
    k.ty.ui = body_style();
    k.ty.ui_medium = body_medium_style();
    k.ty.ui_compact = field_style();
    k.ty.small = body_small_style();
    k.ty.small_medium = body_small_medium_style();
    k.ty.body = body_long_style();
    k.ty.body_medium = body_long_medium_style();
    k.ty.text_small = body_style();
    k.ty.text_small_medium = body_medium_style();
    k.ty.text_xsmall = body_small_style();
    k.ty.text_xsmall_medium = body_small_medium_style();
    k.ty.mono = data_style();
    k.radius = Radius { xs: corner::MARK, sm: corner::ROW, md: corner::WINDOW, lg: corner::CARD, xl: corner::CARD };
    k.elevation.button_neutral = Vec::new();
    k.elevation.button_contrast = Vec::new();
    k.elevation.elements = Vec::new();
    k.elevation.md = Vec::new();
    k.elevation = k.elevation.clone().with_input(Vec::new());
    let ui = Easing::cubic(0.445, 0.05, 0.55, 0.95);
    let swift = Anim::new(Curve::tween(0.16, ui));
    k.motion = k.motion.hover_motion(swift, swift).press_motion(swift, swift);
    let pill = |height: f32, padding_x: f32| ButtonMetrics { height, padding_x, radius: corner::PILL, icon: 14.0 };
    k.metrics.button = Some(BySize {
        mini: pill(20.0, 10.0),
        small: pill(24.0, 12.0),
        regular: pill(28.0, 14.0),
        large: pill(32.0, 18.0),
        extra_large: pill(36.0, 20.0),
    });
    k.metrics.focus_ring = Some(FocusRingMetrics { width: 2.0, offset: 3.0 });
    // The 18px cap is tall enough for the 12/16 label and still fits the key column and menu rows.
    k.metrics.keybind = Some(KeybindMetrics {
        height: 18.0,
        padding_x: 5.0,
        radius: corner::CHIP,
        border_width: 0.0,
        label: label_style(),
        fill: Some(t.lift),
        text_color: Some(t.ink),
        ..KeybindMetrics::kit(&k)
    });
    k.metrics.field = Some(FieldMetrics {
        height: 28.0,
        large_height: 32.0,
        padding_x: space::MD,
        radius: corner::ROW,
        focus_width: 0.0,
        focus_offset: 0.0,
    });
    // Rune's default multi-line field is 13/17.5, which is tighter than every prose token. Body
    // areas read and edit at the same 14/22 as rendered prose, inside the box of the field.
    k.metrics.text_area = Some(TextAreaMetrics { style: body_long_style(), padding: space::DENSE });
    k.metrics.segmented = Some(SegmentedMetrics { height: 30.0, padding_x: 14.0, radius: corner::ROW, inset: 2.0, gap: 0.0 });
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
        radius: corner::WINDOW,
        padding: 20.0,
        title: Some(panel_title_style()),
        fill: Some(t.float),
        border_width: 1.0,
        border_color: Some(t.outline),
        close_button_size: Some(ControlSize::Regular),
    });
    k.metrics.menu = Some(MenuMetrics { border_width: 1.0, border_color: Some(t.outline), fill: Some(t.float), ..MenuMetrics::kit(&k) });
    k.metrics.popup_row = Some(PopupRowMetrics { height: 28.0, radius: corner::ROW, selected_fill: Some(t.lift) });
    k
}

pub fn table_style(k: &Kit) -> TableStyle {
    let t = tone(k.dark);
    TableStyle {
        row_height: ROW_H,
        header_height: ROW_H,
        cell_pad: 8.0,
        font: body_style(),
        mono: data_style(),
        header_font: label_style(),
        text: t.ink,
        muted: t.second,
        header_text: t.second,
        rule: t.hairline,
        selected: t.lift,
        stripe: Color::TRANSPARENT,
    }
}

/// Diff grounds for the active theme. Added lines tint toward the theme's add accent and removed
/// lines toward its danger colour; light themes use lighter tint shares to keep text readable.
pub fn diff_grounds(dark: bool) -> [(&'static str, Color); 7] {
    diff_grounds_for(active().theme, dark)
}

pub fn diff_grounds_for(theme: ThemeChoice, dark: bool) -> [(&'static str, Color); 7] {
    let t = tone_for(theme, dark);
    let mix = |hue: Color, share: f32| over(hue.alpha(share), t.canvas);
    [
        ("canvas", t.canvas),
        ("added line", mix(t.added, t.diff_add[0])),
        ("added gutter", mix(t.added, t.diff_add[1])),
        ("added word", mix(t.added, t.diff_add[2])),
        ("removed line", mix(t.danger, t.diff_cut[0])),
        ("removed gutter", mix(t.danger, t.diff_cut[1])),
        ("removed word", mix(t.danger, t.diff_cut[2])),
    ]
}

/// The colours of code: a few words in colour, the rest in ink and grey.
pub fn syntax_theme(dark: bool) -> SyntaxTheme {
    let t = tone(dark);
    let quiet = t.second;
    SyntaxTheme::neutral(dark)
        .with(Syntax::Keyword, t.code)
        .with(Syntax::Function, t.ink)
        .with(Syntax::Type, t.ink)
        .with(Syntax::Property, t.ink)
        .with(Syntax::Variable, t.ink)
        .with(Syntax::String, quiet)
        .with(Syntax::Number, t.code)
        .with(Syntax::Comment, quiet)
        .with(Syntax::Punctuation, quiet)
        .with(Syntax::Operator, quiet)
        .with(Syntax::Attribute, quiet)
        .with(Syntax::Heading, t.ink)
        .with(Syntax::Link, t.code)
        .with(Syntax::Regex, quiet)
        .with(Syntax::Inserted, t.code)
        .with(Syntax::Deleted, t.ink)
}

/// The look of a diff.
pub fn diff_look(k: &Kit) -> DiffLook {
    let t = tone(k.dark);
    let ground = |i: usize| diff_grounds_for(active().theme, k.dark)[i].1;
    DiffLook::from_kit(k)
        .bg(t.canvas)
        .text(t.ink)
        .muted(t.second)
        .faint(t.third)
        .border(t.hairline)
        .header(t.panel)
        .added(ground(1), ground(2), ground(3))
        .added_bar(t.added)
        .added_number(t.ink)
        .added_count(t.active)
        .removed(ground(4), ground(5), ground(6))
        .removed_bar(t.danger)
        .removed_number(t.ink)
        .removed_count(t.danger)
        .gap(t.panel)
        .accent(t.fill, t.on_fill)
        .code_font(code_style())
}
