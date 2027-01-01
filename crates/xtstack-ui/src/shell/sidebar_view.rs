//! The sidebar: who you are, search, the screens, and the groups below them.

use rune::{El, ScrollSpec, Tx, col, el, icon, row};
use xtstack_core::connectors::provider::{Provider, org_name, place_name};
use xtstack_core::runs::run_model::RunState;
use xtstack_kit::base::Kit;

use crate::app::{App, Mode, Screen};
use crate::pull_requests::pr_filter_state::Tab;
use crate::runs::runs_state::bot_of_run;
use crate::shell::command_palette_state::Command;
use crate::shell::project_scope_state::ALL_PROJECTS;
use crate::shell::window_view::TOP_H;
use xtstack_kit::bot_icons::mascot;
use xtstack_kit::buttons::nav_tool;
use xtstack_kit::controls::{avatar_at, combo, words};
use xtstack_kit::design_tokens::sidebar_stops;
use xtstack_kit::icons;
use xtstack_kit::rows::{NavRow, nav_group, nav_row};
use xtstack_kit::theme::{active, corner, space, tone};
use xtstack_kit::type_styles::{body_long_medium_style, body_small_style};

const PROJECTS: usize = 4;
const PINNED: usize = 4;
const BOTS: usize = 6;
/// The Skills group is off for now. Set this to `true` to show it again.
pub const SHOW_SKILLS: bool = false;

/// What stands behind the sidebar in this window.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Backing {
    /// The system blurs the desktop behind the sidebar; the tint is thin.
    Material,
    /// The tint is the ground.
    Solid,
}

/// The slash commands of the sidebar and the board.
pub fn skills(s: &App) -> Vec<(&'static str, Command)> {
    let mut out = vec![("/sync", Command::Refresh)];
    if s.can_write() {
        out.push(("/new-pull-request", Command::NewPull));
    }
    if !s.edited_keys().is_empty() {
        out.push(("/unsent-changes", Command::Edited));
    }
    out.push(("/show-keys", Command::Keys));
    out
}

/// One row: a mark, a name and a short fact at the end. Closed, only the mark shows.
fn screens(s: &App, k: &Kit, open: bool) -> Vec<El> {
    let t = tone(k.dark);
    let count = |n: usize| (n > 0).then(|| n.to_string());
    let here = match s.screen {
        Screen::Item | Screen::PrReview if s.from_home => s.base,
        Screen::Item => s.home,
        Screen::PrReview => Screen::PrList,
        screen => screen,
    };
    let entries = [
        ("rail-home", &icons::HOME, "Home", "Home", "1", Screen::Home, None),
        ("rail-work", &icons::WORK, "Work", "My work", "2", Screen::Work, count(s.in_scope)),
        ("rail-prs", &icons::PRS, "PRs", "PRs: pull requests", "3", Screen::PrList, count(s.tab_count(Tab::Mine))),
        ("rail-sprint", &icons::SPRINT, "Sprint", "Sprint", "4", Screen::Sprint, None),
        ("rail-query", &icons::QUERY, "Query", "Query: work item queries", "5", Screen::Query, None),
        ("rail-board", &icons::BOARD, "Board", "Board", "6", Screen::Board, count(s.dash.view.need_you)),
        ("rail-repos", &icons::REPOS, "Repos", "Repos: repositories", "7", Screen::Repos, count(s.repo_total())),
        ("rail-runs", &icons::AUTO, "Runs", "Runs: tasks that agents do", "8", Screen::Runs, count(s.open_runs())),
    ];
    entries
        .into_iter()
        // A screen that the service of this tab lacks has no row.
        .filter(|entry| s.gap_on(entry.5).is_none())
        .map(|(key, glyph, name, full, press, screen, fact)| {
            let on = here == screen;
            let mark = icon(glyph, 18.0).color(if on { t.ink } else { t.second });
            let help = format!("{full} ({})", combo(press));
            let entry =
                NavRow { key: key.into(), open, on, mark, name: name.into(), label: full.into(), help, fact, mono: false, badge: false };
            nav_row(k, entry, move |s: &mut App, tx| s.show(screen, tx))
        })
        .collect()
}

fn projects(s: &App, k: &Kit) -> Vec<El> {
    let t = tone(k.dark);
    let counts = s.project_counts();
    let mut order: Vec<usize> = (0..s.projects.len()).collect();
    order.sort_by_key(|&i| (s.recent.iter().position(|r| *r == s.projects[i].id()).unwrap_or(usize::MAX), i));
    let all = NavRow {
        key: "side-project-all".into(),
        open: true,
        on: s.scope().is_none(),
        mark: icon(&icons::GRID, 18.0).color(t.second),
        name: "All projects".into(),
        label: "Show all projects".into(),
        help: format!("All projects ({})", combo("0")),
        fact: Some(s.projects.len().to_string()),
        mono: false,
        badge: false,
    };
    let mut out = vec![nav_row(k, all, |s: &mut App, tx| {
        s.choose_project(ALL_PROJECTS);
        s.focus_screen(tx);
    })];
    out.extend(order.into_iter().take(PROJECTS).map(|i| {
        let (project, reviews) = (&s.projects[i], counts[i].1);
        let id = project.id();
        let entry = NavRow {
            key: format!("side-project-{i}"),
            open: true,
            on: s.project == Some(i),
            mark: icon(icons::service_mark(Provider::of(&project.org)), 15.0).color(t.second),
            name: project.project.clone(),
            label: format!("Open the tab of {}", place_name(&project.org, &project.project)),
            help: place_name(&project.org, &project.project),
            fact: (reviews > 0).then(|| format!("{reviews} to review")),
            mono: false,
            badge: false,
        };
        nav_row(k, entry, move |s: &mut App, tx| {
            s.choose_project(&id);
            s.focus_screen(tx);
        })
    }));
    out
}

/// The row of the Components screen. Only the demo has it.
fn developer(s: &App, k: &Kit, open: bool) -> Option<El> {
    let on = s.screen == Screen::Components;
    let t = tone(k.dark);
    let entry = NavRow {
        key: "dev-components".into(),
        open,
        on,
        mark: icon(&icons::COLUMNS, 18.0).color(if on { t.ink } else { t.second }),
        name: "Components".into(),
        label: "Components".into(),
        help: "Components: every part of the UI package".into(),
        fact: None,
        mono: false,
        badge: false,
    };
    (s.mode == Mode::Demo).then(|| nav_row(k, entry, |s: &mut App, tx| s.show(Screen::Components, tx)))
}

/// One bot for each run that is tracked.
fn bots(s: &App, k: &Kit) -> Vec<El> {
    s.runs
        .list
        .iter()
        .take(BOTS)
        .enumerate()
        .map(|(at, run)| {
            let name = run.title();
            let entry = NavRow {
                key: format!("bot-run-{at}"),
                open: true,
                on: false,
                mark: mascot(bot_of_run(run), 20.0),
                name: name.clone(),
                label: name.clone(),
                help: format!("{}: {name}. {}", run.kind.name(), run.state.name()),
                fact: Some(short_state(run.state).into()),
                mono: false,
                badge: run.state.waits_for_user(),
            };
            nav_row(k, entry, |s: &mut App, tx| s.show(Screen::Runs, tx))
        })
        .collect()
}

fn short_state(state: RunState) -> &'static str {
    match state {
        RunState::Starting => "starting",
        RunState::Working => "working",
        RunState::Running => "running",
        RunState::NeedsYou(_) => "needs you",
        RunState::YourTurn => "your turn",
        RunState::Failed | RunState::Broken => "error",
        RunState::Finished => "finished",
        RunState::Ended | RunState::Closed => "ended",
    }
}

/// The slash commands as rows.
fn commands(s: &App, k: &Kit) -> Vec<El> {
    let t = tone(k.dark);
    skills(s)
        .into_iter()
        .map(|(slash, command)| {
            let entry = NavRow {
                key: format!("skill{slash}"),
                open: true,
                on: false,
                mark: icon(&icons::PAGE, 16.0).color(t.second),
                name: slash.into(),
                label: command.name().into(),
                help: command.name().into(),
                fact: None,
                mono: true,
                badge: false,
            };
            nav_row(k, entry, move |s: &mut App, tx| s.run_command(command, tx))
        })
        .collect()
}

/// Work with changes that are not sent. It stays here until it is sent or dropped.
fn pinned(s: &App, k: &Kit) -> Vec<El> {
    let t = tone(k.dark);
    s.edited_keys()
        .into_iter()
        .take(PINNED)
        .enumerate()
        .map(|(at, key)| {
            let title = s.index_of(&key).map_or_else(|| key.clone(), |i| s.items[i].title.clone());
            let entry = NavRow {
                key: format!("pinned-{at}"),
                open: true,
                on: s.screen == Screen::Item && s.selected.as_ref() == Some(&key),
                mark: icon(&icons::DRAFT, 16.0).color(t.second),
                name: title.clone(),
                label: title.clone(),
                help: title,
                fact: Some("not sent".into()),
                mono: false,
                badge: false,
            };
            nav_row(k, entry, move |s: &mut App, tx| {
                s.open_item_key(&key);
                s.focus_screen(tx);
            })
        })
        .collect()
}

fn header(s: &App, k: &Kit) -> El {
    let t = tone(k.dark);
    let name = s.accounts.first().map_or("Add an account", |a| a.display_name.as_str()).to_owned();
    let mut orgs: Vec<&str> = s.projects.iter().map(|p| p.org.as_str()).collect();
    orgs.sort_unstable();
    orgs.dedup();
    let place = match orgs.as_slice() {
        [] => "No projects".to_owned(),
        [one] => org_name(one).to_owned(),
        many if many.iter().all(|org| Provider::of(org) == Provider::AzureDevOps) => format!("{} organizations", many.len()),
        _ => format!("{} projects", s.projects.len()),
    };
    row()
        .key("sidebar-user")
        .w_full()
        .h(56.0)
        .px(space::MD)
        .gap(space::DENSE)
        .items_center()
        .radius(corner::ROW)
        .hover_fill(t.ink.alpha(0.04))
        .role("button")
        .label(format!("{name}, {place}. Open the accounts"))
        .help("Accounts, tokens and projects")
        .focusable(true)
        .focus_ring(2.0, -2.0, t.marker)
        .on_press(|s: &mut App, tx: &mut Tx| s.open_accounts(tx))
        .child(avatar_at(s, k, &name, 40.0))
        .child(
            col()
                .w(0.0)
                .grow(1.0)
                .min_w(0.0)
                .child(words(name, body_long_medium_style(), t.ink).w_full().truncate())
                .child(words(place, body_small_style(), t.second).w_full().truncate()),
        )
}

fn tools(s: &App, k: &Kit, open: bool, room: bool) -> El {
    let settings = nav_tool(k, "settings-open", &icons::SETTINGS, "Settings", |s: &mut App, tx| s.open_settings(tx));
    let flip = |glyph, name| nav_tool(k, "sidebar-toggle", glyph, name, |s: &mut App, _| s.toggle_sidebar());
    if !open {
        // A window with no room for the open sidebar has no switch, because it would do nothing.
        let expand = (room && !s.dash.settings.sidebar_open).then(|| flip(&icons::EXPAND, "Expand the sidebar"));
        return col().w_full().py(space::MD).gap(space::XS).items_center().children(expand).child(settings);
    }
    row()
        .w_full()
        .h(48.0)
        .px(space::LG)
        .items_center()
        .justify_between()
        .child(settings)
        .child(nav_tool(k, "sidebar-accounts", &icons::PEOPLE, "Accounts, tokens and projects", |s: &mut App, tx| s.open_accounts(tx)))
        .child(nav_tool(k, "sidebar-keys", &icons::KEYS, "Show the keys (?)", |s: &mut App, _| s.show_keys = true))
        .child(flip(&icons::COLLAPSE, "Collapse the sidebar"))
}

pub fn sidebar(s: &App, k: &Kit, window: f32, backing: Backing, lights: f32) -> El {
    let t = tone(k.dark);
    let open = s.rail_is_open(window);
    let thin = if backing == Backing::Material { 0.55 } else { 1.0 };
    let stops = sidebar_stops(active().theme, k.dark).map(|(at, color)| (at, color.alpha(thin)));
    // The XT mark is the brand anchor: decorative, never focusable, no text. The empty part of
    // the band moves the window and leaves room for the window buttons of macOS.
    let brand = row().key("brand").h(TOP_H).w_full().items_center().window_drag().a11y_hidden();
    let brand = match (open, lights > 0.0) {
        (true, true) => brand.px(space::XL).justify_end().child(icon(&icons::XT_MARK, 30.0).color(t.ink)),
        (true, false) => brand.px(space::XL).child(icon(&icons::XT_MARK, 34.0).color(t.ink)),
        (false, true) => brand,
        (false, false) => brand.justify_center().child(icon(&icons::XT_MARK, 28.0).color(t.ink)),
    };
    let search = NavRow {
        key: "sidebar-search".into(),
        open,
        on: false,
        mark: icon(&icons::SEARCH, 16.0).color(t.second),
        name: "Search".into(),
        label: "Search: a command, a title, an ID or a URL".into(),
        help: format!("Search ({})", combo("K")),
        fact: open.then(|| combo("K")),
        mono: false,
        badge: false,
    };
    let mut nav =
        col().w_full().gap(space::XXS).child(nav_row(k, search, |s: &mut App, tx| s.open_palette(tx))).children(screens(s, k, open));
    if !open {
        nav = nav.children(developer(s, k, false)).items_center();
    }
    let mut out = col()
        .key("rail")
        .w(s.rail_w(window))
        .h_full()
        .fill(if backing == Backing::Material && !cfg!(target_os = "macos") { t.panel.alpha(0.0) } else { t.panel })
        .border_sides([0.0, 1.0, 0.0, 0.0], t.hairline)
        .role("navigation")
        .label("Screens")
        .child(el().absolute(0.0, 0.0).w_full().h_full().linear_gradient(std::f32::consts::PI, stops).a11y_hidden())
        .child(brand);
    if backing == Backing::Material && cfg!(target_os = "macos") {
        out = out.system_material(rune::SystemMaterial::Sidebar);
    }
    if !open {
        return out.child(nav).child(col().grow(1.0)).child(tools(s, k, false, window >= crate::settings::settings_state::SIDEBAR_ROOM));
    }
    let groups = col()
        .key("sidebar-groups")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(space::MD)
        .pb(space::MD)
        .gap(space::MD)
        .scroll(ScrollSpec { stick_bottom: false })
        .child(header(s, k))
        .child(nav)
        .children(nav_group(k, "Projects", projects(s, k)))
        .children(nav_group(k, "Bots", bots(s, k)))
        .children(SHOW_SKILLS.then(|| nav_group(k, "Skills", commands(s, k))).flatten())
        .children(nav_group(k, "Pinned", pinned(s, k)))
        .children(nav_group(k, "Developer", developer(s, k, true).into_iter().collect()));
    out.child(groups).child(tools(s, k, true, true))
}
