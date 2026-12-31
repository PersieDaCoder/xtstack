mod support;

use std::collections::BTreeMap;

use support::Page;
use xtstack_core::store::{FontPrefs, ThemeChoice};
use xtstack_ui::app::{App, Mode, Stored};
use xtstack_ui::theme::{contrast, diff_grounds_for, font_options, over, tone_for};

fn ratio(a: rune::Color, b: rune::Color) -> f32 {
    contrast(over(a, b), b)
}

#[test]
fn every_palette_keeps_text_legible_on_every_surface() {
    let mut bad = Vec::new();
    for theme in ThemeChoice::ALL {
        for dark in [true, false] {
            let t = tone_for(theme, dark);
            let surfaces = [
                ("canvas", t.canvas),
                ("panel", t.panel),
                ("lift", t.lift),
                ("float", t.float),
                ("chosen", t.chosen),
            ];
            for (fg_name, fg) in [
                ("ink", t.ink),
                ("second", t.second),
                ("third", t.third),
                ("danger", t.danger),
                ("active", t.active),
                ("code", t.code),
                ("marker", t.marker),
            ] {
                for (bg_name, bg) in surfaces {
                    let got = contrast(fg, bg);
                    if got < 4.5 {
                        bad.push(format!(
                            "{theme:?} dark={dark}: {fg_name} on {bg_name} {got:.2}"
                        ));
                    }
                }
            }
            for (fg_name, fg, bg_name, bg) in [
                ("on_fill", t.on_fill, "fill", t.fill),
                ("on_fill", t.on_fill, "fill_hover", t.fill_hover),
                ("on_fill", t.on_fill, "fill_pressed", t.fill_pressed),
                ("on_hero", t.on_hero, "hero", t.hero),
                ("on_hero_muted", t.on_hero_muted, "hero", t.hero),
                ("on_hero_marker", t.on_hero_marker, "hero", t.hero),
                ("on_hero_danger", t.on_hero_danger, "hero", t.hero),
                ("on_avatar", t.on_avatar, "avatar", t.avatar),
            ] {
                let got = contrast(fg, bg);
                if got < 4.5 {
                    bad.push(format!(
                        "{theme:?} dark={dark}: {fg_name} on {bg_name} {got:.2}"
                    ));
                }
            }
            for (ground, back) in diff_grounds_for(theme, dark) {
                for (name, ink) in [("ink", t.ink), ("second", t.second), ("code", t.code)] {
                    let got = contrast(ink, back);
                    if got < 4.5 {
                        bad.push(format!(
                            "{theme:?} dark={dark}: {name} on diff {ground} {got:.2}"
                        ));
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn all_themes_keep_rendered_text_contrast_safe() {
    let scenes = [
        "home",
        "work-selected",
        "work-missing",
        "work-filter-menu",
        "sprint",
        "sprint-taskboard",
        "query-results",
        "inbox",
        "pr-overview",
        "item",
        "review-changes",
        "settings",
        "accounts",
        "create",
        "keys",
        "palette-words",
        "bulk",
        "live-review",
    ];
    let mut bad = BTreeMap::new();
    for theme in ThemeChoice::ALL {
        for dark in [true, false] {
            let t = tone_for(theme, dark);
            for scene in scenes {
                let mut page = Page::scene(scene, dark);
                page.rt.update(|s, _| s.dash.settings.theme = theme);
                page.settle();
                let all = page.all();
                for e in &all {
                    let (Some(text), Some(ink)) = (&e.text, e.text_color) else {
                        continue;
                    };
                    if e.disabled
                        || e.inert
                        || e.opacity * e.layer_opacity < 0.99
                        || text.trim().is_empty()
                    {
                        continue;
                    }
                    let back = all
                        .iter()
                        .filter(|a| e.path == a.path || e.path.starts_with(&format!("{}/", a.path)))
                        .filter_map(|a| a.effective_fill)
                        .fold(t.canvas, |under, top| over(top, under));
                    let on_segment = [
                        "/inbox-tabs/",
                        "/diff-mode/",
                        "/pr-page/",
                        "/sprint-view/",
                        "/query-mode/",
                        "/query-shape/",
                    ]
                    .iter()
                    .any(|k| e.path.contains(k))
                        && ink.hex() == t.on_fill.hex();
                    let back = if on_segment { t.fill } else { back };
                    let got = ratio(ink, back);
                    if got < 4.5 {
                        bad.entry((format!("{theme:?}"), dark, ink.hex(), back.hex()))
                            .or_insert((got, scene.to_owned(), text.clone(), e.path.clone()));
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

fn family_of(page: &Page, key: &str) -> Option<String> {
    page.get(key)
        .and_then(|e| e.text_style)
        .and_then(|style| style.family)
}

fn text_family(page: &Page, text: &str) -> Option<String> {
    page.all()
        .into_iter()
        .find(|e| e.text.as_deref() == Some(text))
        .and_then(|e| e.text_style)
        .and_then(|style| style.family)
}

/// Opens a font list, types the whole name and presses Enter, as a user does.
fn pick_font(page: &mut Page, list: &str, name: &str) {
    page.click(list);
    page.typed(name);
    page.press(rune::Key::Enter, rune::Mods::default());
}

#[test]
fn settings_switches_theme_mode_and_font_live_and_persists() {
    let mut page = Page::scene("settings", true);
    assert_eq!(page.rt.state.dash.settings.theme, ThemeChoice::NightAscent);
    assert_eq!(page.rt.state.dash.settings.fonts, FontPrefs::default());
    assert_eq!(
        page.get("rail").unwrap().fill.hex(),
        tone_for(ThemeChoice::NightAscent, true).panel.hex()
    );

    page.click("palette-gruvbox");
    assert_eq!(page.rt.state.dash.settings.theme, ThemeChoice::Gruvbox);
    assert_eq!(
        page.get("rail").unwrap().fill.hex(),
        tone_for(ThemeChoice::Gruvbox, true).panel.hex()
    );

    page.click("theme-light");
    assert_eq!(page.rt.state.dash.settings.dark, Some(false));
    assert_eq!(
        page.get("rail").unwrap().fill.hex(),
        tone_for(ThemeChoice::Gruvbox, false).panel.hex()
    );

    page.click("palette-kanagawa");
    assert_eq!(page.rt.state.dash.settings.theme, ThemeChoice::Kanagawa);
    assert_eq!(
        page.get("rail").unwrap().fill.hex(),
        tone_for(ThemeChoice::Kanagawa, false).panel.hex()
    );
    assert!(
        page.under("palette-kanagawa").contains("Lotus"),
        "{}",
        page.under("palette-kanagawa")
    );

    pick_font(&mut page, "font-text", "Inter");
    pick_font(&mut page, "font-data", "JetBrains Mono");
    let picked = FontPrefs::new("Inter", "JetBrains Mono");
    assert_eq!(page.rt.state.dash.settings.fonts, picked);
    assert_eq!(
        family_of(&page, "font-sample-text").as_deref(),
        Some("Inter"),
        "the text font did not change live"
    );
    assert_eq!(
        family_of(&page, "font-sample-data").as_deref(),
        Some("JetBrains Mono"),
        "the data font did not change live"
    );

    let settings = page.rt.state.dash.settings.clone();
    assert_eq!(
        (settings.theme, settings.dark, &settings.fonts),
        (ThemeChoice::Kanagawa, Some(false), &picked)
    );
    let encoded = serde_json::to_string(&settings).unwrap();
    let decoded: xtstack_core::store::Settings = serde_json::from_str(&encoded).unwrap();
    assert_eq!(
        (decoded.theme, decoded.dark, &decoded.fonts),
        (ThemeChoice::Kanagawa, Some(false), &picked)
    );

    let mut next = App::empty(Mode::Live);
    next.restore(Stored {
        settings: settings.clone(),
        ..Stored::default()
    });
    assert_eq!(
        (
            next.dash.settings.theme,
            &next.dash.settings.fonts,
            next.theme
        ),
        (ThemeChoice::Kanagawa, &picked, Some(false))
    );

    let mut reopened = Page::scene("work", true);
    reopened.rt.update(move |s, _| {
        s.restore(Stored {
            settings,
            ..Stored::default()
        })
    });
    reopened.settle();
    assert_eq!(
        reopened.get("rail").unwrap().fill.hex(),
        tone_for(ThemeChoice::Kanagawa, false).panel.hex(),
        "the saved palette/mode did not reach the screen"
    );
    assert_eq!(
        family_of(&reopened, "screen-title").as_deref(),
        Some("Inter"),
        "the saved display font did not reach the screen"
    );
    assert_eq!(
        family_of(&reopened, "work-meta").as_deref(),
        Some("JetBrains Mono"),
        "the saved data font did not reach the screen"
    );
    let (sans, mono) = reopened.rt.font_families();
    assert!(
        sans.starts_with("\"Inter\"") && mono.starts_with("\"JetBrains Mono\""),
        "the saved font should reach Rune's default slots as well: {sans} / {mono}"
    );
}

#[test]
fn picking_a_palette_does_not_lock_the_system_mode() {
    let mut page = Page::scene("settings", false);
    assert!(
        page.rt.state.theme.is_none(),
        "a fresh install follows the system mode"
    );
    page.click("palette-gruvbox");
    assert_eq!(page.rt.state.dash.settings.theme, ThemeChoice::Gruvbox);
    assert!(
        page.rt.state.dash.settings.dark.is_none(),
        "picking colours should keep following the system mode"
    );
    assert_eq!(
        page.get("rail").unwrap().fill.hex(),
        tone_for(ThemeChoice::Gruvbox, false).panel.hex()
    );
}

#[test]
fn picked_fonts_resolve_to_their_faces_and_fit_the_screens() {
    let cases = [
        (
            FontPrefs::default(),
            ThemeChoice::NightAscent,
            true,
            Some((
                "Saira Thin",
                "Host Grotesk Light",
                "Martian Mono SemiExpanded",
            )),
        ),
        (
            FontPrefs::new("Inter", "JetBrains Mono"),
            ThemeChoice::Gruvbox,
            true,
            Some(("Inter", "Inter", "JetBrains Mono")),
        ),
        (
            FontPrefs::new("IBM Plex Sans", "IBM Plex Mono"),
            ThemeChoice::Kanagawa,
            false,
            Some(("IBM Plex Sans", "IBM Plex Sans", "IBM Plex Mono")),
        ),
        (
            FontPrefs::new(FontPrefs::SYSTEM_TEXT, FontPrefs::SYSTEM_DATA),
            ThemeChoice::Catppuccin,
            true,
            None,
        ),
    ];
    for (font, theme, dark, expected) in cases {
        let mut page = Page::scene("work", dark);
        let fonts = font.clone();
        page.rt.update(move |s, _| {
            s.dash.settings.fonts = fonts;
            s.dash.settings.theme = theme;
        });
        page.settle();
        let (display, body, data) = (
            family_of(&page, "screen-title"),
            text_family(&page, "Filter"),
            family_of(&page, "work-meta"),
        );
        if let Some((display_name, body_name, data_name)) = expected {
            assert_eq!(
                display.as_deref(),
                Some(display_name),
                "{font:?}: display family"
            );
            assert_eq!(body.as_deref(), Some(body_name), "{font:?}: body family");
            assert_eq!(data.as_deref(), Some(data_name), "{font:?}: data family");
        } else {
            assert!(
                display.as_deref().is_some_and(|f| !f.is_empty()),
                "System: no display family resolved"
            );
            assert!(
                body.as_deref().is_some_and(|f| !f.is_empty()),
                "System: no body family resolved"
            );
            assert!(
                data.as_deref().is_some_and(|f| !f.is_empty()),
                "System: no data family resolved"
            );
            assert_ne!(
                display.as_deref(),
                Some("Saira Thin"),
                "System should not fall back to the bundled display face"
            );
        }
        for scene in [
            "home",
            "work-selected",
            "work-missing",
            "sprint",
            "sprint-taskboard",
            "query-results",
            "inbox",
            "pr-overview",
            "review-changes",
            "settings",
            "accounts",
            "create",
        ] {
            let mut view = Page::scene(scene, dark);
            let fonts = font.clone();
            view.rt.update(move |s, _| {
                s.dash.settings.fonts = fonts;
                s.dash.settings.theme = theme;
            });
            view.settle();
            assert!(
                view.overflows().is_empty(),
                "{font:?} {scene} at 1440x900: {:?}",
                view.overflows()
            );
        }
        for scene in [
            "work-selected",
            "sprint",
            "query-results",
            "settings",
            "home",
        ] {
            let mut view = Page::scene_at(scene, dark, (1100.0, 640.0));
            view.set_scale(125);
            let fonts = font.clone();
            view.rt.update(move |s, _| {
                s.dash.settings.fonts = fonts;
                s.dash.settings.theme = theme;
            });
            view.settle();
            assert!(
                view.overflows().is_empty(),
                "{font:?} {scene} at 1100x640 125%: {:?}",
                view.overflows()
            );
        }
    }
}

#[test]
fn every_installed_family_is_offered_and_can_be_picked() {
    let offered = font_options();
    for family in rune::text::installed_families() {
        assert!(
            offered.iter().any(|o| o.name == family.name()),
            "{} is installed but not offered",
            family.name()
        );
    }
    // The first, middle and last installed families stand for the rest.
    let installed: Vec<&str> = rune::text::installed_families()
        .iter()
        .map(|f| f.name())
        .collect();
    let some = [0, installed.len() / 2, installed.len().saturating_sub(1)];
    for name in some.into_iter().filter_map(|i| installed.get(i)) {
        for (list, data) in [("font-text", false), ("font-data", true)] {
            let mut page = Page::scene("settings", true);
            pick_font(&mut page, list, name);
            let fonts = &page.rt.state.dash.settings.fonts;
            let kept = if data { &fonts.data } else { &fonts.text };
            assert_eq!(kept.as_deref(), Some(*name), "{list}");
            assert!(page.under(list).contains(name), "{}", page.under(list));
            assert!(!page.has(&format!("{list}-missing")));
        }
    }
}

#[test]
fn a_family_that_is_gone_shows_the_default_face_and_says_so() {
    let mut page = Page::scene("settings", true);
    page.rt.update(|s, _| {
        s.dash.settings.fonts = FontPrefs::new("No Such, Family", "No \"Such\" Mono");
    });
    page.settle();
    assert!(page.under("font-text-missing").contains("not installed"));
    assert!(page.under("font-data-missing").contains("not installed"));
    assert_eq!(
        family_of(&page, "font-sample-text").as_deref(),
        Some("Host Grotesk Light")
    );
    assert_eq!(
        family_of(&page, "font-sample-data").as_deref(),
        Some("Martian Mono SemiExpanded")
    );
    assert!(page.overflows().is_empty(), "{:?}", page.overflows());
}

#[test]
fn escape_closes_the_font_list_before_the_dialog() {
    let mut page = Page::scene("settings", true);
    page.click("font-text");
    assert!(page.rt.state.font_picks[0].is_open());
    page.press(rune::Key::Escape, rune::Mods::default());
    assert!(!page.rt.state.font_picks[0].is_open() && page.has("settings-body"));
    page.press(rune::Key::Escape, rune::Mods::default());
    assert!(!page.has("settings-body"));
}

#[test]
fn each_theme_has_a_picture_in_its_own_colours_and_the_mode_stands_apart() {
    for dark in [true, false] {
        let page = Page::scene("settings", dark);
        let all = page.all();
        for theme in ThemeChoice::ALL {
            let card = page.get(&format!("palette-{}", theme.key())).unwrap();
            let own = tone_for(theme, dark);
            for (name, color) in [
                ("canvas", own.canvas),
                ("panel", own.panel),
                ("marker", own.marker),
                ("fill", own.fill),
            ] {
                assert!(
                    all.iter()
                        .any(|e| e.path.starts_with(&card.path) && e.fill.hex() == color.hex()),
                    "{theme:?} dark={dark}: the picture has no {name}"
                );
            }
        }
        let themes = page.get("settings-theme").unwrap().path;
        for mode in ["theme-dark", "theme-light"] {
            assert!(!page.get(mode).unwrap().path.starts_with(&themes), "{mode}");
        }
    }
}

#[test]
fn the_settings_dialog_is_large_and_fits_the_smallest_window() {
    let page = Page::scene("settings", true);
    assert_eq!(page.get("settings-dialog").unwrap().rect[2], 1120.0);
    for percent in [100, 125] {
        let mut page = Page::scene_at("settings", true, (1100.0, 640.0));
        page.set_scale(percent);
        let [x, y, w, h] = page.get("settings-dialog").unwrap().rect;
        assert!(
            x >= 0.0 && y >= 0.0 && x + w <= 1100.5 && y + h <= 640.5,
            "{percent}%: {:?}",
            [x, y, w, h]
        );
        assert!(page.overflows().is_empty(), "{:?}", page.overflows());
    }
}

#[test]
fn settings_show_a_whole_focus_ring_only_for_the_keyboard() {
    let mut page = Page::scene("work", true);
    page.click("settings-open");
    let focused = page.focused().expect("focus moves into Settings");
    assert_eq!(focused.key.as_deref(), Some("theme-dark"));
    assert!(!focused.focus_visible, "a click must not draw the ring");

    let mut page = Page::scene("work", true);
    page.rt.update(|_, tx| tx.focus("settings-open", true));
    page.settle();
    page.press(rune::Key::Enter, rune::Mods::default());
    if !page.has("settings-body") {
        page.press(rune::Key::Text(" ".into()), rune::Mods::default());
    }
    let focused = page.focused().expect("focus moves into Settings");
    assert_eq!(focused.key.as_deref(), Some("theme-dark"));
    assert!(focused.focus_visible, "the keyboard needs the ring");
    // 2px wide at 3px offset, inside the scroll area that starts with the body.
    let body = page.get("settings-body").unwrap().rect;
    assert!(focused.rect[1] - 5.0 >= body[1], "the ring is cut off");
    let next = page.get("theme-light").unwrap().rect;
    assert!(focused.rect[0] + focused.rect[2] + 5.0 < next[0] - 2.0);
}
