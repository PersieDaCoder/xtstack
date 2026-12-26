use std::collections::BTreeMap;

use rune::Tx;

use super::App;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pane {
    Preview,
    Side,
    Files,
    Threads,
    Saved,
    Home,
}

const PANES: [Pane; 6] = [Pane::Preview, Pane::Side, Pane::Files, Pane::Threads, Pane::Saved, Pane::Home];

pub const RAIL_W: f32 = 64.0;
const NARROW: f32 = 1300.0;
const THREADS_FROM: f32 = 1280.0;

impl Pane {
    fn defaults(self) -> (f32, f32) {
        match self {
            Pane::Preview => (420.0, 340.0),
            Pane::Side => (380.0, 320.0),
            Pane::Files => (272.0, 220.0),
            Pane::Threads => (272.0, 232.0),
            Pane::Saved => (240.0, 200.0),
            Pane::Home => (440.0, 400.0),
        }
    }

    pub fn limits(self) -> (f32, f32) {
        match self {
            Pane::Preview => (300.0, 760.0),
            Pane::Side => (280.0, 640.0),
            Pane::Files | Pane::Threads => (180.0, 560.0),
            Pane::Saved => (160.0, 420.0),
            Pane::Home => (320.0, 800.0),
        }
    }

    pub fn main_min(self) -> f32 {
        match self {
            Pane::Preview | Pane::Side => 420.0,
            Pane::Files | Pane::Threads => 360.0,
            Pane::Saved => 560.0,
            Pane::Home => 480.0,
        }
    }

    pub fn leads(self) -> bool {
        matches!(self, Pane::Files | Pane::Saved)
    }

    pub fn key(self) -> &'static str {
        match self {
            Pane::Preview => "split-preview",
            Pane::Side => "split-side",
            Pane::Files => "split-files",
            Pane::Threads => "split-threads",
            Pane::Saved => "split-saved",
            Pane::Home => "split-home",
        }
    }

    fn fold_key(self) -> String {
        format!("{}-hidden", self.key())
    }

    pub fn label(self) -> &'static str {
        match self {
            Pane::Preview => "Resize the list and the preview",
            Pane::Side => "Resize the text and the fields",
            Pane::Files => "Resize the file list and the diff",
            Pane::Threads => "Resize the diff and the threads",
            Pane::Saved => "Resize the saved queries",
            Pane::Home => "Resize the pull requests and the work items",
        }
    }
}

#[derive(Default)]
pub struct Widths {
    set: [Option<f32>; 6],
    folds: [Option<bool>; 6],
}

impl Widths {
    pub fn save(&self) -> BTreeMap<String, f32> {
        let widths = PANES.into_iter().filter_map(|p| Some((p.key().to_owned(), self.set[p as usize]?)));
        let folds = PANES.into_iter().filter_map(|p| Some((p.fold_key(), f32::from(u8::from(self.folds[p as usize]?)))));
        widths.chain(folds).collect()
    }

    pub fn load(&mut self, saved: &BTreeMap<String, f32>) {
        for pane in PANES {
            self.set(pane, saved.get(pane.key()).copied());
            self.fold(pane, saved.get(&pane.fold_key()).map(|v| *v > 0.0));
        }
    }

    pub fn get(&self, pane: Pane, window: f32) -> f32 {
        let (wide, narrow) = pane.defaults();
        self.set[pane as usize].unwrap_or(if window < NARROW { narrow } else { wide })
    }

    pub fn set(&mut self, pane: Pane, width: Option<f32>) {
        let (least, most) = pane.limits();
        self.set[pane as usize] = width.map(|w| w.clamp(least, most));
    }

    pub fn fold(&mut self, pane: Pane, hidden: Option<bool>) {
        self.folds[pane as usize] = hidden;
    }

    pub fn hides(&self, pane: Pane, window: f32) -> bool {
        self.folds[pane as usize].unwrap_or(pane == Pane::Threads && window < THREADS_FROM)
    }
}

impl App {
    pub fn toggle_pane(&mut self, pane: Pane, tx: &mut Tx) {
        let hidden = self.widths.hides(pane, self.window);
        self.widths.fold(pane, Some(!hidden));
        self.focus_screen(tx);
    }

    pub fn show_pane(&mut self, pane: Pane) {
        if self.widths.hides(pane, self.window) {
            self.widths.fold(pane, Some(false));
        }
    }
}
