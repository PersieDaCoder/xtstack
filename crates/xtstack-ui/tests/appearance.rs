mod support;

use std::collections::BTreeMap;

use support::Page;
use xtstack_core::store::{FontChoice, ThemeChoice};
use xtstack_ui::app::{App, Mode, Stored};
use xtstack_ui::theme::{contrast, diff_grounds_for, over, tone_for};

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

#[test]
fn settings_switches_theme_mode_and_font_live_and_persists() {
    let mut page = Page::scene("settings", true);
    assert_eq!(page.rt.state.dash.settings.theme, ThemeChoice::NightAscent);
    assert_eq!(page.rt.state.dash.settings.font, FontChoice::Host);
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
        page.under("theme-light").to_lowercase().contains("lotus"),
        "{}",
        page.under("theme-light")
    );
    assert!(
        page.under("theme-dark").to_lowercase().contains("wave"),
        "{}",
        page.under("theme-dark")
    );

    page.click("font-inter");
    assert_eq!(page.rt.state.dash.settings.font, FontChoice::Inter);
    assert_eq!(
        family_of(&page, "font-detail").as_deref(),
        Some("Inter"),
        "the body font did not change live"
    );
    assert!(
        page.under("font-detail").contains("JetBrains Mono"),
        "{}",
        page.under("font-detail")
    );
    for (choice, expected) in [
        (FontChoice::IbmPlex, Some("IBM Plex Sans")),
        (FontChoice::System, None),
        (FontChoice::Host, Some("Host Grotesk Light")),
        (FontChoice::Inter, Some("Inter")),
    ] {
        page.click(&format!("font-{}", choice.key()));
        assert_eq!(page.rt.state.dash.settings.font, choice);
        let resolved = family_of(&page, "font-detail");
        if let Some(name) = expected {
            assert_eq!(
                resolved.as_deref(),
                Some(name),
                "{choice:?}: live body face"
            );
        } else {
            assert!(
                resolved.as_deref().is_some_and(|name| !name.is_empty()),
                "System: no live body face"
            );
            assert_ne!(
                resolved.as_deref(),
                Some("Host Grotesk Light"),
                "System should leave the bundled body face"
            );
        }
    }

    let settings = page.rt.state.dash.settings.clone();
    assert_eq!(
        (settings.theme, settings.dark, settings.font),
        (ThemeChoice::Kanagawa, Some(false), FontChoice::Inter)
    );
    let encoded = serde_json::to_string(&settings).unwrap();
    let decoded: xtstack_core::store::Settings = serde_json::from_str(&encoded).unwrap();
    assert_eq!(
        (decoded.theme, decoded.dark, decoded.font),
        (ThemeChoice::Kanagawa, Some(false), FontChoice::Inter)
    );

    let mut next = App::empty(Mode::Live);
    next.restore(Stored {
        settings: settings.clone(),
        ..Stored::default()
    });
    assert_eq!(
        (
            next.dash.settings.theme,
            next.dash.settings.font,
            next.theme
        ),
        (ThemeChoice::Kanagawa, FontChoice::Inter, Some(false))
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
    assert_eq!(
        reopened.rt.font_families(),
        ("Inter", "JetBrains Mono"),
        "the saved font should reach Rune's default slots as well"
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
fn font_presets_resolve_to_their_faces_and_fit_the_screens() {
    let cases = [
        (
            FontChoice::Host,
            ThemeChoice::NightAscent,
            true,
            Some((
                "Saira Thin",
                "Host Grotesk Light",
                "Martian Mono SemiExpanded",
            )),
        ),
        (
            FontChoice::Inter,
            ThemeChoice::Gruvbox,
            true,
            Some(("Inter", "Inter", "JetBrains Mono")),
        ),
        (
            FontChoice::IbmPlex,
            ThemeChoice::Kanagawa,
            false,
            Some(("IBM Plex Sans", "IBM Plex Sans", "IBM Plex Mono")),
        ),
        (FontChoice::System, ThemeChoice::Catppuccin, true, None),
    ];
    for (font, theme, dark, expected) in cases {
        let mut page = Page::scene("work", dark);
        page.rt.update(move |s, _| {
            s.dash.settings.font = font;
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
            view.rt.update(move |s, _| {
                s.dash.settings.font = font;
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
            view.rt.update(move |s, _| {
                s.dash.settings.font = font;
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
