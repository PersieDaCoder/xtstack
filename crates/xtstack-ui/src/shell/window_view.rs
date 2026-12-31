use rune::{AppSpec, Cx, El, Tx, col, el, icon, row};
use rune_kit::{Combobox, ComboboxOption};

use crate::accounts::accounts_state::ADD_PLACE;
use crate::accounts::accounts_view;
use crate::app::{App, Screen};
use crate::demo::scenes;
use crate::home::home_view;
use crate::pull_requests::{pr_dialogs_view, pr_list_view, pr_review_view, pr_vote_view};
use crate::query::query_view;
use crate::settings::app_update_state::InstallState;
use crate::settings::settings_view;
use crate::shell::project_scope_state::{ALL_PROJECTS, PROJECT_KEY, ProjectChoice};
use crate::shell::{command_palette_view, notices_view, notifications_view, sync_view, write_plan_view};
use crate::sprint::sprint_view;
use crate::widgets::controls::{Look, chevron, combo, label, pill, rule, words};
use crate::widgets::theme::{space, tone};
use crate::widgets::type_styles::body_style;
use crate::widgets::{controls, icons, theme, theme_fonts};
use crate::work_items::{bulk_edit_view, create_item_view, item_detail_view, item_save_view, work_list_view};

pub const SIZE: (f32, f32) = (1440.0, 900.0);
pub const VERSION: &str = xtstack_core::settings::release_check::CURRENT_VERSION;

fn rail(s: &App, k: &rune_kit::Kit) -> El {
    let t = tone(k.dark);
    let open = s.dash.settings.sidebar_open;
    let mut out = col()
        .key("rail")
        .w(s.rail_w())
        .h_full()
        .fill(t.panel)
        .border_sides([0.0, 1.0, 0.0, 0.0], t.hairline)
        .role("navigation")
        .label("Screens");
    // The XT mark is the brand anchor: decorative, never focusable, no text.
    let brand = row().key("brand").h(44.0).w_full().items_center().a11y_hidden();
    let brand = if open {
        brand.px(space::CARD).child(icon(&icons::XT_MARK, 34.0).color(t.ink))
    } else {
        brand.justify_center().child(icon(&icons::XT_MARK, 28.0).color(t.ink))
    };
    out = out.child(brand);
    let entries = [
        ("rail-home", &icons::HOME, "Home", "Home", "1", Screen::Home),
        ("rail-work", &icons::WORK, "Work", "My work", "2", Screen::Work),
        ("rail-prs", &icons::PRS, "PRs", "PRs: pull requests", "3", Screen::PrList),
        ("rail-sprint", &icons::SPRINT, "Sprint", "Sprint", "4", Screen::Sprint),
        ("rail-query", &icons::QUERY, "Query", "Query: work item queries", "5", Screen::Query),
    ];
    let home = match s.screen {
        Screen::Item | Screen::PrReview if s.from_home => Screen::Home,
        Screen::Item => s.home,
        Screen::PrReview => Screen::PrList,
        screen => screen,
    };
    for (key, glyph, name, full, press, screen) in entries {
        let on = home == screen;
        let ink = if on { t.ink } else { t.second };
        let mut cell = rail_cell(key, open)
            .role("button")
            .label(full)
            .help(format!("{full} ({})", combo(press)))
            .focusable(true)
            .hover_fill(t.ink.alpha(0.06))
            .on_press(move |s: &mut App, tx: &mut Tx| s.show(screen, tx));
        if on {
            // 2px route rule at the rail edge: amber on night, Brand Navy on daylight.
            cell = cell.a11y_selected(true).child(el().w(2.0).h(22.0).fill(t.marker).absolute(0.0, 9.0).a11y_hidden());
        }
        out = out.child(cell.child(icon(glyph, 20.0).color(ink)).children(open.then(|| label(name, ink))));
    }
    let (glyph, word, full) =
        if open { (&icons::COLLAPSE, "Collapse", "Collapse the sidebar") } else { (&icons::EXPAND, "Expand", "Expand the sidebar") };
    let toggle = rail_cell("sidebar-toggle", open)
        .role("button")
        .label(full)
        .help(full)
        .focusable(true)
        .hover_fill(t.ink.alpha(0.06))
        .on_press(|s: &mut App| s.toggle_sidebar())
        .child(icon(glyph, 20.0).color(t.second))
        .children(open.then(|| label(word, t.second)));
    let settings = rail_cell("settings-open", open)
        .role("button")
        .label("Settings")
        .help("Settings")
        .focusable(true)
        .hover_fill(t.ink.alpha(0.06))
        .on_press(|s: &mut App, tx: &mut Tx| s.open_settings(tx))
        .child(icon(&icons::SETTINGS, 20.0).color(t.second))
        .children(open.then(|| label("Settings", t.second)));
    out.child(col().grow(1.0)).child(toggle).child(settings)
}

fn rail_cell(key: &'static str, open: bool) -> El {
    let cell = row().key(key).w_full().h(40.0).items_center();
    if open { cell.px(space::CARD).gap(space::DENSE) } else { cell.justify_center() }
}

const ADD_LABEL: &str = "Add account or project";

fn project_switch(s: &App, k: &rune_kit::Kit, layer: &mut Vec<El>) -> El {
    let t = tone(k.dark);
    let mut options = vec![ComboboxOption::new(ALL_PROJECTS, "All projects").detail(format!("{} projects", s.projects.len()))];
    let counts = s.project_counts();
    let mut order: Vec<usize> = (0..s.projects.len()).collect();
    order.sort_by_key(|&i| s.recent.iter().position(|r| *r == s.projects[i].id()).unwrap_or(usize::MAX));
    options.extend(order.into_iter().map(|i| {
        let (p, (items, reviews)) = (&s.projects[i], counts[i]);
        ComboboxOption::new(p.id(), format!("{} / {}", p.org, p.project))
            .detail(format!("{} \u{00B7} {items} items \u{00B7} {reviews} to review", p.accounts.join(", ")))
    }));
    options.push(ComboboxOption::new(ADD_PLACE, ADD_LABEL).detail("A new PAT, organization or project"));
    let chosen = s.current_project();
    let caption = chosen.map_or("All projects".to_owned(), |p| format!("{} / {}", p.org, p.project));
    let id = chosen.map_or(ALL_PROJECTS.to_owned(), ProjectChoice::id);
    let trigger = row()
        .key(PROJECT_KEY)
        .h(32.0)
        .max_w(320.0)
        .px(space::MD)
        .gap(space::MD)
        .items_center()
        .radius(2.0)
        .hover_fill(t.ink.alpha(0.06))
        .role("button")
        .label(format!("Project: {caption}"))
        .help(format!("Switch project ({}). All projects: {}", combo("P"), combo("0")))
        .focusable(true)
        .focus_ring(2.0, 1.0, t.marker)
        .child(label("PROJECT", t.third))
        .child(words(caption, body_style(), if chosen.is_some() { t.ink } else { t.second }).truncate())
        .child(chevron(t.second));
    Combobox::new(PROJECT_KEY, &s.switcher, &options, |s: &mut App| &mut s.switcher)
        .label("Project")
        .filter(|option, query| {
            if option.label == ADD_LABEL {
                return true;
            }
            let accounts = option.detail.split(" \u{00B7} ").next().unwrap_or_default();
            let line = format!("{} {accounts}", option.label).to_lowercase();
            query.to_lowercase().split_whitespace().all(|word| line.contains(word))
        })
        .search_placeholder("Type a project, org or account")
        .empty_message("No project matches")
        .current(Some(&id))
        .trigger(trigger)
        .menu_width(760.0)
        .max_height(336.0)
        .on_choose(|s: &mut App, id, tx| if id == ADD_PLACE { s.add_account(tx) } else { s.choose_project(id) })
        .build(k, layer)
}

fn top(s: &App, k: &rune_kit::Kit, layer: &mut Vec<El>) -> El {
    let update = match &s.install {
        InstallState::Ready { .. } => Some(
            pill(k, "Restart to update", Look::Quiet)
                .help("Restart XTStack to finish installing the update")
                .on_press(|s: &mut App, tx: &mut Tx| s.restart_update(tx))
                .build(k)
                .key("update-available"),
        ),
        InstallState::Downloading { version } => {
            Some(pill(k, &format!("Updating to {version}"), Look::Quiet).disabled(true).build(k).key("update-available"))
        }
        InstallState::Installing { .. } => Some(pill(k, "Restarting...", Look::Quiet).disabled(true).build(k).key("update-available")),
        _ => s.update.available_version().map(|version| {
            pill(k, &format!("Update to {version}"), Look::Quiet)
                .help(format!("Download and install XTStack {version}"))
                .on_press(|s: &mut App, _: &mut Tx| s.install_update())
                .build(k)
                .key("update-available")
        }),
    };
    let busy = s.refreshing || s.loading;
    let sync = controls::icon_pill(
        k,
        &icons::SYNC,
        if busy { "Syncing" } else { "Sync" },
        format!("Read the newest data from Azure DevOps ({} or F5)", combo("R")),
    )
    .key("sync-now")
    .aria_disabled(busy);
    let sync = if busy { sync } else { sync.on_press(|s: &mut App| s.sync_now()) };
    row()
        .key("top")
        .w_full()
        .h(48.0)
        .px(space::XL)
        .gap(space::LG)
        .items_center()
        .child(project_switch(s, k, layer))
        .child(row().grow(1.0))
        .children(update)
        .child(sync)
        .child(notifications_view::bell(s, k, layer))
}

pub fn view(s: &App, cx: &mut Cx<App>) -> El {
    let dark = s.theme.unwrap_or_else(|| cx.system_dark());
    let faces = theme_fonts::faces(&s.dash.settings.fonts);
    theme::with_appearance(s.dash.settings.theme, dark, faces, || view_inner(s, cx, dark))
}

fn view_inner(s: &App, cx: &mut Cx<App>, dark: bool) -> El {
    cx.zoom(f32::from(s.scale()) / 100.0);
    cx.press_cursor(rune::Cursor::Pointer);
    if !s.has_dialog() {
        cx.press_on_return();
    }
    let k = theme::kit(dark);
    let t = tone(dark);
    let mut layer = Vec::new();
    let window = cx.window_size().0;
    let body = match s.screen {
        Screen::Home => home_view::view(s, k, cx.window_size()),
        Screen::Work => work_list_view::view(s, k, window, &mut layer),
        Screen::Item => item_detail_view::view(s, k, window, &mut layer),
        Screen::Sprint => sprint_view::view(s, k, window, &mut layer),
        Screen::Query => query_view::view(s, k, window, &mut layer),
        Screen::PrList => pr_list_view::view(s, k, window, &mut layer),
        Screen::PrReview => pr_review_view::view(s, k, window, &mut layer),
        Screen::Accounts => accounts_view::view(s, k, &mut layer),
    };
    let main = col()
        .w(0.0)
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .child(top(s, k, &mut layer))
        .child(rule(k))
        .child(body)
        .children(bulk_edit_view::bar(s, k));
    layer.extend(notices_view::notice(s, k));
    item_save_view::review_dialog(s, k, &mut layer);
    item_save_view::delete_dialog(s, k, &mut layer);
    if s.plan.is_none() {
        bulk_edit_view::many_dialog(s, k, &mut layer);
        bulk_edit_view::split_dialog(s, k, &mut layer);
    }
    write_plan_view::plan_dialog(s, k, &mut layer);
    sync_view::errors_dialog(s, k, &mut layer);
    pr_vote_view::submit_dialog(s, k, &mut layer);
    pr_dialogs_view::merge_dialog(s, k, &mut layer);
    pr_dialogs_view::create_dialog(s, k, &mut layer);
    create_item_view::dialog(s, k, &mut layer);
    command_palette_view::dialog(s, k, &mut layer);
    settings_view::dialog(s, k, window, &mut layer);
    accounts_view::remove_dialog(s, k, &mut layer);
    notices_view::keys_dialog(s, k, &mut layer);
    notices_view::leave_dialog(s, k, &mut layer);
    let page = row()
        .on_window_focus(|s: &mut App, focused, _| s.look_live(focused))
        .w_full()
        .h_full()
        .fill(t.canvas)
        .child(rail(s, k))
        .child(main);
    rune_kit::root(page, layer)
}

pub fn spec(init: fn() -> App) -> AppSpec<App> {
    if let Err(missing) = theme_fonts::register_fonts() {
        panic!("font family {:?} did not register", missing.family);
    }
    AppSpec {
        min_size: Some((1100.0, 640.0)),
        scenes: scenes::ALL,
        fonts: theme_fonts::FONTS,
        families: (theme_fonts::SANS, theme_fonts::MONO),
        on_key: Some(|s, ev, tx| s.on_key(ev, tx)),
        poll: Some(|s, now, tx| s.tick(now, tx)),
        ..AppSpec::new("XTStack", SIZE, init, view)
    }
}
