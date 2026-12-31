use rune::TextStyle;
use rune::tok::Family;

use crate::widgets::theme::{active_faces, display_family, mono_family, sans_family};
use crate::widgets::theme_fonts::{Faces, keep, quoted};

/// A short sample of a family in its own face, for the font pickers.
pub fn font_sample_style(name: &'static str) -> TextStyle {
    // Rune reads a name with a comma as a list, so only such a name needs quotes.
    let family = if name.contains(',') { keep(quoted(name)) } else { name };
    body_long_style().family(Family::Named(family))
}

fn display_style(faces: Faces, size: f32, weight: f32, line: f32, tracking: f32) -> TextStyle {
    let style = TextStyle::new(size, weight).family(Family::Named(display_family(faces))).lh(line).tracking(tracking);
    match faces.text {
        None => style.variations("'wdth' 125"),
        Some(_) => style,
    }
}

fn sans_style(faces: Faces, size: f32, weight: f32, line: f32) -> TextStyle {
    TextStyle::new(size, weight).family(Family::Named(sans_family(faces))).lh(line)
}

fn mono_style(faces: Faces, size: f32, weight: f32, line: f32, tracking: f32, features: &'static str) -> TextStyle {
    let style = TextStyle::new(size, weight).family(Family::Named(mono_family(faces, weight))).lh(line).tracking(tracking);
    let style = match faces.data {
        None => style.variations("'wdth' 100"),
        Some(_) => style,
    };
    match features {
        "" => style,
        _ => style.features(features),
    }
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
