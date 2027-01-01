//! The style, the text, the rows and the surfaces of the Components screen.

use std::collections::HashMap;

use rune::{Color, El, TextStyle, Tx, col, el, icon, row};
use xtstack_core::connectors::provider::Provider;
use xtstack_core::storage::saved_settings::ThemeChoice;
use xtstack_kit::badges::tag;
use xtstack_kit::base::Kit;
use xtstack_kit::controls::{Look, callout, card, label, note, pill, screen_title, section_title, value, words};
use xtstack_kit::icons;
use xtstack_kit::prose::prose;
use xtstack_kit::rows::{NavRow, key_line, locked_row, nav_group, nav_row, press_row, ruled_row, step_list};
use xtstack_kit::surfaces::{
    card_rows, dialog, dialog_body, dialog_foot, dot_grid, empty, list_section, panel, section_card, selection_bar, settings_section, toast,
};
use xtstack_kit::theme::{Role, corner, space, tone};
use xtstack_kit::theme_cards::{theme_card, theme_picture};
use xtstack_kit::type_styles::{self, avatar_text, body_small_style, body_style, code_style, font_sample_style};

use crate::app::App;
use crate::demo::components_view::{line, part, stack, wide};

/// Four theme cards share one row from this width.
const FOUR_CARDS_W: f32 = 760.0;

type Style = (&'static str, fn() -> TextStyle);

const STYLES: &[Style] = &[
    ("type_styles::panel_title_style", type_styles::panel_title_style),
    ("type_styles::pr_route_style", type_styles::pr_route_style),
    ("type_styles::pr_route_narrow_style", type_styles::pr_route_narrow_style),
    ("type_styles::pr_title_style", type_styles::pr_title_style),
    ("type_styles::pr_title_narrow_style", type_styles::pr_title_narrow_style),
    ("type_styles::section_title_style", type_styles::section_title_style),
    ("type_styles::item_title_style", type_styles::item_title_style),
    ("type_styles::screen_title_style", type_styles::screen_title_style),
    ("type_styles::screen_title_narrow_style", type_styles::screen_title_narrow_style),
    ("type_styles::body_style", type_styles::body_style),
    ("type_styles::body_medium_style", type_styles::body_medium_style),
    ("type_styles::body_semibold_style", type_styles::body_semibold_style),
    ("type_styles::body_long_style", type_styles::body_long_style),
    ("type_styles::body_long_medium_style", type_styles::body_long_medium_style),
    ("type_styles::body_small_style", type_styles::body_small_style),
    ("type_styles::body_small_medium_style", type_styles::body_small_medium_style),
    ("type_styles::field_style", type_styles::field_style),
    ("type_styles::label_style", type_styles::label_style),
    ("type_styles::button_style", type_styles::button_style),
    ("type_styles::data_style", type_styles::data_style),
    ("type_styles::code_style", type_styles::code_style),
    ("type_styles::search_style", type_styles::search_style),
    ("type_styles::heading_style", type_styles::heading_style),
    ("type_styles::figure_big_style", type_styles::figure_big_style),
    ("type_styles::figure_style", type_styles::figure_style),
    ("type_styles::figure_small_style", type_styles::figure_small_style),
];

const MARKDOWN: &str = "## Goal\n\nShow the **newest** entry first. See [the plan](https://example.com/plan).\n\n- Sort by date\n- Keep the `filter`\n\n> The order stays after a save.\n\n| Role | Can edit |\n| --- | --- |\n| Admin | Yes |\n| Teacher | Own rows |\n\n```rust\nlet limit = 200;\n```";

fn swatch(k: &Kit, name: &'static str, color: Color) -> El {
    let t = tone(k.dark);
    col().w(84.0).gap(space::XS).child(el().w_full().h(36.0).radius(corner::ROW).fill(color).border(1.0, t.outline)).child(words(
        name,
        body_small_style(),
        t.second,
    ))
}

pub(super) fn style(s: &App, k: &Kit, room: f32) -> Vec<El> {
    let t = tone(k.dark);
    let now = s.dash.settings.theme;
    let colours = [
        ("canvas", t.canvas),
        ("panel", t.panel),
        ("lift", t.lift),
        ("chosen", t.chosen),
        ("ink", t.ink),
        ("second", t.second),
        ("hairline", t.hairline),
        ("outline", t.outline),
        ("fill", t.fill),
        ("marker", t.marker),
        ("active", t.active),
        ("danger", t.danger),
        ("code", t.code),
    ];
    let corners = [("MARK", corner::MARK), ("CHIP", corner::CHIP), ("ROW", corner::ROW), ("CARD", corner::CARD), ("PILL", corner::PILL)];
    let steps = [
        ("XXS", space::XXS),
        ("XS", space::XS),
        ("SM", space::SM),
        ("MD", space::MD),
        ("DENSE", space::DENSE),
        ("LG", space::LG),
        ("CARD", space::CARD),
        ("XL", space::XL),
        ("XXL", space::XXL),
        ("XXXL", space::XXXL),
        ("HUGE", space::HUGE),
    ];
    let cards = ThemeChoice::ALL.chunks(if room >= FOUR_CARDS_W { 4 } else { 2 }).map(|some| {
        row()
            .w_full()
            .gap(space::XL)
            .items_start()
            .children(some.iter().map(|&choice| theme_card(k, choice, choice == now, move |s: &mut App, _| s.set_palette(choice))))
    });
    vec![
        part(k, &["theme::tone"], "The colours of the current theme and mode.", line(colours.map(|(name, color)| swatch(k, name, color)))),
        part(
            k,
            &["theme::Role"],
            "One hue for each kind of news. The tint, the stroke and the label belong together.",
            line(Role::ALL.map(|role| tag(k, role, format!("{role:?}")))),
        ),
        part(
            k,
            &["theme::corner"],
            "The corner of each kind of box.",
            line(corners.map(|(name, radius)| {
                el().size(72.0, 36.0).center().radius(radius).border(1.0, t.outline).child(words(name, body_small_style(), t.second))
            })),
        ),
        part(
            k,
            &["theme::space"],
            "The steps between and inside components.",
            stack(steps.map(|(name, size)| {
                row()
                    .gap(space::LG)
                    .items_center()
                    .child(words(name, code_style(), t.second).w(56.0))
                    .child(el().size(size, 8.0).fill(t.active))
                    .child(words(format!("{size}"), code_style(), t.ink))
            })),
        ),
        wide(
            k,
            &["theme_cards::theme_card"],
            "Pick a theme. The picture shows it in the current mode.",
            col().w_full().gap(space::XL).children(cards),
        ),
        part(
            k,
            &["theme_cards::theme_picture"],
            "Only the picture, here in the other mode.",
            row().w(200.0).child(theme_picture(now, !k.dark)),
        ),
    ]
}

pub(super) fn text(k: &Kit) -> Vec<El> {
    let t = tone(k.dark);
    let mut out = vec![
        part(
            k,
            &["controls::screen_title", "controls::section_title", "controls::label"],
            "The heads of a screen, a section and a field.",
            stack([screen_title("Screen title", t.ink), section_title("Section title", t.ink), label("Label", t.second)]),
        ),
        part(
            k,
            &["controls::words", "controls::note", "controls::value"],
            "Plain text, a hint that wraps, and the value of a field.",
            stack([
                words("Words in any style and colour", body_style(), t.ink),
                note(k, "A note explains one thing in a quiet colour."),
                value("A value that breaks anywhere: https://example.com/a/very/long/address", code_style(), t.ink),
            ]),
        ),
        wide(
            k,
            &["prose::prose"],
            "Markdown as reading text, with links, lists, quotes, tables and code.",
            prose(k, MARKDOWN.into(), body_style(), HashMap::new(), |s: &mut App, url, _: &mut Tx| s.showcase.press(url)),
        ),
    ];
    out.extend(STYLES.iter().map(|(name, font)| part(k, &[name], "", words("Room picker 1042", font(), t.ink))));
    out.push(part(k, &["type_styles::avatar_text"], "The initials in an avatar of this size.", words("AD", avatar_text(28.0), t.ink)));
    out.push(part(
        k,
        &["type_styles::font_sample_style"],
        "A font in its own letters, for the font list.",
        words("Aa Bb 123", font_sample_style("IBM Plex Sans"), t.ink),
    ));
    out
}

fn nav(k: &Kit, key: &str, name: &str, mark: &'static rune::Icon, on: bool, fact: Option<&str>) -> El {
    let t = tone(k.dark);
    let entry = NavRow {
        key: format!("nav-{key}"),
        open: true,
        on,
        mark: icon(mark, 18.0).color(if on { t.ink } else { t.second }),
        name: name.into(),
        label: name.into(),
        help: format!("{name}: an example row"),
        fact: fact.map(str::to_owned),
        mono: false,
        badge: fact.is_some_and(|fact| fact.contains("you")),
    };
    let name = name.to_owned();
    nav_row(k, entry, move |s: &mut App, _| s.showcase.press(name.as_str()))
}

pub(super) fn rows(_: &App, k: &Kit) -> Vec<El> {
    let t = tone(k.dark);
    let example = vec![
        nav(k, "inbox", "Inbox", &icons::PRS, true, Some("4")),
        nav(k, "plan", "Plan the week", &icons::SPRINT, false, Some("needs you")),
        nav(k, "service", "acme/rocket", icons::service_mark(Provider::GitHub), false, None),
    ];
    let pressed = |name: &'static str| {
        let shell = row().key(format!("press-{name}")).min_h(44.0).items_center().child(words(name, body_style(), t.ink));
        press_row(k, shell, name.to_owned(), move |s: &mut App, _: &mut Tx| s.showcase.press(name))
    };
    let ruled = |name: &'static str, about: &'static str| {
        ruled_row(k, format!("ruled-{name}"), format!("{name} {about}"))
            .on_press(move |s: &mut App| s.showcase.press(name))
            .child(words(name, body_style(), t.ink))
            .child(words(about, body_small_style(), t.second))
    };
    vec![
        part(
            k,
            &["rows::nav_row", "rows::nav_group"],
            "Rows of the sidebar under the name of their group.",
            col().w(240.0).children(nav_group(k, "Examples", example)),
        ),
        part(
            k,
            &["rows::press_row"],
            "A row of a list in a card. A press or Enter opens it.",
            card(k).child(pressed("Show the newest entry first")).child(pressed("Plan the week")),
        ),
        part(
            k,
            &["rows::ruled_row"],
            "A flat row with two lines and no box.",
            col().w_full().child(ruled("Alex Demo", "approved")).child(ruled("Robin Demo", "waits for the author")),
        ),
        part(
            k,
            &["rows::locked_row"],
            "A setting that cannot change.",
            locked_row(k, "locked-row".into(), "Title", "Each table needs its title"),
        ),
        part(
            k,
            &["rows::step_list"],
            "The steps of a flow. This one is at step 2.",
            row().h(160.0).child(step_list(k, "step-list", ["Service", "Token", "Projects"], 1)),
        ),
        part(
            k,
            &["rows::key_line"],
            "Keys and what they do.",
            col().w_full().gap(space::SM).child(key_line(k, &["Esc"], "Close the window")).child(key_line(
                k,
                &["Shift", "T"],
                "Show the threads",
            )),
        ),
    ]
}

pub(super) fn surfaces(s: &App, k: &Kit, layer: &mut Vec<El>) -> Vec<El> {
    let t = tone(k.dark);
    let padded = |text: &'static str| row().w_full().px(space::LG).py(space::DENSE).child(words(text, body_style(), t.ink));
    let close = |s: &mut App| s.showcase.dialog = false;
    if s.showcase.dialog {
        let foot = dialog_foot()
            .child(pill(k, "Cancel", Look::Quiet).on_press(close).build(k).key("components-dialog-cancel"))
            .child(pill(k, "Save", Look::Primary).on_press(close).build(k).key("components-dialog-save").autofocus());
        dialog("components-dialog", "Example dialog", 480.0)
            .child(
                dialog_body("components-dialog-body")
                    .child(note(k, "A dialog takes the height of its content and scrolls when it is too long.")),
            )
            .footer(foot)
            .on_close(close)
            .build(k, layer);
    }
    let undo = pill(k, "Undo", Look::Quiet).on_press(|s: &mut App| s.showcase.press("Undo")).build(k).key("toast-undo");
    let message = |role: Role, title: &'static str, text: &'static str| {
        callout(k, role).child(words(title, body_style(), t.ink)).child(words(text, body_style(), t.ink).wrap())
    };
    vec![
        part(k, &["controls::card"], "A panel that clips its content to its corners.", card(k).child(padded("The content of a card"))),
        part(
            k,
            &["surfaces::section_card", "surfaces::card_rows"],
            "A card with a head, a count and rows with a hairline between them.",
            section_card(
                k,
                "Reviewers",
                Some(2),
                "section-card",
                Vec::new(),
                card_rows(k, vec![padded("Alex Demo"), padded("Robin Demo")]),
            ),
        ),
        part(k, &["surfaces::panel"], "A card of Home.", panel(k, "panel", "Waits for you", 3).child(padded("Review the room picker"))),
        part(
            k,
            &["surfaces::list_section"],
            "The head of a list without a card.",
            list_section(k, "Linked work", Some("2".into()), "list-section").child(words("1042 Room picker", body_style(), t.ink)),
        ),
        wide(
            k,
            &["surfaces::settings_section"],
            "A group of settings: its name on the left, its controls on the right.",
            settings_section(k, "settings-section", "Density", "The height of each row.", words("The controls", body_style(), t.ink)),
        ),
        part(
            k,
            &["controls::callout"],
            "A message that needs attention.",
            col()
                .w_full()
                .gap(space::MD)
                .child(message(Role::Blue, "For your information", "The list shows the last 30 days."))
                .child(message(Role::Red, "The change was not sent", "Another person changed this item.")),
        ),
        part(
            k,
            &["surfaces::toast"],
            "A short message about what the app did.",
            toast(k, "components-toast", "The item was updated.", Some(undo), |s: &mut App, _: &mut Tx| {
                s.showcase.press("Close the message")
            }),
        ),
        wide(
            k,
            &["surfaces::selection_bar"],
            "The bar below a list with checked rows.",
            selection_bar(k, "components-selection", 2, "Press X to select more", |s: &mut App| s.showcase.press("Clear")),
        ),
        part(
            k,
            &["surfaces::empty"],
            "What a list shows when it has nothing.",
            col().w_full().h(120.0).child(empty(k, "No work items", "Change the filter to see more.")),
        ),
        part(
            k,
            &["surfaces::dialog", "surfaces::dialog_body", "surfaces::dialog_foot"],
            "A dialog with its padded body and its buttons.",
            pill(k, "Open the dialog", Look::Outline)
                .on_press(|s: &mut App| s.showcase.dialog = true)
                .build(k)
                .key("components-dialog-open"),
        ),
        part(k, &["surfaces::dot_grid"], "The dots behind a canvas.", dot_grid(k).w_full().h(96.0)),
    ]
}
