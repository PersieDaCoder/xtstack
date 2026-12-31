use std::cell::Cell;
use std::collections::{BTreeSet, HashMap};
use std::sync::{Mutex, OnceLock};

use rune::color::{srgb_decode, srgb_encode};
use rune::tok::Family;
use rune::{Anim, Color, Curve, Easing, TextStyle};
use rune_kit::diff::DiffLook;
use rune_kit::{
    ButtonMetrics, BySize, ControlSize, DialogMetrics, FieldMetrics, FocusRingMetrics,
    KeybindMetrics, Kit, MenuMetrics, PaletteSeed, PopupRowMetrics, Radius, SegmentedLook,
    SegmentedMetrics, StateColors, TableStyle, TextAreaMetrics,
};
use xtstack_core::store::{FontPrefs, ThemeChoice};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hex(pub u32);

impl Hex {
    pub fn color(self) -> Color {
        let part = |shift: u32| srgb_decode(((self.0 >> shift) & 0xFF) as f32 / 255.0);
        Color {
            r: part(16),
            g: part(8),
            b: part(0),
            a: 1.0,
        }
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

pub static SAIRA_FONT: &[u8] =
    include_bytes!("../../../assets/fonts/saira-latin-wdth-normal.woff2");
pub static HOST_FONT: &[u8] =
    include_bytes!("../../../assets/fonts/host-grotesk-latin-wght-normal.woff2");
pub static MARTIAN_FONT: &[u8] =
    include_bytes!("../../../assets/fonts/martian-mono-latin-wdth-normal.woff2");
pub static INTER_FONT: &[u8] =
    include_bytes!("../../../assets/fonts/inter-latin-wght-normal.woff2");
pub static JETBRAINS_FONT: &[u8] =
    include_bytes!("../../../assets/fonts/jetbrains-mono-latin-wght-normal.woff2");
pub static PLEX_SANS_FONT: &[u8] =
    include_bytes!("../../../assets/fonts/ibm-plex-sans-latin-wght-normal.woff2");
pub static PLEX_MONO_400_FONT: &[u8] =
    include_bytes!("../../../assets/fonts/ibm-plex-mono-latin-400-normal.woff2");
pub static PLEX_MONO_500_FONT: &[u8] =
    include_bytes!("../../../assets/fonts/ibm-plex-mono-latin-500-normal.woff2");
pub static FONTS: &[&[u8]] = &[
    HOST_FONT,
    MARTIAN_FONT,
    SAIRA_FONT,
    INTER_FONT,
    JETBRAINS_FONT,
    PLEX_SANS_FONT,
    PLEX_MONO_400_FONT,
    PLEX_MONO_500_FONT,
];

const SANS_FALLBACK: &str =
    "system-ui, -apple-system, 'Segoe UI', Roboto, Helvetica, Arial, sans-serif";
const MONO_FALLBACK: &str = "ui-monospace, SFMono-Regular, Menlo, Consolas, monospace";

/// Faces that ship with XTStack and can be picked like an installed family. The flag is true for
/// monospaced faces.
const INCLUDED: [(&str, bool); 4] = [
    ("IBM Plex Mono", true),
    ("IBM Plex Sans", false),
    ("Inter", false),
    ("JetBrains Mono", true),
];

/// One family the font pickers offer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FontOption {
    pub name: &'static str,
    pub mono: bool,
    /// Ships with XTStack and is not installed on this computer.
    pub included: bool,
}

/// Every font family installed on this computer plus the faces that ship with XTStack, by name.
/// The first call asks the operating system; the list then stays for the life of the process.
pub fn font_options() -> &'static [FontOption] {
    static OPTIONS: OnceLock<Vec<FontOption>> = OnceLock::new();
    OPTIONS.get_or_init(|| {
        let mut all: Vec<FontOption> = rune::text::installed_families()
            .iter()
            .map(|family| FontOption {
                name: family.name(),
                mono: family.monospace(),
                included: false,
            })
            .collect();
        for (name, mono) in INCLUDED {
            if !all.iter().any(|o| o.name.eq_ignore_ascii_case(name)) {
                all.push(FontOption {
                    name,
                    mono,
                    included: true,
                });
            }
        }
        all.sort_by_cached_key(|o| o.name.to_lowercase());
        all
    })
}

/// Whether a picked family can be drawn now.
pub fn font_present(name: &str) -> bool {
    name == FontPrefs::SYSTEM_TEXT
        || name == FontPrefs::SYSTEM_DATA
        || font_options()
            .iter()
            .any(|o| o.name.eq_ignore_ascii_case(name))
}

fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Text styles need a `'static` family. Each list is built once; the number of lists is bounded
/// by the fonts on the computer.
fn keep(list: String) -> &'static str {
    static KEPT: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(known) = kept.get(list.as_str()) {
        return known;
    }
    let list: &'static str = Box::leak(list.into_boxed_str());
    kept.insert(list);
    list
}

/// The picked families as ready-to-use family lists; `None` is the XTStack default face.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Faces {
    text: Option<&'static str>,
    data: Option<&'static str>,
    data_medium: Option<&'static str>,
}

/// Each list ends with the default face, so a family that was uninstalled leaves readable text.
pub fn faces(fonts: &FontPrefs) -> Faces {
    let text = fonts.text.as_deref().map(|name| match name {
        FontPrefs::SYSTEM_TEXT => SANS_FALLBACK,
        _ => keep(format!("{}, \"{SANS}\"", quoted(name))),
    });
    let data = fonts.data.as_deref().map(|name| match name {
        FontPrefs::SYSTEM_DATA => MONO_FALLBACK,
        _ => keep(format!("{}, \"{MONO}\"", quoted(name))),
    });
    // The included IBM Plex Mono has its medium weight under a second family name.
    let data_medium = match fonts.data.as_deref() {
        Some("IBM Plex Mono") => {
            Some("\"IBM Plex Mono Medium\", \"IBM Plex Mono\", \"Martian Mono SemiExpanded\"")
        }
        _ => data,
    };
    Faces {
        text,
        data,
        data_medium,
    }
}

/// Saira is the display face of the default look; a picked text family also sets the titles, so
/// the whole interface changes together.
fn display_family(faces: Faces) -> &'static str {
    faces.text.unwrap_or(DISPLAY)
}

fn sans_family(faces: Faces) -> &'static str {
    faces.text.unwrap_or(SANS)
}

fn mono_family(faces: Faces, weight: f32) -> &'static str {
    let picked = if weight >= 450.0 {
        faces.data_medium
    } else {
        faces.data
    };
    picked.unwrap_or(MONO)
}

/// Families for the `Family::Sans` and `Family::Mono` slots, so Rune Kit controls that use the
/// default slots follow the same fonts as the app's explicit typography tokens.
pub fn runtime_font_families(fonts: &FontPrefs) -> (&'static str, &'static str) {
    let faces = faces(fonts);
    (sans_family(faces), mono_family(faces, 400.0))
}

/// A short sample of a family in its own face, for the font pickers.
pub fn font_sample_style(name: &'static str) -> TextStyle {
    // Rune reads a name with a comma as a list, so only such a name needs quotes.
    let family = if name.contains(',') {
        keep(quoted(name))
    } else {
        name
    };
    body_long_style().family(Family::Named(family))
}

pub fn register_fonts() -> Result<(), MissingFont> {
    let families: [(&'static str, &'static [u8]); 8] = [
        (SANS, HOST_FONT),
        (MONO, MARTIAN_FONT),
        (DISPLAY, SAIRA_FONT),
        ("Inter", INTER_FONT),
        ("JetBrains Mono", JETBRAINS_FONT),
        ("IBM Plex Sans", PLEX_SANS_FONT),
        ("IBM Plex Mono", PLEX_MONO_400_FONT),
        ("IBM Plex Mono Medium", PLEX_MONO_500_FONT),
    ];
    for (family, bytes) in families {
        let names = rune::text::add_static_font(bytes);
        if !names.iter().any(|n| n == family) {
            // IBM Plex Mono Medium is registered as a separate family name by its face; a font
            // whose names differ is still usable through the family list above.
            if !names.iter().any(|n| n.contains("IBM Plex Mono")) {
                eprintln!("xtstack: font file for {family:?} registered {names:?}");
                return Err(MissingFont { family });
            }
        }
    }
    Ok(())
}

fn display_style(faces: Faces, size: f32, weight: f32, line: f32, tracking: f32) -> TextStyle {
    let style = TextStyle::new(size, weight)
        .family(Family::Named(display_family(faces)))
        .lh(line)
        .tracking(tracking);
    match faces.text {
        None => style.variations("'wdth' 125"),
        Some(_) => style,
    }
}

fn sans_style(faces: Faces, size: f32, weight: f32, line: f32) -> TextStyle {
    TextStyle::new(size, weight)
        .family(Family::Named(sans_family(faces)))
        .lh(line)
}

fn mono_style(
    faces: Faces,
    size: f32,
    weight: f32,
    line: f32,
    tracking: f32,
    features: &'static str,
) -> TextStyle {
    let style = TextStyle::new(size, weight)
        .family(Family::Named(mono_family(faces, weight)))
        .lh(line)
        .tracking(tracking);
    let style = match faces.data {
        None => style.variations("'wdth' 100"),
        Some(_) => style,
    };
    match features {
        "" => style,
        _ => style.features(features),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Active {
    theme: ThemeChoice,
    faces: Faces,
    dark: bool,
}

const DEFAULT_ACTIVE: Active = Active {
    theme: ThemeChoice::NightAscent,
    faces: Faces {
        text: None,
        data: None,
        data_medium: None,
    },
    dark: true,
};

thread_local! {
    static ACTIVE: Cell<Active> = const { Cell::new(DEFAULT_ACTIVE) };
}

fn active() -> Active {
    ACTIVE.with(Cell::get)
}

fn active_faces() -> Faces {
    active().faces
}

/// Build one view under a theme, mode and set of fonts; restores the previous appearance when
/// the view returns. All colour and type tokens read this thread-local during the build, so the
/// hundreds of existing components keep working without a palette argument in every signature.
pub fn with_appearance<R>(
    theme: ThemeChoice,
    dark: bool,
    faces: Faces,
    build: impl FnOnce() -> R,
) -> R {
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

/// Initials on a square avatar. One small, fixed step per avatar size so a 22px, 24px and 28px
/// square never produce three near-identical fractional font sizes.
pub fn avatar_text(square: f32) -> TextStyle {
    let (size, line) = match square {
        s if s <= 20.0 => (8.0, 10.0),
        s if s <= 24.0 => (9.0, 11.0),
        s if s <= 28.0 => (10.0, 12.0),
        _ => (13.0, 15.0),
    };
    display_style(active_faces(), size, 760.0, line, 0.0)
}

/// The current/attention marker when it sits on the Home hero band.
pub fn on_navy(dark: bool) -> Color {
    tone(dark).on_hero_marker
}

/// Dialog titles and raised panel headings: display face at 125% width, uppercase.
pub fn panel_title_style() -> TextStyle {
    display_style(active_faces(), 14.0, 760.0, 20.0, 0.32)
}

/// The PR number in the review header: a large route tag.
pub fn pr_route_style() -> TextStyle {
    display_style(active_faces(), 30.0, 800.0, 36.0, -0.35)
}

pub fn pr_route_narrow_style() -> TextStyle {
    display_style(active_faces(), 24.0, 800.0, 30.0, -0.25)
}

/// The pull request title, mixed case at 125% width.
pub fn pr_title_style() -> TextStyle {
    display_style(active_faces(), 24.0, 760.0, 30.0, -0.2)
}

pub fn pr_title_narrow_style() -> TextStyle {
    display_style(active_faces(), 20.0, 760.0, 26.0, -0.15)
}

/// Section headings inside screens: small uppercase display caps.
pub fn section_title_style() -> TextStyle {
    display_style(active_faces(), 13.0, 700.0, 18.0, 0.45)
}

/// A work-item title or a loading/empty heading: mixed-case display face.
pub fn item_title_style() -> TextStyle {
    display_style(active_faces(), 22.0, 760.0, 28.0, -0.15)
}

/// The title of a screen: mixed-case display face at 125% width.
pub fn screen_title_style() -> TextStyle {
    display_style(active_faces(), 30.0, 780.0, 36.0, -0.3)
}

pub fn screen_title_narrow_style() -> TextStyle {
    display_style(active_faces(), 24.0, 780.0, 30.0, -0.2)
}

pub fn body_style() -> TextStyle {
    sans_style(active_faces(), 13.0, 400.0, 20.0)
}

/// Standard UI text with emphasis: list-row titles, quiet actions and inline values.
pub fn body_medium_style() -> TextStyle {
    sans_style(active_faces(), 13.0, 500.0, 20.0)
}

/// The strong step of the same role, reserved for unread or freshly changed rows and names.
pub fn body_semibold_style() -> TextStyle {
    sans_style(active_faces(), 13.0, 600.0, 20.0)
}

pub fn body_long_style() -> TextStyle {
    sans_style(active_faces(), 14.0, 400.0, 22.0)
}

/// Long-form text with emphasis, such as a PR title or a name in a reading block.
pub fn body_long_medium_style() -> TextStyle {
    sans_style(active_faces(), 14.0, 500.0, 22.0)
}

pub fn body_small_style() -> TextStyle {
    sans_style(active_faces(), 12.0, 400.0, 18.0)
}

pub fn body_small_medium_style() -> TextStyle {
    sans_style(active_faces(), 12.0, 500.0, 18.0)
}

/// Single-line fields keep a 30px geometry: 13/18 leading plus the kit's 12px vertical padding.
pub fn field_style() -> TextStyle {
    sans_style(active_faces(), 13.0, 400.0, 18.0)
}

pub fn label_style() -> TextStyle {
    mono_style(active_faces(), 11.0, 500.0, 16.0, 0.44, "")
}

pub fn button_style() -> TextStyle {
    mono_style(active_faces(), 12.0, 500.0, 16.0, 0.36, "")
}

pub fn data_style() -> TextStyle {
    mono_style(active_faces(), 11.0, 400.0, 16.0, 0.0, "'tnum' 1")
}

pub fn code_style() -> TextStyle {
    mono_style(active_faces(), 11.0, 400.0, 20.0, 0.0, "")
}

/// The command-palette query field is the one intentional display-sized input.
pub fn search_style() -> TextStyle {
    sans_style(active_faces(), 16.0, 400.0, 24.0)
}

pub fn heading_style() -> TextStyle {
    sans_style(active_faces(), 15.0, 500.0, 22.0)
}

/// Survey figures take the display face's heavy voice. Digits are tabular through the font's own figures.
pub fn figure_big_style() -> TextStyle {
    display_style(active_faces(), 88.0, 760.0, 92.0, -2.6)
}

pub fn figure_style() -> TextStyle {
    display_style(active_faces(), 60.0, 760.0, 64.0, -1.6)
}

pub fn figure_small_style() -> TextStyle {
    display_style(active_faces(), 28.0, 760.0, 32.0, -0.4)
}

pub const HAIRLINE: f32 = 1.0;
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
/// Underline page tabs keep the existing 22px optical gap.
pub const PAGE_TAB_GAP: f32 = 22.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MissingFont {
    pub family: &'static str,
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
    pub fill_hover: Color,
    pub fill_pressed: Color,
    pub outline: Color,
    /// The Home hero band and its readable foreground colours.
    pub hero: Color,
    pub on_hero: Color,
    pub on_hero_muted: Color,
    pub on_hero_marker: Color,
    pub on_hero_danger: Color,
    /// Square initials avatar fill and its initials colour.
    pub avatar: Color,
    pub on_avatar: Color,
    /// Diff accents: bar colour and the tint shares for line, gutter and word grounds.
    pub added: Color,
    pub diff_add: [f32; 3],
    pub diff_cut: [f32; 3],
    pub scrim: Color,
}

fn night_ascent(dark: bool) -> Tone {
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
            fill_hover: LIMB_PALE.color(),
            fill_pressed: MIST.color(),
            outline: SNOW.alpha(0.32),
            hero: BRAND_NAVY.color(),
            on_hero: SNOW.color(),
            on_hero_muted: LIMB_PALE.color(),
            on_hero_marker: AMBER.color(),
            on_hero_danger: ERROR.color(),
            avatar: BRAND_NAVY.color(),
            on_avatar: SNOW.color(),
            added: GLACIER.color(),
            diff_add: [0.16, 0.24, 0.38],
            diff_cut: [0.10, 0.15, 0.22],
            scrim: NIGHT.alpha(0.6),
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
            fill_hover: BRAND_NAVY.color(),
            fill_pressed: NAVY_INK.color(),
            outline: NAVY_INK.alpha(0.32),
            hero: BRAND_NAVY.color(),
            on_hero: SNOW.color(),
            on_hero_muted: LIMB_PALE.color(),
            on_hero_marker: LIMB_PALE.color(),
            on_hero_danger: ERROR.color(),
            avatar: BRAND_NAVY.color(),
            on_avatar: SNOW.color(),
            added: GLACIER.color(),
            diff_add: [0.08, 0.14, 0.24],
            diff_cut: [0.07, 0.12, 0.20],
            scrim: NAVY_INK.alpha(0.4),
        }
    }
}

fn gruvbox(dark: bool) -> Tone {
    if dark {
        Tone {
            dark,
            canvas: Hex(0x282828).color(),
            panel: Hex(0x1D2021).color(),
            lift: Hex(0x3C3836).color(),
            float: Hex(0x1D2021).color(),
            chosen: Hex(0x3C3836).color(),
            ink: Hex(0xEBDBB2).color(),
            second: Hex(0xD5C4A1).color(),
            third: Hex(0xBDAE93).color(),
            hairline: Hex(0xEBDBB2).alpha(0.13),
            marker: Hex(0xFABD2F).color(),
            danger: Hex(0xFF7A66).color(),
            active: Hex(0x94C9B5).color(),
            active_dot: Hex(0x83A598).color(),
            code: Hex(0x8EC07C).color(),
            fill: Hex(0xEBDBB2).color(),
            on_fill: Hex(0x282828).color(),
            fill_hover: Hex(0xFBF1C7).color(),
            fill_pressed: Hex(0xD5C4A1).color(),
            outline: Hex(0xEBDBB2).alpha(0.32),
            hero: Hex(0x3C3836).color(),
            on_hero: Hex(0xFBF1C7).color(),
            on_hero_muted: Hex(0xD5C4A1).color(),
            on_hero_marker: Hex(0xFABD2F).color(),
            on_hero_danger: Hex(0xFF9A7A).color(),
            avatar: Hex(0x504945).color(),
            on_avatar: Hex(0xFBF1C7).color(),
            added: Hex(0x458588).color(),
            diff_add: [0.14, 0.22, 0.35],
            diff_cut: [0.10, 0.15, 0.22],
            scrim: Hex(0x1D2021).alpha(0.65),
        }
    } else {
        Tone {
            dark,
            canvas: Hex(0xFBF1C7).color(),
            panel: Hex(0xF2E5BC).color(),
            lift: Hex(0xEBDBB2).color(),
            float: Hex(0xFFFBEA).color(),
            chosen: Hex(0xEBDBB2).color(),
            ink: Hex(0x3C3836).color(),
            second: Hex(0x504945).color(),
            third: Hex(0x665C54).color(),
            hairline: Hex(0x3C3836).alpha(0.16),
            marker: Hex(0x9F3300).color(),
            danger: Hex(0x9D0006).color(),
            active: Hex(0x076678).color(),
            active_dot: Hex(0x076678).color(),
            code: Hex(0x076678).color(),
            fill: Hex(0x3C3836).color(),
            on_fill: Hex(0xFBF1C7).color(),
            fill_hover: Hex(0x504945).color(),
            fill_pressed: Hex(0x282828).color(),
            outline: Hex(0x3C3836).alpha(0.35),
            hero: Hex(0x3C3836).color(),
            on_hero: Hex(0xFBF1C7).color(),
            on_hero_muted: Hex(0xD5C4A1).color(),
            on_hero_marker: Hex(0xFABD2F).color(),
            on_hero_danger: Hex(0xFF9A7A).color(),
            avatar: Hex(0x504945).color(),
            on_avatar: Hex(0xFBF1C7).color(),
            added: Hex(0x458588).color(),
            diff_add: [0.07, 0.12, 0.21],
            diff_cut: [0.04, 0.07, 0.12],
            scrim: Hex(0x3C3836).alpha(0.45),
        }
    }
}

fn kanagawa(dark: bool) -> Tone {
    if dark {
        Tone {
            dark,
            canvas: Hex(0x1F1F28).color(),
            panel: Hex(0x16161D).color(),
            lift: Hex(0x2A2A37).color(),
            float: Hex(0x16161D).color(),
            chosen: Hex(0x2A2A37).color(),
            ink: Hex(0xDCD7BA).color(),
            second: Hex(0xC8C093).color(),
            third: Hex(0x9A9782).color(),
            hairline: Hex(0xDCD7BA).alpha(0.13),
            marker: Hex(0x7E9CD8).color(),
            danger: Hex(0xFF6F7A).color(),
            active: Hex(0x7E9CD8).color(),
            active_dot: Hex(0x7FB4CA).color(),
            code: Hex(0x7FB4CA).color(),
            fill: Hex(0xDCD7BA).color(),
            on_fill: Hex(0x1F1F28).color(),
            fill_hover: Hex(0xC8C093).color(),
            fill_pressed: Hex(0xA6A38A).color(),
            outline: Hex(0xDCD7BA).alpha(0.32),
            hero: Hex(0x223249).color(),
            on_hero: Hex(0xDCD7BA).color(),
            on_hero_muted: Hex(0xC8C093).color(),
            on_hero_marker: Hex(0xE6C384).color(),
            on_hero_danger: Hex(0xFF9A7A).color(),
            avatar: Hex(0x2D4F67).color(),
            on_avatar: Hex(0xDCD7BA).color(),
            added: Hex(0x7E9CD8).color(),
            diff_add: [0.10, 0.16, 0.25],
            diff_cut: [0.10, 0.15, 0.22],
            scrim: Hex(0x16161D).alpha(0.68),
        }
    } else {
        Tone {
            dark,
            canvas: Hex(0xF2ECBC).color(),
            panel: Hex(0xE7DBA0).color(),
            lift: Hex(0xE7DBA0).color(),
            float: Hex(0xF7F2D0).color(),
            chosen: Hex(0xE7DBA0).color(),
            // A hair darker than lotusInk1 (#545464) so ink stays AA on the blue status tint.
            ink: Hex(0x4F4E5F).color(),
            second: Hex(0x5C5A4C).color(),
            third: Hex(0x626055).color(),
            hairline: Hex(0x545464).alpha(0.16),
            marker: Hex(0x3F5B8E).color(),
            danger: Hex(0xA92C3F).color(),
            active: Hex(0x3F5B8E).color(),
            active_dot: Hex(0x3F5B8E).color(),
            code: Hex(0x3F5B8E).color(),
            fill: Hex(0x4F4E5F).color(),
            on_fill: Hex(0xF2ECBC).color(),
            fill_hover: Hex(0x43436C).color(),
            fill_pressed: Hex(0x2E2E3F).color(),
            outline: Hex(0x545464).alpha(0.35),
            hero: Hex(0x43436C).color(),
            on_hero: Hex(0xF2ECBC).color(),
            on_hero_muted: Hex(0xDCD5AC).color(),
            on_hero_marker: Hex(0xF2D48A).color(),
            on_hero_danger: Hex(0xFFB199).color(),
            avatar: Hex(0x4D699B).color(),
            on_avatar: Hex(0xF2ECBC).color(),
            added: Hex(0x4D699B).color(),
            diff_add: [0.05, 0.09, 0.16],
            diff_cut: [0.04, 0.08, 0.13],
            scrim: Hex(0x545464).alpha(0.45),
        }
    }
}

fn catppuccin(dark: bool) -> Tone {
    if dark {
        Tone {
            dark,
            canvas: Hex(0x1E1E2E).color(),
            panel: Hex(0x181825).color(),
            lift: Hex(0x313244).color(),
            float: Hex(0x181825).color(),
            chosen: Hex(0x313244).color(),
            ink: Hex(0xCDD6F4).color(),
            second: Hex(0xA6ADC8).color(),
            third: Hex(0x9BA0B8).color(),
            hairline: Hex(0xCDD6F4).alpha(0.13),
            marker: Hex(0xF5C2E7).color(),
            danger: Hex(0xF38BA8).color(),
            active: Hex(0x89B4FA).color(),
            active_dot: Hex(0x74C7EC).color(),
            code: Hex(0x89DCEB).color(),
            fill: Hex(0xCDD6F4).color(),
            on_fill: Hex(0x1E1E2E).color(),
            fill_hover: Hex(0xBAC2DE).color(),
            fill_pressed: Hex(0xA6ADC8).color(),
            outline: Hex(0xCDD6F4).alpha(0.32),
            hero: Hex(0x11111B).color(),
            on_hero: Hex(0xCDD6F4).color(),
            on_hero_muted: Hex(0xA6ADC8).color(),
            on_hero_marker: Hex(0xF9E2AF).color(),
            on_hero_danger: Hex(0xF38BA8).color(),
            avatar: Hex(0x45475A).color(),
            on_avatar: Hex(0xCDD6F4).color(),
            added: Hex(0x89B4FA).color(),
            diff_add: [0.09, 0.14, 0.22],
            diff_cut: [0.10, 0.15, 0.22],
            scrim: Hex(0x11111B).alpha(0.68),
        }
    } else {
        Tone {
            dark,
            canvas: Hex(0xEFF1F5).color(),
            panel: Hex(0xE6E9EF).color(),
            lift: Hex(0xDCE0E8).color(),
            float: Hex(0xFFFFFF).color(),
            chosen: Hex(0xDCE0E8).color(),
            ink: Hex(0x4C4F69).color(),
            second: Hex(0x5C5F77).color(),
            third: Hex(0x5C5F77).color(),
            hairline: Hex(0x4C4F69).alpha(0.15),
            marker: Hex(0x7328D6).color(),
            danger: Hex(0xBD0A2E).color(),
            active: Hex(0x1A5BD1).color(),
            active_dot: Hex(0x1A5BD1).color(),
            code: Hex(0x1A5BD1).color(),
            fill: Hex(0x4C4F69).color(),
            on_fill: Hex(0xEFF1F5).color(),
            fill_hover: Hex(0x5C5F77).color(),
            fill_pressed: Hex(0x3B3E52).color(),
            outline: Hex(0x4C4F69).alpha(0.35),
            hero: Hex(0x4C4F69).color(),
            on_hero: Hex(0xEFF1F5).color(),
            on_hero_muted: Hex(0xCCD0DA).color(),
            on_hero_marker: Hex(0xF9E2AF).color(),
            on_hero_danger: Hex(0xFFB3A0).color(),
            avatar: Hex(0x4A5FD3).color(),
            on_avatar: Hex(0xFFFFFF).color(),
            added: Hex(0x1A5BD1).color(),
            diff_add: [0.035, 0.06, 0.11],
            diff_cut: [0.03, 0.055, 0.09],
            scrim: Hex(0x4C4F69).alpha(0.42),
        }
    }
}

pub fn tone(dark: bool) -> Tone {
    tone_for(active().theme, dark)
}

pub fn tone_for(theme: ThemeChoice, dark: bool) -> Tone {
    match theme {
        ThemeChoice::NightAscent => night_ascent(dark),
        ThemeChoice::Gruvbox => gruvbox(dark),
        ThemeChoice::Kanagawa => kanagawa(dark),
        ThemeChoice::Catppuccin => catppuccin(dark),
    }
}

/// One Kit per theme, mode and set of fonts, built on first use and kept: the views borrow it for
/// the whole frame.
pub fn kit(dark: bool) -> &'static Kit {
    static KITS: Mutex<Option<HashMap<Active, &'static Kit>>> = Mutex::new(None);
    let look = Active { dark, ..active() };
    let known = |kits: &Option<HashMap<Active, &'static Kit>>| {
        kits.as_ref().and_then(|kits| kits.get(&look).copied())
    };
    if let Some(kit) = known(&KITS.lock().unwrap_or_else(|e| e.into_inner())) {
        return kit;
    }
    let kit = with_appearance(look.theme, dark, look.faces, || build(dark));
    let mut kits = KITS.lock().unwrap_or_else(|e| e.into_inner());
    kits.get_or_insert_default()
        .entry(look)
        .or_insert_with(|| Box::leak(Box::new(kit)))
}

fn build(dark: bool) -> Kit {
    let t = tone(dark);
    let mut k = Kit::from_palette(PaletteSeed {
        bg: t.canvas,
        fg: t.ink,
        accent: t.active,
    });
    let state = |fg: Color| StateColors {
        bg: t.panel,
        fg,
        border: fg,
        icon: fg,
    };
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
    k.radius = Radius {
        xs: 2.0,
        sm: 0.0,
        md: 0.0,
        lg: 0.0,
        xl: 0.0,
    };
    k.elevation.floating = Vec::new();
    k.elevation.overlay = Vec::new();
    k.elevation.button_neutral = Vec::new();
    k.elevation.button_contrast = Vec::new();
    k.elevation.elements = Vec::new();
    k.elevation.md = Vec::new();
    k.elevation = k.elevation.clone().with_input(Vec::new());
    let ui = Easing::cubic(0.445, 0.05, 0.55, 0.95);
    let swift = Anim::new(Curve::tween(0.16, ui));
    k.motion = k
        .motion
        .hover_motion(swift, swift)
        .press_motion(swift, swift);
    let pill = |height: f32, padding_x: f32| ButtonMetrics {
        height,
        padding_x,
        radius: 999.0,
        icon: 14.0,
    };
    k.metrics.button = Some(BySize {
        mini: pill(20.0, 10.0),
        small: pill(24.0, 12.0),
        regular: pill(28.0, 14.0),
        large: pill(32.0, 18.0),
        extra_large: pill(36.0, 20.0),
    });
    k.metrics.focus_ring = Some(FocusRingMetrics {
        width: 2.0,
        offset: 3.0,
    });
    // Keycaps are filled mono tags, not 12px Host text on an 11px line. The 18px cap is tall
    // enough for the 11/16 label and still fits the key column and menu rows.
    k.metrics.keybind = Some(KeybindMetrics {
        height: 18.0,
        padding_x: 5.0,
        radius: 2.0,
        border_width: 0.0,
        label: label_style(),
        fill: Some(t.lift),
        text_color: Some(t.ink),
        ..KeybindMetrics::kit(&k)
    });
    k.metrics.field = Some(FieldMetrics {
        height: 28.0,
        large_height: 32.0,
        padding_x: 0.0,
        radius: 0.0,
        focus_width: 0.0,
        focus_offset: 0.0,
    });
    // Rune's default multi-line field is 13/17.5, which is tighter than every prose token. Body
    // areas read and edit at the same 14/22 as rendered prose, and sit flush with their section
    // heading instead of being inset by an invisible 8px field pad.
    k.metrics.text_area = Some(TextAreaMetrics {
        style: body_long_style(),
        padding: 0.0,
    });
    k.metrics.segmented = Some(SegmentedMetrics {
        height: 28.0,
        padding_x: 14.0,
        radius: 999.0,
        inset: 0.0,
        gap: 0.0,
    });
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
        title: Some(panel_title_style()),
        fill: Some(t.float),
        border_width: 1.0,
        border_color: Some(t.outline),
        close_button_size: Some(ControlSize::Regular),
    });
    k.metrics.menu = Some(MenuMetrics {
        border_width: 1.0,
        border_color: Some(t.outline),
        fill: Some(t.float),
        ..MenuMetrics::kit(&k)
    });
    k.metrics.popup_row = Some(PopupRowMetrics {
        height: 28.0,
        radius: 0.0,
        selected_fill: Some(t.lift),
    });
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

pub fn contrast(a: Color, b: Color) -> f32 {
    let (la, lb) = (a.luminance(), b.luminance());
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

pub fn over(top: Color, under: Color) -> Color {
    let m = |a: f32, b: f32| srgb_decode(srgb_encode(a) * top.a + srgb_encode(b) * (1.0 - top.a));
    Color {
        r: m(top.r, under.r),
        g: m(top.g, under.g),
        b: m(top.b, under.b),
        a: 1.0,
    }
}
