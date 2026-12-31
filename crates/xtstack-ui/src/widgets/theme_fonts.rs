use std::collections::BTreeSet;
use std::sync::{Mutex, OnceLock};

use xtstack_core::storage::saved_settings::FontPrefs;

pub const SANS: &str = "Host Grotesk Light";
pub const MONO: &str = "Martian Mono SemiExpanded";
pub const DISPLAY: &str = "Saira Thin";

pub static SAIRA_FONT: &[u8] = include_bytes!("../../../../assets/fonts/saira-latin-wdth-normal.woff2");
pub static HOST_FONT: &[u8] = include_bytes!("../../../../assets/fonts/host-grotesk-latin-wght-normal.woff2");
pub static MARTIAN_FONT: &[u8] = include_bytes!("../../../../assets/fonts/martian-mono-latin-wdth-normal.woff2");
pub static INTER_FONT: &[u8] = include_bytes!("../../../../assets/fonts/inter-latin-wght-normal.woff2");
pub static JETBRAINS_FONT: &[u8] = include_bytes!("../../../../assets/fonts/jetbrains-mono-latin-wght-normal.woff2");
pub static PLEX_SANS_FONT: &[u8] = include_bytes!("../../../../assets/fonts/ibm-plex-sans-latin-wght-normal.woff2");
pub static PLEX_MONO_400_FONT: &[u8] = include_bytes!("../../../../assets/fonts/ibm-plex-mono-latin-400-normal.woff2");
pub static PLEX_MONO_500_FONT: &[u8] = include_bytes!("../../../../assets/fonts/ibm-plex-mono-latin-500-normal.woff2");

pub static FONTS: &[&[u8]] =
    &[HOST_FONT, MARTIAN_FONT, SAIRA_FONT, INTER_FONT, JETBRAINS_FONT, PLEX_SANS_FONT, PLEX_MONO_400_FONT, PLEX_MONO_500_FONT];

const SANS_FALLBACK: &str = "system-ui, -apple-system, 'Segoe UI', Roboto, Helvetica, Arial, sans-serif";
const MONO_FALLBACK: &str = "ui-monospace, SFMono-Regular, Menlo, Consolas, monospace";

/// Faces that ship with XTStack and can be picked like an installed family. The flag is true for
/// monospaced faces.
const INCLUDED: [(&str, bool); 4] = [("IBM Plex Mono", true), ("IBM Plex Sans", false), ("Inter", false), ("JetBrains Mono", true)];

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
            .map(|family| FontOption { name: family.name(), mono: family.monospace(), included: false })
            .collect();
        for (name, mono) in INCLUDED {
            if !all.iter().any(|o| o.name.eq_ignore_ascii_case(name)) {
                all.push(FontOption { name, mono, included: true });
            }
        }
        all.sort_by_cached_key(|o| o.name.to_lowercase());
        all
    })
}

/// Whether a picked family can be drawn now.
pub fn font_present(name: &str) -> bool {
    name == FontPrefs::SYSTEM_TEXT || name == FontPrefs::SYSTEM_DATA || font_options().iter().any(|o| o.name.eq_ignore_ascii_case(name))
}

pub(crate) fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Text styles need a `'static` family. Each list is built once; the number of lists is bounded
/// by the fonts on the computer.
pub(crate) fn keep(list: String) -> &'static str {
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
    pub(crate) text: Option<&'static str>,
    pub(crate) data: Option<&'static str>,
    pub(crate) data_medium: Option<&'static str>,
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
        Some("IBM Plex Mono") => Some("\"IBM Plex Mono Medium\", \"IBM Plex Mono\", \"Martian Mono SemiExpanded\""),
        _ => data,
    };
    Faces { text, data, data_medium }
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MissingFont {
    pub family: &'static str,
}
