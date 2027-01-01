//! The data views of the Components screen: tables, files, tabs, panes, the canvas and the icons.

use std::borrow::Cow;

use rune::{El, Icon, Shape, Tx, col, el, icon, row};
use xtstack_core::connectors::provider::Provider;
use xtstack_core::storage::saved_settings::TableDensity;
use xtstack_kit::base::diff::DiffView;
use xtstack_kit::base::tabs::{TabActivation, TabDragPhase, TabStrip, TabStripItem};
use xtstack_kit::base::{Canvas, Cell, FileNode, Kit, SortDir, Table, Tree, TreeItem, tree_style};
use xtstack_kit::bot_icons::{BotKind, mascot};
use xtstack_kit::connector_lines::{End, curve, dashed, elbow, solid};
use xtstack_kit::controls::{card, kind_chip, page_tab, person_avatar_fit, segmented, status, words};
use xtstack_kit::icons;
use xtstack_kit::split_layout::{Side, hide_pane, show_pane, split_layout};
use xtstack_kit::surfaces::dot_grid;
use xtstack_kit::tab_chip::{TAB_CLOSE_IN, TAB_H, TabFace, tab_chip, tab_close};
use xtstack_kit::table_frame::{Col, framed, list_style, row_box, with_boxes};
use xtstack_kit::theme::{corner, diff_look, space, syntax_theme, tone};
use xtstack_kit::type_styles::{body_small_style, body_style, code_style, data_style};

use crate::app::App;
use crate::demo::chart_canvas_view;
use crate::demo::components_state::{ExampleTab, WORK};
use crate::demo::components_view::{line, part, stack, wide};

const DENSITIES: [TableDensity; 3] = [TableDensity::Compact, TableDensity::Comfortable, TableDensity::Spacious];
const TAB_W: f32 = 160.0;
const SPLIT_W: f32 = 640.0;
const SIDE_W: f32 = 200.0;
const WORLD: [f32; 2] = [560.0, 200.0];

/// The names of icons as the package spells them, each with its icon.
macro_rules! named_icons {
    ($($name:ident),* $(,)?) => { &[$((concat!("icons::", stringify!($name)), &icons::$name)),*] };
}

static ICONS: &[(&str, &Icon)] = named_icons![
    HOME,
    WORK,
    PRS,
    SPRINT,
    QUERY,
    SETTINGS,
    EXPAND,
    COLLAPSE,
    BACK,
    FILTER,
    COLUMNS,
    PLUS,
    CLOSE,
    SYNC,
    BUG,
    STORY,
    TASK,
    FEATURE,
    EPIC,
    ISSUE,
    TEST,
    STATUS_NEW,
    STATUS_ACTIVE,
    STATUS_RESOLVED,
    STATUS_CLOSED,
    STATUS_REMOVED,
    AUTO,
    DRAFT,
    COMMENT,
    BELL,
    WARNING,
    SEARCH,
    BOARD,
    REPOS,
    GRID,
    PAGE,
    PEOPLE,
    KEYS,
    XT_MARK,
];

fn cell(s: &App, k: &Kit, row: usize, column: &str) -> Cell {
    let t = tone(k.dark);
    let at = s.showcase.order[row];
    let (title, kind, state, person) = WORK[at];
    match column {
        "title" => Cell::text(title),
        "kind" => Cell::el(kind_chip(k, kind)).label(kind),
        "state" => Cell::el(status(k, state)).label(state),
        "person" => Cell::el(person_avatar_fit(s, k, person, body_style(), t.ink, 22.0)).label(person),
        _ => Cell::el(row_box(
            k,
            format!("components-box-{at}"),
            format!("Select {title}"),
            s.showcase.checked.contains(&at),
            move |s: &mut App| {
                if !s.showcase.checked.remove(&at) {
                    s.showcase.checked.insert(at);
                }
            },
        )),
    }
}

fn table(s: &App, k: &Kit) -> El {
    let (kc, kr) = (k.clone(), k.clone());
    let all = s.showcase.checked.len() == WORK.len();
    let mut table = Table::new(
        |s: &App| &s.showcase.table,
        |s: &mut App| &mut s.showcase.table,
        |s: &App| s.showcase.order.len(),
        |s: &App, row| Cow::Owned(s.showcase.order[row].to_string()),
    )
    .name("Example work items")
    .cell(move |s: &App, row, column| cell(s, &kc, row, column))
    .row(move |s: &App, row, el| {
        let last = row + 1 == s.showcase.order.len();
        if last { el } else { el.border_sides([0.0, 0.0, 1.0, 0.0], tone(kr.dark).hairline) }
    })
    .style(list_style(k, s.showcase.density))
    .scroll_bar(true)
    .on_reorder(|_: &mut App, _, _, _| {})
    .on_sort(|s: &mut App, column, dir, _| {
        s.showcase.table.set_sort(column, dir);
        s.showcase.sort(column, dir == SortDir::Descending);
    });
    table =
        with_boxes(table, k, all, move |s: &mut App| s.showcase.checked = if all { Default::default() } else { (0..WORK.len()).collect() });
    for col in [
        Col::new("title", "Title", 0.0, 0),
        Col::new("kind", "Kind", 120.0, 2),
        Col::new("state", "State", 120.0, 1),
        Col::new("person", "Person", 170.0, 3),
    ] {
        table = table.column(col.column().sortable());
    }
    framed(k, table.build(s, k))
}

pub(super) fn tables(s: &App, k: &Kit) -> Vec<El> {
    let at = DENSITIES.iter().position(|density| *density == s.showcase.density).unwrap_or(0);
    let options = [("Compact", "density-compact"), ("Comfortable", "density-comfortable"), ("Spacious", "density-spacious")];
    vec![
        part(
            k,
            &["table_frame::list_style"],
            "The height of the rows. It changes the table below.",
            segmented(k, "components-density", &options, at, Some(320.0), |s: &mut App, at, _| s.showcase.density = DENSITIES[at]),
        ),
        wide(
            k,
            &["base::Table", "table_frame::with_boxes", "table_frame::row_box", "table_frame::framed"],
            "Sort with a header, drag a header to move a column, drag its edge to resize it, check rows.",
            col().w_full().h(400.0).child(table(s, k)),
        ),
    ]
}

fn tree(s: &App, k: &Kit) -> El {
    let view = Tree::new(|s: &App| &s.showcase.tree, |s: &mut App| &mut s.showcase.tree, |n: &FileNode<()>| n.name.as_str())
        .name("Example files")
        .row(TreeItem::file)
        .on_select(|s: &mut App, id, _| s.showcase.press(id))
        .style(tree_style(k))
        .build(s, k)
        .grow(1.0)
        .min_h(0.0);
    card(k).w(320.0).h(240.0).child(view)
}

fn diff(s: &App, k: &Kit) -> El {
    let view = DiffView::new(|s: &App| &s.showcase.diff, |s: &mut App| &mut s.showcase.diff)
        .on_comment(|s: &mut App, _, _| s.showcase.press("Comment on a line"))
        .header_height(36.0)
        .focusable(true)
        .look(diff_look(k))
        .syntax_theme(syntax_theme(k.dark))
        .code_font(code_style())
        .scroll_bar(true)
        .build(s, k);
    card(k).h(240.0).child(view)
}

pub(super) fn files(s: &App, k: &Kit) -> Vec<El> {
    vec![
        part(k, &["base::Tree", "base::tree_style"], "Files and folders. Arrow keys move and open.", tree(s, k)),
        wide(
            k,
            &["base::DiffView", "theme::diff_look", "theme::syntax_theme"],
            "The changed lines of a file, with colours for code.",
            diff(s, k),
        ),
    ]
}

fn strip(s: &App, k: &Kit, room: f32) -> El {
    let (t, dark) = (tone(k.dark), k.dark);
    let width = TAB_W.min(room / s.showcase.tabs.len() as f32 - space::XS);
    let face = |&(name, service, count): &ExampleTab| TabFace {
        mark: icons::service_mark(service),
        name: name.into(),
        label: if count > 0 { format!("{name}, {count} to review") } else { name.into() },
        count,
        width,
        icon_only: false,
    };
    let faces: std::rc::Rc<Vec<TabFace>> = std::rc::Rc::new(s.showcase.tabs.iter().map(face).collect());
    let shift = |at: usize| match *s.showcase.drag.phase() {
        TabDragPhase::Dragging { from, delta, .. } if at == from => delta,
        TabDragPhase::Dragging { from, to, .. } if from < at && at <= to => -(width + space::XS),
        TabDragPhase::Dragging { from, to, .. } if to <= at && at < from => width + space::XS,
        _ => 0.0,
    };
    let shifts: Vec<f32> = (0..faces.len()).map(shift).collect();
    let (drawn, shut) = (faces.clone(), faces.clone());
    let tabs = faces.iter().map(|face| {
        TabStripItem::new(format!("components-tab-{}", face.name), face.name.clone()).closable(faces.len() > 1).pitch(width + space::XS)
    });
    TabStrip::new("components-strip")
        .label("Example projects")
        .activation(TabActivation::Manual)
        .selected(s.showcase.front)
        .tabs(tabs)
        .render_tab(move |st| tab_chip(dark, &drawn[st.index], st.selected, st.closable))
        .render_close(move |st| tab_close(dark, &shut[st.index].name, st.selected))
        .render_tab_wrapper(move |st, tab, close| {
            row()
                .hover_group()
                .hover_group_focus()
                .fill(t.panel)
                .radius(corner::ROW)
                .offset(shifts[st.index], 0.0)
                .child(tab)
                .children(close.map(|close| close.pin(None, Some(TAB_CLOSE_IN), Some(TAB_CLOSE_IN), None)))
        })
        .drag_state(&s.showcase.drag, |s: &mut App| &mut s.showcase.drag)
        .on_select_tx(|s: &mut App, at, _, _| s.showcase.front = at)
        .on_close_tx(|s: &mut App, at, _, _| s.showcase.close_tab(at))
        .on_reorder(|s: &mut App, from, to| s.showcase.move_tab(from, to))
        .tablist(row().key("components-strip").h(TAB_H).gap(space::XS).items_center())
        .build()
}

fn split(s: &App, k: &Kit, room: f32) -> El {
    let t = tone(k.dark);
    let span = SPLIT_W.min(room);
    let flip = |s: &mut App, _: &mut Tx| s.showcase.side_hidden = !s.showcase.side_hidden;
    let pane =
        |name: &'static str| col().w_full().h_full().px(space::LG).py(space::LG).gap(space::MD).child(words(name, body_style(), t.ink));
    let main = pane("Main pane");
    let body = if s.showcase.side_hidden {
        main.child(row().child(show_pane(k, false, "details", "F", "Details 3".into(), flip)))
    } else {
        let side = Side {
            key: "split-components",
            label: "Resize the details",
            leads: false,
            width: s.showcase.side.unwrap_or(SIDE_W),
            least: 140.0,
            main_least: 200.0,
            ruled: true,
        };
        let details = pane("Details").child(hide_pane(k, false, "details", "F", flip));
        split_layout(k, span, side, main, details, |s: &mut App, width| s.showcase.side = width)
    };
    card(k).w(span).h(180.0).child(body)
}

pub(super) fn panes(s: &App, k: &Kit, room: f32) -> Vec<El> {
    let pages = [("Overview", "example-overview", None), ("Files", "example-files", Some(12)), ("Activity", "example-activity", None)];
    let tabs = pages.into_iter().enumerate().map(|(at, (name, key, count))| {
        page_tab(k, key, name, count, at == s.showcase.page).on_press(move |s: &mut App| s.showcase.page = at)
    });
    vec![
        part(
            k,
            &["controls::page_tab"],
            "The pages of one screen.",
            row().gap(space::XS).role("tablist").label("Example pages").children(tabs),
        ),
        wide(
            k,
            &["base::TabStrip", "tab_chip::tab_chip", "tab_chip::tab_close"],
            "Tabs that move and close. Drag one, or press its cross.",
            strip(s, k, room),
        ),
        wide(
            k,
            &["split_layout::split_layout", "split_layout::hide_pane", "split_layout::show_pane"],
            "Two panes. Drag the line between them, double-click it to reset it, or hide the side pane.",
            split(s, k, room),
        ),
    ]
}

pub(super) fn canvas(s: &App, k: &Kit, room: f32) -> Vec<El> {
    let t = tone(k.dark);
    let (ink, red) = (t.ink, t.danger);
    let lines = el().absolute(0.0, 0.0).size(WORLD[0], WORLD[1]).a11y_hidden().shape_with(move |_, _| {
        let shape = solid(Shape::new(), curve([40.0, 50.0], [240.0, 100.0]), End::Plain, ink);
        let shape = solid(shape, elbow(&[[280.0, 100.0], [400.0, 100.0], [400.0, 40.0], [520.0, 40.0]], 12.0), End::Arrow, ink);
        dashed(shape, &elbow(&[[280.0, 120.0], [280.0, 170.0], [520.0, 170.0]], 12.0), red)
    });
    let content = el().child(dot_grid(k).absolute(0.0, 0.0).size(WORLD[0], WORLD[1])).child(lines);
    let view = Canvas::new(|s: &mut App| &mut s.showcase.zoom, WORLD, content)
        .key("components-world")
        .label("Example canvas. Plus and minus zoom, 0 fits")
        .padding(space::MD)
        .min_scale(0.5)
        .max_scale(3.0)
        .build(&s.showcase.zoom, [SPLIT_W.min(room), 220.0])
        .role("document")
        .focus_ring(2.0, -2.0, t.marker);
    let bots = BotKind::ALL.map(|kind| {
        col().w(96.0).gap(space::SM).items_center().child(mascot(kind, 44.0)).child(words(kind.name(), body_small_style(), t.second))
    });
    vec![
        wide(
            k,
            &[],
            "Charts and diagrams by purpose. Press a name to see one chart. Drag to move, pinch or press + and - to zoom.",
            chart_canvas_view::view(s, k, room),
        ),
        wide(
            k,
            &["base::Canvas", "connector_lines::curve", "connector_lines::elbow", "connector_lines::solid", "connector_lines::dashed"],
            "A surface that moves and zooms, with the lines of the board.",
            card(k).w(SPLIT_W.min(room)).h(220.0).child(view),
        ),
        part(k, &["bot_icons::mascot"], "One mascot for each queue of work.", line(bots)),
    ]
}

pub(super) fn icons(k: &Kit) -> Vec<El> {
    let t = tone(k.dark);
    let all = ICONS.iter().map(|(name, mark)| {
        row()
            .key(format!("part-{name}"))
            .w(200.0)
            .h(32.0)
            .gap(space::DENSE)
            .items_center()
            .child(icon(mark, 18.0).color(t.ink))
            .child(words(name.trim_start_matches("icons::"), data_style(), t.second))
    });
    let services = [Provider::AzureDevOps, Provider::GitHub, Provider::GitLab, Provider::Jira].map(|service| {
        row().w(160.0).gap(space::DENSE).items_center().child(icon(icons::service_mark(service), 18.0).color(t.ink)).child(words(
            service.name(),
            body_style(),
            t.second,
        ))
    });
    vec![
        wide(k, &[], "The icons of the app. Each takes the colour of its text.", line(all)),
        part(k, &["icons::service_mark"], "The mark of each service.", stack([line(services)])),
    ]
}
