use rune::Color;
use rune::color::{srgb_decode, srgb_encode};
use xtstack_core::storage::saved_settings::ThemeChoice;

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
pub const BRAND_NAVY: Hex = Hex(0x103060);
pub const AMBER: Hex = Hex(0xF8C000);
pub const AMBER_HI: Hex = Hex(0xFFD23D);
pub const GLACIER: Hex = Hex(0x2E6BF0);
pub const GLACIER_INK: Hex = Hex(0x2766EF);
pub const LIMB_MID: Hex = Hex(0x6F9AF5);
pub const LIMB_PALE: Hex = Hex(0xDBE6FD);
pub const ERROR: Hex = Hex(0xFF9A7A);
pub const DEEP_RED: Hex = Hex(0xB42318);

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

pub fn tone_for(theme: ThemeChoice, dark: bool) -> Tone {
    match theme {
        ThemeChoice::NightAscent => night_ascent(dark),
        ThemeChoice::Gruvbox => gruvbox(dark),
        ThemeChoice::Kanagawa => kanagawa(dark),
        ThemeChoice::Catppuccin => catppuccin(dark),
    }
}

pub fn contrast(a: Color, b: Color) -> f32 {
    let (la, lb) = (a.luminance(), b.luminance());
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

pub fn over(top: Color, under: Color) -> Color {
    let m = |a: f32, b: f32| srgb_decode(srgb_encode(a) * top.a + srgb_encode(b) * (1.0 - top.a));
    Color { r: m(top.r, under.r), g: m(top.g, under.g), b: m(top.b, under.b), a: 1.0 }
}
