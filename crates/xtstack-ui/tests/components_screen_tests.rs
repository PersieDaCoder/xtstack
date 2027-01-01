//! The Components screen shows every component of `xtstack-kit`, and only the demo has it.

mod support;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use support::Page;
use xtstack_ui::app::{App, Mode, Screen};
use xtstack_ui::demo::chart_canvas_view::Shown;
use xtstack_ui::demo::chart_examples::{Art, EXAMPLES, Purpose};
use xtstack_ui::demo::components_state::Group;

/// The controls that the package passes on from Rune Kit.
const BASE: [&str; 9] = [
    "base::Canvas",
    "base::Combobox",
    "base::DiffView",
    "base::Menu",
    "base::Popover",
    "base::TabStrip",
    "base::Table",
    "base::Tree",
    "base::tree_style",
];

fn crates() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn sources(dir: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(sources(&path));
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push((path.file_stem().unwrap().to_string_lossy().into_owned(), std::fs::read_to_string(&path).unwrap()));
        }
    }
    out
}

/// Each public function of the package that draws something, each text style and each icon.
fn components() -> BTreeSet<String> {
    const DRAWS: [&str; 7] = ["El", "Button", "Dialog", "TextInput", "TextArea", "Table", "Shape"];
    let mut out: BTreeSet<String> = BASE.map(str::to_owned).into();
    out.extend(["connector_lines::curve", "connector_lines::elbow"].map(str::to_owned));
    for (module, text) in sources(&crates().join("xtstack-kit/src")) {
        for (at, _) in text.match_indices("\npub fn ") {
            let rest = &text[at + "\npub fn ".len()..];
            let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            let head = &rest[..rest.find(" {\n").unwrap_or(rest.len())];
            let made = head.rsplit_once("-> ").map(|(_, made)| made).unwrap_or_default();
            let words: Vec<&str> = made.split(|c: char| !c.is_alphanumeric()).collect();
            if words.iter().any(|word| DRAWS.contains(word)) || module == "type_styles" && words.contains(&"TextStyle") {
                out.insert(format!("{module}::{name}"));
            }
        }
        if module == "icons" {
            out.extend(text.split("\npub static ").skip(1).map(|rest| format!("icons::{}", rest.split(':').next().unwrap())));
        }
    }
    out
}

fn open(group: Group) -> Page {
    let mut page = Page::demo();
    page.rt.update(move |s, tx| {
        s.show(Screen::Components, tx);
        s.showcase.group = group;
    });
    page.settle();
    page
}

fn parts(page: &Page) -> Vec<String> {
    page.all().into_iter().filter_map(|e| e.key?.strip_prefix("part-").map(str::to_owned)).collect()
}

#[test]
fn the_screen_shows_every_component_of_the_package() {
    let mut shown = BTreeSet::new();
    for group in Group::ALL {
        let page = open(group);
        shown.extend(parts(&page));
    }
    let mut page = open(Group::Canvas);
    page.click("chart-all");
    shown.extend(parts(&page));
    let all = components();
    assert!(all.len() > 120, "the scan of the package found only {}", all.len());
    let missing: Vec<&String> = all.difference(&shown).collect();
    assert!(missing.is_empty(), "add these to the Components screen: {missing:#?}");
}

#[test]
fn the_app_takes_its_controls_only_from_the_package() {
    for name in ["xtstack-ui", "xtstack-app"] {
        let manifest = std::fs::read_to_string(crates().join(name).join("Cargo.toml")).unwrap();
        assert!(!manifest.contains("rune-kit"), "{name} depends on rune-kit");
        for (file, text) in sources(&crates().join(name).join("src")) {
            assert!(!text.contains("rune_kit"), "{name}/{file}.rs uses rune_kit");
        }
    }
}

#[test]
fn only_the_demo_has_the_screen() {
    let mut demo = Page::demo();
    demo.click("dev-components");
    assert_eq!(demo.rt.state.screen, Screen::Components);

    let live = || App::empty(Mode::Live);
    let mut page = Page::new(live, true);
    assert!(!page.has("dev-components"));
    page.rt.update(|s, tx| {
        s.go(Screen::Components);
        s.open_palette(tx);
    });
    assert_ne!(page.rt.state.screen, Screen::Components);
    assert!(page.rt.state.palette_hits().iter().all(|(_, name, _)| name != "Components"));
}

#[test]
fn no_page_is_wider_than_the_window() {
    for group in Group::ALL {
        for size in [(1440.0, 900.0), (1100.0, 640.0)] {
            let mut page = Page::sized(App::demo, true, size);
            page.rt.update(move |s, _| {
                s.go(Screen::Components);
                s.showcase.group = group;
            });
            page.settle();
            assert!(page.overflows().is_empty(), "{group:?} at {size:?}: {:?}", page.overflows());
        }
    }
}

#[test]
fn every_chart_draws_and_says_its_values() {
    let mut page = open(Group::Canvas);
    page.click("chart-all");
    assert!(!page.says("No diagram"), "a diagram has text that does not read");
    let pictures: Vec<_> = page.all().into_iter().filter(|e| e.path.contains("chart-canvas") && e.role == "img").collect();
    for example in EXAMPLES {
        let picture = pictures.iter().find(|e| e.label.as_deref().is_some_and(|label| label.starts_with(example.name)));
        assert!(picture.is_some_and(|e| e.rect[2] > 20.0 && e.rect[3] > 20.0), "{} does not draw", example.name);
        if matches!(example.art, Art::Chart(_)) {
            let label = picture.and_then(|e| e.label.clone()).unwrap_or_default();
            assert!(label.chars().any(|c| c.is_ascii_digit()) || label.contains(" to ") || label.contains(" under "), "{label}");
        }
    }
}

#[test]
fn the_list_chooses_what_the_chart_canvas_shows() {
    let mut page = open(Group::Canvas);
    let first = Purpose::Flow.examples().next().unwrap();
    page.click("chart-group-5");
    assert_eq!(page.rt.state.showcase.chart, Shown::Group(Purpose::Flow));
    assert!(page.has(&format!("chart-{first}")) && !page.has("chart-0"));
    page.click(&format!("chart-pick-{first}"));
    assert_eq!(page.rt.state.showcase.chart, Shown::One(first));
    assert!(!page.has(&format!("chart-{}", first + 1)));
    // The name on the card goes back to the group.
    page.click(&format!("chart-open-{first}"));
    assert_eq!(page.rt.state.showcase.chart, Shown::Group(Purpose::Flow));

    // A drag that starts on a card moves the canvas and opens nothing.
    page.click("chart-zoom-in");
    page.click("chart-zoom-in");
    let pane = page.get("chart-canvas").unwrap().rect;
    let inside = |r: [f32; 4]| r[0] > pane[0] && r[1] > pane[1] && r[0] + r[2] < pane[0] + pane[2] && r[1] + r[3] < pane[1] + pane[3];
    let opens = |key: &String| key.starts_with("chart-open-");
    let card = page.all().into_iter().find(|e| e.key.as_ref().is_some_and(opens) && inside(e.rect)).expect("a card in the pane");
    let (key, [x, y, w, h]) = (card.key.unwrap(), card.rect);
    let from = (x + w / 2.0, y + h / 2.0);
    page.rt.pointer_down(from.0, from.1);
    for step in 1..=6 {
        page.rt.pointer_move(from.0 - 10.0 * step as f32, from.1);
    }
    page.rt.pointer_up(from.0 - 60.0, from.1);
    page.settle();
    assert_eq!(page.rt.state.showcase.chart, Shown::Group(Purpose::Flow));
    assert!(page.get(&key).unwrap().rect[0] < x - 20.0, "the drag did not move the canvas");
    page.click("chart-fit");

    let fitted = page.rt.state.showcase.charts.scale();
    page.click("chart-zoom-in");
    assert!(page.rt.state.showcase.charts.scale() > fitted);
    page.click("chart-fit");
    assert!((page.rt.state.showcase.charts.scale() - fitted).abs() < 0.001);
}

#[test]
fn the_components_work() {
    let mut page = open(Group::Buttons);
    page.click("pill-Primary");
    assert_eq!(page.rt.state.showcase.last.as_deref(), Some("Primary"));
    page.click("segment-board");
    assert_eq!(page.rt.state.showcase.segment, 1);

    let mut page = open(Group::Menus);
    page.click("components-menu");
    assert_eq!(page.rt.state.open_menu, Some("components-menu"));
    page.click("components-menu-Copy the link");
    assert_eq!((page.rt.state.open_menu, page.rt.state.showcase.last.as_deref()), (None, Some("Copy the link")));

    let files = open(Group::Files).under("components-files-page");
    assert!(files.contains("README.md") && files.contains("count.min(200)"), "{files}");

    let mut page = open(Group::Panes);
    page.click("hide-details");
    assert!(page.has("show-details"));

    let mut page = open(Group::Surfaces);
    page.click_scrolled("components-dialog-open");
    assert!(page.rt.state.has_dialog());
    page.click("components-dialog-save");
    assert!(!page.rt.state.has_dialog());
}
