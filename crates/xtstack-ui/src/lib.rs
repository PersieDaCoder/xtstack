mod accounts;
pub mod app;
pub mod changes;
mod choose;
mod create;
mod dash;
pub mod demo;
pub mod html;
mod facts;
mod glance;
mod grid;
mod icons;
mod inbox;
mod item;
mod many;
mod notices;
mod palette;
mod panes;
mod parts;
mod pull;
mod query;
mod review;
pub mod rich;
pub mod scenes;
mod send;
mod settings;
mod sprint;
mod text;
pub mod theme;
mod work;

use rune::{AppSpec, Cx, El, Tx, col, icon, row};
use rune_kit::{Combobox, ComboboxOption};

use app::{ADD_PLACE, ALL_PROJECTS, App, Mode, PROJECT_KEY, ProjectChoice, Screen, left_text};
use parts::{Look, chevron, chip, combo, dot, label, pill, rule, words};
use theme::{BODY, VIEW_TITLE, tone};

pub const SIZE: (f32, f32) = (1440.0, 900.0);

fn rail(s: &App, k: &rune_kit::Kit) -> El {
    let t = tone(k.dark);
    let open = s.dash.settings.sidebar_open;
    let mut out = col().key("rail").w(s.rail_w()).h_full().fill(t.panel).border_sides([0.0, 1.0, 0.0, 0.0], t.hairline).role("navigation").label("Screens");
    let entries = [
        ("rail-home", &icons::HOME, "Home", "Home", "1", Screen::Home),
        ("rail-work", &icons::WORK, "Work", "My work", "2", Screen::Work),
        ("rail-prs", &icons::PRS, "PRs", "PRs: pull requests", "3", Screen::Inbox),
        ("rail-sprint", &icons::SPRINT, "Sprint", "Sprint", "4", Screen::Sprint),
        ("rail-query", &icons::QUERY, "Query", "Query: work item queries", "5", Screen::Query),
    ];
    let home = match s.screen {
        Screen::Item | Screen::Review if s.from_home => Screen::Home,
        Screen::Item => s.home,
        Screen::Review => Screen::Inbox,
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
            cell = cell.fill(t.chosen).border_sides([0.0, 0.0, 0.0, 2.0], t.marker).a11y_selected(true);
        }
        out = out.child(cell.child(icon(glyph, 20.0).color(ink)).children(open.then(|| label(name, ink))));
    }
    let (glyph, word, full) = if open {
        (&icons::COLLAPSE, "Collapse", "Collapse the sidebar")
    } else {
        (&icons::EXPAND, "Expand", "Expand the sidebar")
    };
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
    if open { cell.px(14.0).gap(10.0) } else { cell.justify_center() }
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
        ComboboxOption::new(p.id(), format!("{} / {}", p.org, p.project)).detail(format!("{} \u{00B7} {items} items \u{00B7} {reviews} to review", p.accounts.join(", ")))
    }));
    options.push(ComboboxOption::new(ADD_PLACE, ADD_LABEL).detail("A new PAT, organization or project"));
    let chosen = s.current_project();
    let caption = chosen.map_or("All projects".to_owned(), |p| format!("{} / {}", p.org, p.project));
    let id = chosen.map_or(ALL_PROJECTS.to_owned(), ProjectChoice::id);
    let trigger = row()
        .h(28.0)
        .max_w(320.0)
        .px(8.0)
        .gap(6.0)
        .items_center()
        .radius(2.0)
        .border(1.0, if chosen.is_some() { t.ink } else { t.outline })
        .hover_fill(t.ink.alpha(0.06))
        .role("button")
        .label(format!("Project: {caption}"))
        .help(format!("Switch project ({}). All projects: {}", combo("P"), combo("0")))
        .focusable(true)
        .child(words(caption, BODY, t.ink).truncate())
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
    let t = tone(k.dark);
    let title = match s.screen {
        Screen::Home => "Home",
        Screen::Work => "My work",
        Screen::Item => "Work item",
        Screen::Sprint => "Sprint",
        Screen::Query => "Query",
        Screen::Accounts => "Accounts",
        _ => "Pull requests",
    };
    let account = match s.screen {
        Screen::Work | Screen::Item | Screen::Sprint | Screen::Query => s.selected_index().map(|i| (s.items[i].account.clone(), s.items[i].org.clone())),
        _ => s.open_pr.as_ref().filter(|_| s.screen == Screen::Review).map(|p| (p.account.clone(), p.org.clone())),
    };
    let who = match account {
        Some((account, org)) => format!("{account} on {org}"),
        None => match s.accounts.len() {
            0 => "No account".into(),
            1 => "1 account".into(),
            n => format!("{n} accounts"),
        },
    };
    let new_item = matches!(s.screen, Screen::Work | Screen::Home).then(|| pill(k, "New item", Look::Outline).help(format!("Create a work item ({})", combo("N"))).on_press(|s: &mut App, tx: &mut Tx| s.start_new_item(tx)).build(k).key("new-item"));
    let expiring = s.expiring();
    let warning = expiring.first().map(|(_, days)| match expiring.len() {
        1 => format!("PAT {}", left_text(*days)),
        n => format!("{n} PATs: first {}", left_text(*days)),
    });
    let spoken = warning.as_ref().map(|w| format!(", {w}")).unwrap_or_default();
    let account = row()
        .key("account")
        .h(28.0)
        .px(8.0)
        .gap(6.0)
        .min_w(0.0)
        .items_center()
        .radius(2.0)
        .hover_fill(t.ink.alpha(0.06))
        .role("button")
        .label(format!("Accounts: {who}{spoken}"))
        .help("Accounts, PATs and projects")
        .focusable(true)
        .on_press(|s: &mut App, tx: &mut Tx| s.open_accounts(tx))
        .child(dot(if warning.is_some() { t.danger } else if s.accounts.is_empty() { t.second } else { t.active_dot }))
        .child(words(who, BODY, t.second).truncate())
        .children(warning.map(|w| words(w, BODY, t.danger).key("pat-warning")));
    let dark = k.dark;
    let mark = match s.mode {
        Mode::Demo => "Demo data",
        Mode::Live if s.sends() => "Live",
        Mode::Live => "Live, read-only",
    };
    let theme = pill(k, if dark { "Light" } else { "Dark" }, Look::Outline)
        .help(if dark { "Use the light theme" } else { "Use the dark theme" })
        .on_press(move |s: &mut App, tx: &mut Tx| s.toggle_theme(dark, tx))
        .build(k)
        .key("theme");
    row()
        .key("top")
        .w_full()
        .h(48.0)
        .px(16.0)
        .gap(12.0)
        .items_center()
        .child(project_switch(s, k, layer))
        .child(words(title, VIEW_TITLE, t.ink).text_case(rune::text::TextCase::Uppercase).role("heading"))
        .child(chip(k, mark).key("mode"))
        .children(new_item)
        .child(row().grow(1.0))
        .child(account)
        .child(theme)
}

pub fn view(s: &App, cx: &mut Cx<App>) -> El {
    cx.zoom(f32::from(s.scale()) / 100.0);
    let dark = s.theme.unwrap_or_else(|| cx.system_dark());
    let k = theme::kit(dark);
    let t = tone(dark);
    let mut layer = Vec::new();
    let window = cx.window_size().0;
    let body = match s.screen {
        Screen::Home => dash::view(s, k, cx.window_size()),
        Screen::Work => work::view(s, k, window, &mut layer),
        Screen::Item => item::view(s, k, window, &mut layer),
        Screen::Sprint => sprint::view(s, k, window, &mut layer),
        Screen::Query => query::view(s, k, window, &mut layer),
        Screen::Inbox => inbox::view(s, k, window),
        Screen::Review => review::view(s, k, window, &mut layer),
        Screen::Accounts => accounts::view(s, k, &mut layer),
    };
    let main = col().w(0.0).grow(1.0).min_w(0.0).h_full().child(top(s, k, &mut layer)).child(rule(k)).child(body).children(many::bar(s, k));
    layer.extend(notices::notice(s, k));
    work::review_dialog(s, k, &mut layer);
    work::delete_dialog(s, k, &mut layer);
    if s.plan.is_none() {
        many::many_dialog(s, k, &mut layer);
        many::split_dialog(s, k, &mut layer);
    }
    send::plan_dialog(s, k, &mut layer);
    work::errors_dialog(s, k, &mut layer);
    review::submit_dialog(s, k, &mut layer);
    pull::merge_dialog(s, k, &mut layer);
    pull::create_dialog(s, k, &mut layer);
    create::dialog(s, k, &mut layer);
    palette::dialog(s, k, &mut layer);
    settings::dialog(s, k, &mut layer);
    accounts::remove_dialog(s, k, &mut layer);
    notices::keys_dialog(s, k, &mut layer);
    notices::leave_dialog(s, k, &mut layer);
    let page = row().w_full().h_full().fill(t.canvas).child(rail(s, k)).child(main);
    rune_kit::root(page, layer)
}

pub fn spec(init: fn() -> App) -> AppSpec<App> {
    if let Err(missing) = theme::register_fonts() {
        panic!("font family {:?} did not register", missing.family);
    }
    AppSpec {
        min_size: Some((1100.0, 640.0)),
        scenes: scenes::ALL,
        fonts: theme::FONTS,
        families: (theme::SANS, theme::MONO),
        on_key: Some(|s, ev, tx| s.on_key(ev, tx)),
        poll: Some(|s, now, tx| s.tick(now, tx)),
        ..AppSpec::new("XTStack", SIZE, init, view)
    }
}
