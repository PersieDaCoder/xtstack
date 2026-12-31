mod support;

use support::Page;
use xtstack_ui::app::{App, Mode, Stored};

#[test]
fn settings_start_at_100_percent_with_the_sidebar_open_and_switch_theme() {
    let app = App::demo();
    assert_eq!(app.scale(), 100);
    assert_eq!(app.rail_w(1440.0), 240.0);
    assert!(app.dash.settings.sidebar_open);
    assert!(app.theme.is_none(), "a fresh install follows the system theme until one is chosen");

    let mut page = Page::demo();
    assert_eq!(page.get("rail").unwrap().rect[2], 240.0);
    page.click("settings-open");
    assert!(page.has("theme-dark") && page.has("theme-light"));
    page.click("theme-light");
    assert_eq!(page.rt.state.theme, Some(false));
    assert_eq!(page.rt.state.dash.settings.dark, Some(false));
    assert!(page.has("settings-body"));
    page.click("theme-dark");
    assert_eq!(page.rt.state.theme, Some(true));
    assert_eq!(page.rt.state.dash.settings.dark, Some(true));

    let mut next = App::empty(Mode::Live);
    next.restore(Stored { settings: page.rt.state.dash.settings.clone(), ..Stored::default() });
    assert_eq!(next.theme, Some(true));
    assert_eq!(next.scale(), 100);
    assert!(next.dash.settings.sidebar_open);

    let mut narrow = App::demo();
    narrow.set_scale(80);
    narrow.toggle_sidebar();
    assert_eq!((narrow.scale(), narrow.rail_w(1440.0)), (80, 48.0));
    assert!(!narrow.dash.settings.sidebar_open);
}
