//! The Components screen of the demo: every component of `xtstack-kit`, live, with its name in the
//! package. `tests/components_screen_tests.rs` fails when a component of the package is not here.

use rune::{El, ScrollSpec, Tx, col, row};
use xtstack_kit::base::Kit;
use xtstack_kit::controls::{page_tab, screen_title, segmented, words};
use xtstack_kit::surfaces::{card_rows, section_card};
use xtstack_kit::theme::{space, tone};
use xtstack_kit::type_styles::{body_small_style, body_style, code_style};

use crate::app::App;
use crate::demo::components_state::Group;
use crate::demo::{component_controls, component_data, component_surfaces};

const NAME_W: f32 = 284.0;
/// What the padding of the page and of a card takes from the width.
const INSETS: f32 = 2.0 * (space::XL + space::LG) + 2.0;

/// The names of the components that one example shows, and what they are for.
fn names(k: &Kit, names: &[&str], what: &str) -> El {
    let t = tone(k.dark);
    col()
        .gap(space::XXS)
        .children(names.iter().map(|name| words((*name).to_owned(), code_style(), t.ink).key(format!("part-{name}")).wrap()))
        .child(words(what.to_owned(), body_small_style(), t.second).wrap())
}

/// One example: the names on the left and the live component on the right.
pub(super) fn part(k: &Kit, shows: &[&str], what: &str, live: El) -> El {
    row()
        .w_full()
        .px(space::LG)
        .py(space::LG)
        .gap(space::XXL)
        .items_start()
        .child(names(k, shows, what).w(NAME_W))
        .child(col().w(0.0).grow(1.0).min_w(0.0).items_start().child(live))
}

/// An example that needs the full width: the names are above the component.
pub(super) fn wide(k: &Kit, shows: &[&str], what: &str, live: El) -> El {
    col().w_full().px(space::LG).py(space::LG).gap(space::LG).child(names(k, shows, what)).child(live)
}

/// Components side by side that wrap when the row is full.
pub(super) fn line(parts: impl IntoIterator<Item = El>) -> El {
    row().w_full().gap(space::LG).items_center().flex_wrap().children(parts)
}

/// Components below each other.
pub(super) fn stack(parts: impl IntoIterator<Item = El>) -> El {
    col().w_full().gap(space::MD).items_start().children(parts)
}

pub fn view(s: &App, k: &Kit, width: f32, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let at = s.showcase.group;
    let room = width - INSETS;
    let parts = match at {
        Group::Style => component_surfaces::style(s, k, room),
        Group::Text => component_surfaces::text(k),
        Group::Buttons => component_controls::buttons(s, k),
        Group::Marks => component_controls::marks(s, k),
        Group::Forms => component_controls::forms(s, k),
        Group::Menus => component_controls::menus(s, k, layer),
        Group::Rows => component_surfaces::rows(s, k),
        Group::Surfaces => component_surfaces::surfaces(s, k, layer),
        Group::Tables => component_data::tables(s, k),
        Group::Files => component_data::files(s, k),
        Group::Panes => component_data::panes(s, k, room),
        Group::Canvas => component_data::canvas(s, k, room),
        Group::Icons => component_data::icons(k),
    };
    let last = s.showcase.last.as_ref().map(|name| format!("Pressed: {name}"));
    let head = row()
        .w_full()
        .h(56.0)
        .px(space::XL)
        .gap(space::LG)
        .items_center()
        .child(screen_title("Components", t.ink).key("screen-title").role("heading"))
        .child(
            words(last.unwrap_or_else(|| "xtstack-kit".into()), body_style(), t.second)
                .key("components-last")
                .w(0.0)
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        )
        .child(segmented(
            k,
            "components-mode",
            &[("Dark", "components-dark"), ("Light", "components-light")],
            usize::from(!k.dark),
            Some(140.0),
            |s: &mut App, at, tx: &mut Tx| s.set_theme(at == 0, tx),
        ));
    let tabs =
        row().w_full().px(space::XL).pb(space::LG).gap(space::XS).flex_wrap().role("tablist").label("Groups of components").children(
            Group::ALL.map(|group| {
                page_tab(k, group.key(), group.name(), None, group == at).on_press(move |s: &mut App| {
                    s.open_menu = None;
                    s.showcase.group = group;
                })
            }),
        );
    let count = parts.len();
    let body = col()
        // Each group has its own scroll place.
        .key(format!("{}-page", at.key()))
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(space::XL)
        .pb(space::XL)
        .scroll(ScrollSpec { stick_bottom: false })
        .child(section_card(k, at.name(), Some(count), "components-card", Vec::new(), card_rows(k, parts)));
    col().key("components").w_full().grow(1.0).min_h(0.0).child(head).child(tabs).child(body)
}
