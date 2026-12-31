use rune::TextStyle;
use rune::tok::Family;

use crate::widgets::theme::{active_faces, mono_family, sans_family};
use crate::widgets::theme_fonts::{Faces, keep, quoted};

/// A short sample of a family in its own face, for the font pickers.
pub fn font_sample_style(name: &'static str) -> TextStyle {
    // Rune reads a name with a comma as a list, so only such a name needs quotes.
    let family = if name.contains(',') { keep(quoted(name)) } else { name };
    body_long_style().family(Family::Named(family))
}

fn display_style(faces: Faces, size: f32, weight: f32, line: f32, tracking: f32) -> TextStyle {
    TextStyle::new(size, weight).family(Family::Named(sans_family(faces))).lh(line).tracking(tracking)
}

fn sans_style(faces: Faces, size: f32, weight: f32, line: f32) -> TextStyle {
    TextStyle::new(size, weight).family(Family::Named(sans_family(faces))).lh(line)
}

fn mono_style(faces: Faces, size: f32, weight: f32, line: f32, features: &'static str) -> TextStyle {
    let style = TextStyle::new(size, weight).family(Family::Named(mono_family(faces, weight))).lh(line);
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
    display_style(active_faces(), size, 600.0, line, 0.0)
}

/// Dialog titles and raised panel headings: semibold, sentence case.
pub fn panel_title_style() -> TextStyle {
    display_style(active_faces(), 15.0, 600.0, 20.0, -0.1)
}

/// The PR number in the review header: a large route tag.
pub fn pr_route_style() -> TextStyle {
    display_style(active_faces(), 26.0, 700.0, 36.0, -0.4)
}

pub fn pr_route_narrow_style() -> TextStyle {
    display_style(active_faces(), 22.0, 700.0, 30.0, -0.3)
}

/// The pull request title.
pub fn pr_title_style() -> TextStyle {
    display_style(active_faces(), 22.0, 700.0, 30.0, -0.3)
}

pub fn pr_title_narrow_style() -> TextStyle {
    display_style(active_faces(), 19.0, 700.0, 26.0, -0.2)
}

/// Section headings inside screens: semibold, sentence case.
pub fn section_title_style() -> TextStyle {
    display_style(active_faces(), 14.0, 600.0, 18.0, -0.1)
}

/// A work-item title or a loading/empty heading: bold, sentence case.
pub fn item_title_style() -> TextStyle {
    display_style(active_faces(), 20.0, 700.0, 28.0, -0.3)
}

/// The title of a screen: bold, sentence case.
pub fn screen_title_style() -> TextStyle {
    display_style(active_faces(), 26.0, 700.0, 36.0, -0.4)
}

pub fn screen_title_narrow_style() -> TextStyle {
    display_style(active_faces(), 22.0, 700.0, 30.0, -0.3)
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
    sans_style(active_faces(), 12.0, 500.0, 16.0)
}

pub fn button_style() -> TextStyle {
    sans_style(active_faces(), 13.0, 500.0, 16.0)
}

pub fn data_style() -> TextStyle {
    mono_style(active_faces(), 12.0, 400.0, 16.0, "'tnum' 1")
}

pub fn code_style() -> TextStyle {
    mono_style(active_faces(), 12.0, 400.0, 20.0, "")
}

/// The command-palette query field is the one intentional display-sized input.
pub fn search_style() -> TextStyle {
    sans_style(active_faces(), 16.0, 400.0, 24.0)
}

pub fn heading_style() -> TextStyle {
    sans_style(active_faces(), 15.0, 500.0, 22.0)
}

/// Home and Sprint figures. Digits are tabular through the font's own figures.
pub fn figure_big_style() -> TextStyle {
    display_style(active_faces(), 72.0, 700.0, 92.0, -2.4)
}

pub fn figure_style() -> TextStyle {
    display_style(active_faces(), 52.0, 700.0, 64.0, -1.6)
}

pub fn figure_small_style() -> TextStyle {
    display_style(active_faces(), 26.0, 700.0, 32.0, -0.5)
}
