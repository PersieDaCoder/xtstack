#![allow(dead_code)]

use rune::runtime::ElementInfo;
use rune::{Env, Key, KeyEvent, Mods, Runtime};
use xtstack_ui::app::App;
use xtstack_ui::{SIZE, scenes};

pub struct Page {
    pub rt: Runtime<App>,
}

impl Page {
    pub fn new(state: fn() -> App, dark: bool) -> Page {
        Page::sized(state, dark, SIZE)
    }

    pub fn sized(state: fn() -> App, dark: bool, size: (f32, f32)) -> Page {
        let rt =
            rune::App::new(xtstack_ui::spec(state)).headless_runtime(size, Env::new(dark, 1.0));
        let mut page = Page { rt };
        page.settle();
        page
    }

    pub fn demo() -> Page {
        Page::new(App::demo, true)
    }

    pub fn scene(name: &str, dark: bool) -> Page {
        Page::scene_at(name, dark, SIZE)
    }

    pub fn scene_at(name: &str, dark: bool, size: (f32, f32)) -> Page {
        let mut page = Page::sized(App::demo, dark, size);
        let scene = scenes::ALL
            .iter()
            .find(|s| s.0 == name)
            .unwrap_or_else(|| panic!("no scene {name}"))
            .1;
        page.rt.update(|s, _| scene(s));
        page.settle();
        page
    }

    pub fn settle(&mut self) {
        for _ in 0..40 {
            self.rt.frame(1.0 / 60.0);
        }
    }

    pub fn click(&mut self, key: &str) {
        self.rt.click(key);
        self.settle();
    }

    /// Scroll the nearest scrollable ancestor so a control below the fold of a long dialog (the
    /// Settings body now holds appearance, fonts, tables, notifications and updates) can be
    /// clicked as a user would after scrolling.
    pub fn click_scrolled(&mut self, key: &str) {
        self.rt.update(|_, tx| tx.scroll_into_view(key.to_owned()));
        self.settle();
        self.click(key);
    }

    pub fn press(&mut self, key: Key, mods: Mods) {
        self.rt.key(KeyEvent { key, mods });
        self.settle();
    }

    pub fn cmd(&mut self, key: Key) {
        self.press(
            key,
            Mods {
                cmd: true,
                ..Mods::default()
            },
        );
    }

    pub fn typed(&mut self, text: &str) {
        for ch in text.chars() {
            self.rt.key(KeyEvent {
                key: Key::Text(ch.to_string()),
                mods: Mods::default(),
            });
        }
        self.settle();
    }

    pub fn all(&self) -> Vec<ElementInfo> {
        self.rt
            .elements()
            .into_iter()
            .filter(|e| !e.exiting)
            .collect()
    }

    pub fn set_scale(&mut self, percent: u16) {
        self.rt.update(|s, _| s.set_scale(percent));
        self.settle();
    }

    pub fn overflows(&self) -> Vec<String> {
        self.rt
            .overflow_warnings()
            .into_iter()
            .map(|w| w.message)
            .filter(|m| !m.contains("-handle "))
            .collect()
    }

    pub fn focused(&self) -> Option<ElementInfo> {
        self.all().into_iter().find(|e| e.focused)
    }

    pub fn get(&self, key: &str) -> Option<ElementInfo> {
        self.all()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
    }

    pub fn has(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    pub fn disabled(&self, key: &str) -> bool {
        self.get(key)
            .unwrap_or_else(|| panic!("no element {key}"))
            .disabled
    }

    pub fn under(&self, key: &str) -> String {
        let root = self
            .get(key)
            .unwrap_or_else(|| panic!("no element {key}"))
            .path;
        self.all()
            .into_iter()
            .filter(|e| e.role != "mark" && e.path.starts_with(&root))
            .filter_map(|e| e.text)
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn says(&self, text: &str) -> bool {
        self.all()
            .iter()
            .any(|e| e.text.as_deref().is_some_and(|t| t.contains(text)))
    }
}
