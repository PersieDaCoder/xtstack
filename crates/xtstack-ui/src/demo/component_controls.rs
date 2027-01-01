//! The controls of the Components screen: buttons, marks, forms and menus.

use rune::{El, Tx, col, row};
use xtstack_kit::badges::{count_badge, disc_mark, dot_line, icon_line, share_bar, step_bars, tag};
use xtstack_kit::base::{Combobox, ComboboxOption, Kit, Menu, MenuItem, Placement, Popover};
use xtstack_kit::buttons::{
    close_button, format_tool, nav_tool, primary_or_outline, quiet, quiet_action, quiet_danger, quiet_if, small_action,
};
use xtstack_kit::controls::{
    Look, Picker, PrPhase, avatar_at, avatar_fallback, avatar_image, boxed, check_box, chevron, chip, dot, fact, field, icon_pill,
    kind_chip, never_enter, person_avatar, person_avatar_fit, picker, picker_combobox, picker_full, picture, pill, pr_badge, rule,
    segmented, status, status_mark, words,
};
use xtstack_kit::form_controls::{check_control, check_line, menu_trigger, text_area, text_input};
use xtstack_kit::icons;
use xtstack_kit::theme::{Role, space, tone};
use xtstack_kit::type_styles::{body_small_style, body_style};

use crate::app::App;
use crate::demo::components_view::{line, part, stack};

const PEOPLE: [&str; 4] = ["Alex Demo", "Robin Demo", "Sam Sample", "Kim Example"];
const SPRINTS: [&str; 3] = ["Sprint 41", "Sprint 42", "Sprint 43"];

fn note_press(name: &'static str) -> impl Fn(&mut App, &mut Tx) + Clone + 'static {
    move |s: &mut App, _: &mut Tx| s.showcase.press(name)
}

pub(super) fn buttons(s: &App, k: &Kit) -> Vec<El> {
    let code = s.showcase.on.contains("code");
    let looks =
        [("Primary", Look::Primary), ("Outline", Look::Outline), ("Danger", Look::Danger), ("Ghost", Look::Ghost), ("Quiet", Look::Quiet)];
    let pills = looks
        .into_iter()
        .map(|(name, look)| pill(k, name, look).on_press(note_press(name)).build(k).key(format!("pill-{name}")))
        .chain([pill(k, "Disabled", Look::Outline).disabled(true).build(k).key("pill-Disabled")]);
    vec![
        part(k, &["controls::pill"], "A button. The five looks, and one that is disabled.", line(pills)),
        part(
            k,
            &["buttons::primary_or_outline"],
            "Filled while it can act, an outline when it cannot.",
            line([
                primary_or_outline(k, "Can act", true).on_press(note_press("Can act")).build(k).key("act-on"),
                primary_or_outline(k, "Cannot act", false).disabled(true).build(k).key("act-off"),
            ]),
        ),
        part(
            k,
            &["controls::never_enter"],
            "A button that Return does not press, for an action with a high cost.",
            never_enter::<App>(pill(k, "Click only", Look::Danger).on_press(note_press("Click only")).build(k).key("never-enter")),
        ),
        part(
            k,
            &["buttons::quiet", "buttons::quiet_if", "buttons::quiet_danger"],
            "Text actions without an outline.",
            line([
                quiet(k, "quiet-on", "Edit", "Edit the text", note_press("Edit")),
                quiet_if(k, "quiet-off", "Not available", "This action is not available", false, note_press("Not available")),
                quiet_danger(k, "quiet-danger", "Abandon", "Abandon the pull request", note_press("Abandon")),
            ]),
        ),
        part(
            k,
            &["buttons::small_action", "buttons::quiet_action"],
            "Text actions for a tight row.",
            line([
                small_action(k, "Copy", "small-action".into(), "Copy".into(), note_press("Copy")),
                quiet_action(k, "Open").key("quiet-action").on_press(note_press("Open")),
            ]),
        ),
        part(
            k,
            &["buttons::format_tool"],
            "A mark of the text editor, on and off.",
            line([
                format_tool(k, "format-code".into(), "Code", "Code", code, |s: &mut App, _| s.showcase.flip("code")),
                format_tool(k, "format-link".into(), "Link", "Link", !code, |s: &mut App, _| s.showcase.flip("code")),
            ]),
        ),
        part(
            k,
            &["buttons::nav_tool", "controls::icon_pill", "buttons::close_button"],
            "Buttons with only a mark.",
            line([
                nav_tool(k, "nav-tool", &icons::SETTINGS, "Example settings", note_press("Settings")),
                icon_pill(k, &icons::SYNC, "Example sync", "Read the newest data").key("icon-pill").on_press(note_press("Sync")),
                close_button(k, "close-button", "Close the example", note_press("Close")),
            ]),
        ),
        part(
            k,
            &["controls::segmented"],
            "A choice of two or more views.",
            segmented(
                k,
                "segmented",
                &[("Backlog", "segment-backlog"), ("Board", "segment-board"), ("Chart", "segment-chart")],
                s.showcase.segment,
                None,
                |s: &mut App, at, _| s.showcase.segment = at,
            ),
        ),
    ]
}

pub(super) fn marks(s: &App, k: &Kit) -> Vec<El> {
    let t = tone(k.dark);
    let phases = [PrPhase::Active, PrPhase::Draft, PrPhase::AutoComplete, PrPhase::Completed, PrPhase::Abandoned];
    let states = ["New", "Active", "Resolved", "Closed", "Removed"];
    let kinds = ["Bug", "User Story", "Task", "Feature", "Epic", "Issue", "Test Case"];
    let person = |el: El| row().w(160.0).child(el);
    let pictures = s.showcase.picture.iter().flat_map(|image| [avatar_image(image, 28.0), picture(image, 160.0, 90.0, "Example picture")]);
    vec![
        part(
            k,
            &["badges::tag"],
            "One fact in a tinted pill. One hue for each role.",
            line(Role::ALL.map(|role| tag(k, role, format!("{role:?}")))),
        ),
        part(k, &["controls::pr_badge"], "The phase of a pull request.", line(phases.map(|phase| pr_badge(k, phase)))),
        part(k, &["controls::kind_chip"], "The kind of a work item.", line(kinds.map(|kind| kind_chip(k, kind)))),
        part(
            k,
            &["controls::status", "controls::status_mark"],
            "The state of a work item, with and without its name.",
            stack([line(states.map(|state| status(k, state))), line(states.map(|state| status_mark(k, state, 16.0)))]),
        ),
        part(
            k,
            &["controls::chip", "badges::count_badge", "controls::dot", "badges::dot_line", "badges::icon_line"],
            "Small marks for a row.",
            line([
                chip(k, "Chip"),
                count_badge(k.dark, 20.0, "12"),
                dot(t.marker),
                dot_line(t.active, "Approved", t.ink),
                icon_line(&icons::WARNING, "Conflict", body_style(), t.danger),
            ]),
        ),
        part(
            k,
            &["badges::step_bars", "badges::disc_mark", "badges::share_bar"],
            "Progress and results.",
            stack([
                row().w(240.0).child(step_bars(k, 2, 5, t.active)),
                line([disc_mark(Role::Green.solid(), true, 20.0), disc_mark(Role::Red.solid(), false, 20.0)]),
                share_bar(k, "Yes", 7, 9, Role::Green),
                share_bar(k, "No", 2, 9, Role::Red),
            ]),
        ),
        part(
            k,
            &["controls::avatar_at", "controls::avatar_fallback", "controls::person_avatar", "controls::person_avatar_fit"],
            "A person. Without a picture, the initials show.",
            line([
                avatar_at(s, k, PEOPLE[0], 28.0),
                avatar_fallback(k, PEOPLE[1], 22.0),
                person(person_avatar(s, k, PEOPLE[2], body_style(), t.ink, 22.0)),
                person(person_avatar_fit(s, k, "A person with a name that is too long", body_style(), t.ink, 22.0)),
            ]),
        ),
        part(k, &["controls::avatar_image", "controls::picture"], "A picture as a face, and a picture in a text.", line(pictures)),
        part(k, &["controls::rule", "controls::chevron"], "A hairline, and the arrow of a menu.", stack([rule(k), chevron(t.second)])),
    ]
}

pub(super) fn forms(s: &App, k: &Kit) -> Vec<El> {
    let t = tone(k.dark);
    let on = s.showcase.on.contains("check");
    let input =
        text_input(&s.showcase.line, "Title", "Type a title").on_edit(|s: &mut App| &mut s.showcase.line).build(k).key("text-input");
    let area = text_area(&s.showcase.area, "Description", "Type a description", (3, 6))
        .on_edit(|s: &mut App| &mut s.showcase.area)
        .build(k)
        .key("text-area");
    vec![
        part(
            k,
            &["form_controls::text_input", "controls::field"],
            "One line of text in its box. The border is stronger with the focus.",
            field(k, s.showcase.line.focused, input).max_w(420.0),
        ),
        part(
            k,
            &["form_controls::text_area"],
            "A text that grows from 3 to 6 lines.",
            field(k, s.showcase.area.focused, area).max_w(420.0),
        ),
        part(
            k,
            &["controls::boxed"],
            "The box of each field and menu, at rest and active.",
            line([false, true].map(|active| {
                let name = if active { "Active" } else { "At rest" };
                boxed(k, active, row()).h(30.0).px(space::MD).items_center().child(words(name, body_style(), t.ink))
            })),
        ),
        part(
            k,
            &["form_controls::check_line", "form_controls::check_control"],
            "A checkbox with its name, and one that is off limits.",
            stack([
                check_line(k, "check-line", "Show closed items", on, |s: &mut App, _| s.showcase.flip("check")),
                check_control(k, "check-off", "Show the plan", false, "This project has no plan", false, |_: &mut App, _| {}),
            ]),
        ),
        part(
            k,
            &["controls::check_box"],
            "Only the box: on, off and disabled.",
            line([(true, true), (false, true), (true, false), (false, false)].map(|(on, enabled)| check_box(k, on, enabled))),
        ),
        part(
            k,
            &["controls::fact"],
            "One row of a form: a name and a value.",
            col().w_full().child(fact(k, "State", status(k, "Active"))).child(fact(k, "Sprint", words("Sprint 42", body_style(), t.ink))),
        ),
    ]
}

fn choices(s: &App, key: &'static str) -> Picker<App> {
    let now = s.showcase.picked;
    Picker {
        key,
        name: "Sprint",
        caption: SPRINTS[now].into(),
        options: SPRINTS.iter().enumerate().map(|(at, name)| ((*name).to_owned(), at == now)).collect(),
        choose: |s, at| s.showcase.picked = at,
    }
}

fn menu(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    const KEY: &str = "components-menu";
    let t = tone(k.dark);
    let open = s.open_menu == Some(KEY);
    let trigger = menu_trigger(k, KEY, "Actions", open)
        .on_press(|s: &mut App| s.open_menu = if s.open_menu == Some(KEY) { None } else { Some(KEY) })
        .child(words("Actions", body_style(), t.ink))
        .child(chevron(t.second));
    let mut menu = Menu::new("components-menu-list").trigger(trigger).open(open).on_close(|s: &mut App| s.open_menu = None);
    if open {
        for name in ["Copy the link", "Open in the browser", "Delete"] {
            menu = menu.item(MenuItem::new(name).key(format!("components-menu-{name}")).on_select_tx(move |s: &mut App, _: &mut Tx| {
                s.open_menu = None;
                s.showcase.press(name);
            }));
        }
    }
    menu.build(k, layer)
}

fn popover(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    const KEY: &str = "components-popover";
    let t = tone(k.dark);
    let open = s.open_menu == Some(KEY);
    let trigger = menu_trigger(k, KEY, "Details", open)
        .on_press(|s: &mut App| s.open_menu = if s.open_menu == Some(KEY) { None } else { Some(KEY) })
        .child(words("Details", body_style(), t.ink))
        .child(chevron(t.second));
    let mut panel = Popover::new("components-popover-panel")
        .label("Details")
        .trigger(trigger)
        .open(open)
        .placement(Placement::BottomStart)
        .width(280.0)
        .on_close(|s: &mut App| s.open_menu = None);
    if open {
        panel = panel.child(
            col()
                .w_full()
                .gap(space::SM)
                .child(words("Three checks passed", body_style(), t.ink))
                .child(words("The last check ran 4 minutes ago.", body_small_style(), t.second).wrap()),
        );
    }
    panel.build(k, layer)
}

fn person(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let options: Vec<ComboboxOption> = PEOPLE.map(|name| ComboboxOption::new(name, name)).into();
    let caption = s.showcase.person_id.clone().unwrap_or_else(|| "Anyone".into());
    let trigger = menu_trigger(k, "components-person", format!("Person: {caption}"), s.showcase.person.is_open())
        .child(words(caption, body_style(), t.ink))
        .child(chevron(t.second));
    Combobox::new("components-person", &s.showcase.person, &options, |s: &mut App| &mut s.showcase.person)
        .label("Person")
        .search_placeholder("Type a name")
        .empty_message("No person matches")
        .current(s.showcase.person_id.as_deref())
        .trigger(trigger)
        .menu_width(280.0)
        .on_choose(|s: &mut App, id, _: &mut Tx| s.showcase.person_id = Some(id.to_owned()))
        .build(k, layer)
}

pub(super) fn menus(s: &App, k: &Kit, layer: &mut Vec<El>) -> Vec<El> {
    vec![
        part(
            k,
            &["form_controls::menu_trigger", "base::Menu"],
            "A list of actions. The trigger is the same for each menu.",
            menu(s, k, layer),
        ),
        part(k, &["controls::picker"], "One choice from a short list.", picker(s, k, choices(s, "components-picker"), layer)),
        part(
            k,
            &["controls::picker_full"],
            "The same list in a form: as wide as the fields.",
            picker_full(s, k, choices(s, "components-picker-full"), layer, 320.0),
        ),
        part(
            k,
            &["controls::picker_combobox"],
            "The same list, which a screen reader announces as a combobox.",
            picker_combobox(s, k, choices(s, "components-picker-combobox"), layer),
        ),
        part(k, &["base::Combobox"], "One choice from a long list, with a search.", person(s, k, layer)),
        part(k, &["base::Popover"], "A panel with free content.", popover(s, k, layer)),
    ]
}
