//! Shape, grid and role tokens of the visual system. Surface and text colours are in
//! `theme_palettes`; type is in `type_styles`.

use rune::Color;

use crate::widgets::theme_palettes::{Hex, over, tone_for};
use xtstack_core::storage::saved_settings::ThemeChoice;

/// Corner radii. Every box in the app takes one of these. Only three things are square: a rule on
/// one side, a pane or bar that touches the edges of the window, and the lines of a diff.
pub mod corner {
    /// The window, dialogs, menus and popovers.
    pub const WINDOW: f32 = 12.0;
    /// Cards and grouped fields.
    pub const CARD: f32 = 12.0;
    /// Navigation rows, fields, pickers, tabs and boxes inside a card.
    pub const ROW: f32 = 8.0;
    /// Chips, tags and other marks inside a line of text.
    pub const CHIP: f32 = 6.0;
    /// Marks of 16 points or less: checkboxes and text highlights.
    pub const MARK: f32 = 4.0;
    /// Decisions, counters and round marks.
    pub const PILL: f32 = 999.0;
}

/// Canvas dots: one point wide, sixteen apart.
pub const DOT_PITCH: f32 = 16.0;
pub const DOT_SIZE: f32 = 1.0;

/// The ink of the canvas dots, as a share of the text ink.
pub fn dot_ink(ink: Color, dark: bool) -> Color {
    ink.alpha(if dark { 0.20 } else { 0.16 })
}

/// The hue that a mascot, a card or a connector carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    Purple,
    Green,
    Blue,
    Red,
    Orange,
    Pink,
    Teal,
    Brown,
}

/// One role on one surface: the solid mark, the tinted card, its 1px stroke and readable text.
#[derive(Clone, Copy, Debug)]
pub struct RoleTone {
    pub solid: Color,
    pub tint: Color,
    pub stroke: Color,
    pub label: Color,
}

impl Role {
    pub const ALL: [Role; 8] = [Role::Purple, Role::Green, Role::Blue, Role::Red, Role::Orange, Role::Pink, Role::Teal, Role::Brown];

    /// The solid hue, the text on a light surface and the text on a dark surface.
    fn hues(self) -> (Hex, Hex, Hex) {
        match self {
            Role::Purple => (Hex(0x8B5CF6), Hex(0x5B21B6), Hex(0xC4B5FD)),
            Role::Green => (Hex(0x19A86B), Hex(0x0A5C3A), Hex(0x86EFAC)),
            Role::Blue => (Hex(0x1283FF), Hex(0x0B4FA8), Hex(0x93C5FD)),
            Role::Red => (Hex(0xFF2438), Hex(0xA31621), Hex(0xFCA5A5)),
            Role::Orange => (Hex(0xFF9800), Hex(0x8A4100), Hex(0xFDBA74)),
            Role::Pink => (Hex(0xFF2EA0), Hex(0x9D1460), Hex(0xF9A8D4)),
            Role::Teal => (Hex(0x06B9A6), Hex(0x0A5A52), Hex(0x5EEAD4)),
            Role::Brown => (Hex(0x8F6E4F), Hex(0x5F452E), Hex(0xE0CBB5)),
        }
    }

    pub fn solid(self) -> Color {
        self.hues().0.color()
    }

    pub fn tone(self, theme: ThemeChoice, dark: bool) -> RoleTone {
        let (solid, light, night) = self.hues();
        let canvas = tone_for(theme, dark).canvas;
        RoleTone {
            solid: solid.color(),
            tint: over(solid.alpha(if dark { 0.16 } else { 0.08 }), canvas),
            stroke: over(solid.alpha(if dark { 0.70 } else { 0.90 }), canvas),
            label: if dark { night.color() } else { light.color() },
        }
    }
}

/// The sidebar tint, top to bottom: mint, lavender, rose. The other colour families keep their
/// own panel colour.
pub fn sidebar_stops(theme: ThemeChoice, dark: bool) -> [(f32, Color); 3] {
    if theme != ThemeChoice::NightAscent {
        let panel = tone_for(theme, dark).panel;
        return [(0.0, panel), (0.55, panel), (1.0, panel)];
    }
    let [mint, lavender, rose] =
        if dark { [Hex(0x14211F), Hex(0x1C1927), Hex(0x231A20)] } else { [Hex(0xEAF7F5), Hex(0xF4EFFA), Hex(0xF7F2F6)] };
    [(0.0, mint.color()), (0.55, lavender.color()), (1.0, rose.color())]
}
