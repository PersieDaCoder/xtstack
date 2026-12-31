use rune::{ColorScheme, Tx};
use xtstack_core::storage::saved_settings::ThemeChoice;

use crate::app::App;
use crate::settings::settings_state::FontSlot;

impl App {
    pub fn flip_theme(&mut self, tx: &mut Tx) {
        let dark = self.theme.unwrap_or(self.was_dark);
        self.set_theme(!dark, tx);
    }

    pub fn set_theme(&mut self, dark: bool, tx: &mut Tx) {
        self.theme = Some(dark);
        self.was_dark = dark;
        self.dash.settings.dark = Some(dark);
        tx.set_color_scheme(if dark { ColorScheme::Dark } else { ColorScheme::Light });
        self.keep_settings();
    }

    /// Switch the colour family while keeping the current dark/light mode (including the
    /// system-following default until a mode is chosen).
    pub fn set_palette(&mut self, theme: ThemeChoice) {
        if self.dash.settings.theme != theme {
            self.dash.settings.theme = theme;
            self.keep_settings();
        }
    }

    /// Pick a family for one use of type; `None` goes back to the XTStack default. The next view
    /// build draws it; no restart is needed.
    pub fn set_font(&mut self, slot: FontSlot, name: Option<String>, tx: &mut Tx) {
        let fonts = &mut self.dash.settings.fonts;
        let kept = match slot {
            FontSlot::Text => &mut fonts.text,
            FontSlot::Data => &mut fonts.data,
        };
        if *kept != name {
            *kept = name;
            self.sync_runtime_font(tx);
            self.keep_settings();
        }
    }

    /// Keep Rune Kit's default sans/mono slots in step with the chosen fonts. The check makes
    /// the poll path free when nothing changed; `set_font_families` also drops shaped layouts and
    /// rebuilds memoised subtrees, which is what live font switching needs.
    pub(crate) fn sync_runtime_font(&mut self, tx: &mut Tx) {
        let fonts = &self.dash.settings.fonts;
        if self.font_applied.as_ref() != Some(fonts) {
            let (sans, mono) = crate::widgets::theme::runtime_font_families(fonts);
            tx.set_font_families(sans, mono);
            self.font_applied = Some(fonts.clone());
        }
    }
}
