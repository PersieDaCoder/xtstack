//! The charts and diagrams of the Canvas page, each with invented data.

use rune::El;
use xtstack_kit::bar_charts::{Bullet, bars, bullets, funnel, grouped_bars, histogram, lollipops, row_bars, stacked_bars, waterfall};
use xtstack_kit::base::Kit;
use xtstack_kit::change_charts::{bumps, cumulative, forecast, ridges, steps};
use xtstack_kit::chart_plot::{Item, Point, Series};
use xtstack_kit::compare_charts::{error_bars, mirror_bars, mosaic, pareto};
use xtstack_kit::graph_charts::{Link, Node, arcs, network, org_tree};
use xtstack_kit::grid_charts::{calendar, heatmap, treemap, waffle};
use xtstack_kit::hierarchy_charts::{circle_pack, cycle, fishbone, icicle, pyramid, radial_tree, swimlanes};
use xtstack_kit::line_charts::{Candle, Line, Stack, areas, candles, lines, parallels, progress, slopes, sparklines};
use xtstack_kit::matrix_charts::{correlations, hexagons, link_matrix, punch_card, tile_map, word_cloud};
use xtstack_kit::point_charts::{box_plot, bubbles, ranges, scatter, strips, violins};
use xtstack_kit::round_charts::{chord, donut, gauge, radar, radial_bars, rose, sunburst, venn};

use crate::demo::diagram_sources as text;

/// What a chart is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    Compare,
    Trend,
    Parts,
    Spread,
    Relation,
    Flow,
    Structure,
    Time,
}

impl Purpose {
    pub const ALL: [Purpose; 8] = [
        Purpose::Compare,
        Purpose::Trend,
        Purpose::Parts,
        Purpose::Spread,
        Purpose::Relation,
        Purpose::Flow,
        Purpose::Structure,
        Purpose::Time,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Purpose::Compare => "Compare",
            Purpose::Trend => "Change over time",
            Purpose::Parts => "Parts of a whole",
            Purpose::Spread => "Spread of values",
            Purpose::Relation => "Relations",
            Purpose::Flow => "Flow",
            Purpose::Structure => "Structure",
            Purpose::Time => "Plans and dates",
        }
    }

    pub fn examples(self) -> impl Iterator<Item = usize> {
        (0..EXAMPLES.len()).filter(move |at| EXAMPLES[*at].purpose == self)
    }
}

#[derive(Clone, Copy)]
pub enum Art {
    Chart(fn(&Kit, [f32; 2], &str) -> El),
    /// Mermaid text.
    Diagram(&'static str),
}

pub struct Example {
    pub name: &'static str,
    pub what: &'static str,
    /// The component of the package that draws it.
    pub part: &'static str,
    pub purpose: Purpose,
    pub art: Art,
}

const fn chart(
    purpose: Purpose,
    name: &'static str,
    what: &'static str,
    part: &'static str,
    draw: fn(&Kit, [f32; 2], &str) -> El,
) -> Example {
    Example { name, what, part, purpose, art: Art::Chart(draw) }
}

const fn diagram(purpose: Purpose, name: &'static str, what: &'static str, source: &'static str) -> Example {
    Example { name, what, part: "diagrams::diagram", purpose, art: Art::Diagram(source) }
}

const DAYS: [&str; 5] = ["Mon", "Tue", "Wed", "Thu", "Fri"];
const MONTHS: [&str; 8] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug"];
const SPRINTS: [&str; 6] = ["S37", "S38", "S39", "S40", "S41", "S42"];

const PROJECTS: [(&str, f32); 6] =
    [("Orchard", 42.0), ("Lantern", 31.0), ("Compass", 24.0), ("Harbour", 18.0), ("Signal", 12.0), ("Rocket", 7.0)];
const KINDS: [(&str, f32); 5] = [("Stories", 38.0), ("Bugs", 27.0), ("Tasks", 21.0), ("Issues", 9.0), ("Tests", 5.0)];
const WORK: [Series; 3] = [
    ("Stories", &[12.0, 15.0, 11.0, 18.0, 16.0, 21.0]),
    ("Bugs", &[8.0, 6.0, 9.0, 7.0, 5.0, 4.0]),
    ("Tasks", &[5.0, 9.0, 7.0, 6.0, 10.0, 8.0]),
];
const VISITS: [Series; 4] = [
    ("Web", &[20.0, 24.0, 30.0, 34.0, 32.0, 41.0, 47.0, 52.0]),
    ("Desktop", &[32.0, 30.0, 27.0, 25.0, 26.0, 22.0, 20.0, 18.0]),
    ("Mobile", &[6.0, 9.0, 14.0, 13.0, 19.0, 24.0, 23.0, 29.0]),
    ("CLI", &[3.0, 4.0, 4.0, 7.0, 6.0, 9.0, 12.0, 11.0]),
];
/// Hours from the start of a review to its end, for each team.
const HOURS: [Series; 4] = [
    ("Orchard", &[2.0, 3.0, 4.0, 4.5, 5.0, 5.0, 6.0, 6.5, 7.0, 8.0, 9.0, 21.0]),
    ("Lantern", &[6.0, 7.5, 9.0, 10.0, 10.5, 11.0, 12.0, 12.0, 13.0, 15.0, 17.0, 18.0]),
    ("Compass", &[1.0, 1.5, 2.0, 2.0, 2.5, 3.0, 3.0, 3.5, 4.0, 5.0, 6.0, 7.0]),
    ("Harbour", &[4.0, 5.0, 8.0, 11.0, 12.0, 14.0, 15.0, 16.0, 18.0, 20.0, 22.0, 24.0]),
];
const BUILDS: [f32; 40] = [
    3.1, 3.4, 3.8, 4.0, 4.1, 4.3, 4.4, 4.6, 4.7, 4.9, 5.0, 5.0, 5.1, 5.2, 5.3, 5.3, 5.4, 5.6, 5.7, 5.8, 5.9, 6.0, 6.1, 6.3, 6.4, 6.6, 6.9,
    7.0, 7.2, 7.4, 7.7, 8.0, 8.3, 8.8, 9.1, 9.7, 10.2, 11.0, 11.9, 13.4,
];
const SERVICES: [Node; 10] = [
    ("Gateway", 0),
    ("Accounts", 0),
    ("Rooms", 1),
    ("Bookings", 1),
    ("Calendar", 1),
    ("Payments", 2),
    ("Invoices", 2),
    ("Mail", 3),
    ("Search", 3),
    ("Audit", 3),
];
const CALLS: [Link; 13] = [(0, 1), (0, 2), (0, 3), (0, 8), (2, 3), (3, 4), (2, 4), (3, 5), (5, 6), (6, 7), (3, 7), (1, 9), (5, 9)];
const SMALL: [Point; 9] =
    [[40.0, 2.0], [85.0, 3.0], [110.0, 2.5], [150.0, 5.0], [190.0, 4.0], [230.0, 7.0], [260.0, 6.0], [310.0, 9.0], [340.0, 8.0]];
const LARGE: [Point; 7] = [[300.0, 13.0], [380.0, 12.0], [450.0, 17.0], [520.0, 16.0], [610.0, 22.0], [700.0, 21.0], [780.0, 27.0]];

/// Commits for each day of 26 weeks: fewer at weekends, with a quiet time in the middle.
fn commits() -> Vec<f32> {
    (0..182u32)
        .map(|day| {
            let noise = (day.wrapping_mul(2_654_435_761) >> 20) % 9;
            let quiet = (84..98).contains(&day);
            let weekend = day % 7 > 4;
            if quiet || weekend && noise < 7 { 0.0 } else { noise as f32 }
        })
        .collect()
}

/// Lines and hours of 400 reviews: most are small, and the hours rise with the lines.
fn reviews() -> Vec<Point> {
    let noise = |i: u32, salt: u32| {
        let mixed = (i * 8 + salt).wrapping_mul(2_654_435_761);
        let mixed = (mixed ^ (mixed >> 15)).wrapping_mul(2_246_822_519);
        ((mixed ^ (mixed >> 13)) >> 16) as f32 / 65_536.0
    };
    (0..400)
        .map(|i| {
            let lines = (noise(i, 1) + noise(i, 2) + noise(i, 3)) / 3.0 * 700.0 + 50.0;
            [lines, 3.0 + lines / 34.0 + (noise(i, 4) + noise(i, 5) - 1.0) * 9.0].map(|v| v.max(2.0))
        })
        .collect()
}

const FOLDERS: [(&str, &[Item]); 3] = [
    ("Client", &[("Board", 21.0), ("Forms", 14.0), ("Rows", 9.0), ("Icons", 8.0)]),
    ("Services", &[("Rooms", 17.0), ("Mail", 11.0), ("Search", 8.0)]),
    ("Tests", &[("Unit", 12.0), ("Screens", 8.0)]),
];
const TEAM: [(&str, usize, Option<usize>); 17] = [
    ("Platform", 4, None),
    ("Client", 0, Some(0)),
    ("Services", 1, Some(0)),
    ("Quality", 2, Some(0)),
    ("Board", 0, Some(1)),
    ("Forms", 0, Some(1)),
    ("Themes", 0, Some(1)),
    ("Icons", 0, Some(1)),
    ("Rooms", 1, Some(2)),
    ("Mail", 1, Some(2)),
    ("Search", 1, Some(2)),
    ("Payments", 1, Some(2)),
    ("Audit", 1, Some(2)),
    ("Unit", 2, Some(3)),
    ("Screens", 2, Some(3)),
    ("Access", 2, Some(3)),
    ("Speed", 2, Some(3)),
];
/// Users for each country: short name, column, row and value.
const COUNTRIES: [(&str, usize, usize, f32); 31] = [
    ("IS", 0, 0, 2.0),
    ("NO", 4, 0, 14.0),
    ("SE", 5, 0, 22.0),
    ("FI", 6, 0, 12.0),
    ("EE", 6, 1, 6.0),
    ("IE", 1, 2, 11.0),
    ("GB", 2, 2, 41.0),
    ("DK", 4, 1, 13.0),
    ("LV", 6, 2, 4.0),
    ("LT", 7, 2, 5.0),
    ("NL", 3, 2, 27.0),
    ("DE", 4, 2, 48.0),
    ("PL", 5, 2, 29.0),
    ("BE", 2, 3, 16.0),
    ("LU", 3, 3, 3.0),
    ("CZ", 4, 3, 15.0),
    ("SK", 5, 3, 8.0),
    ("UA", 6, 3, 18.0),
    ("FR", 2, 4, 38.0),
    ("CH", 3, 4, 19.0),
    ("AT", 4, 4, 14.0),
    ("HU", 5, 4, 10.0),
    ("RO", 6, 4, 13.0),
    ("PT", 0, 5, 12.0),
    ("ES", 1, 5, 31.0),
    ("IT", 3, 5, 28.0),
    ("SI", 4, 5, 4.0),
    ("HR", 5, 5, 6.0),
    ("RS", 6, 5, 7.0),
    ("BG", 7, 5, 8.0),
    ("GR", 6, 6, 9.0),
];

pub static EXAMPLES: &[Example] = &[
    chart(Purpose::Compare, "Bar chart", "One value for each name", "bar_charts::bars", |k, size, name| bars(k, size, name, &PROJECTS)),
    chart(Purpose::Compare, "Row chart", "One value for each long name", "bar_charts::row_bars", |k, size, name| {
        let waits = [
            ("Wait for a review", 31.0),
            ("Wait for a build", 22.0),
            ("Merge conflict", 14.0),
            ("Open question", 9.0),
            ("Failed check", 6.0),
        ];
        row_bars(k, size, name, &waits)
    }),
    chart(Purpose::Compare, "Grouped bars", "Several values for each name", "bar_charts::grouped_bars", |k, size, name| {
        grouped_bars(k, size, name, &SPRINTS, &WORK)
    }),
    chart(Purpose::Compare, "Stacked bars", "Totals and their parts", "bar_charts::stacked_bars", |k, size, name| {
        stacked_bars(k, size, name, &SPRINTS, &WORK, false)
    }),
    chart(Purpose::Compare, "100% stacked bars", "The mix, without the totals", "bar_charts::stacked_bars", |k, size, name| {
        stacked_bars(k, size, name, &SPRINTS, &WORK, true)
    }),
    chart(Purpose::Compare, "Lollipop chart", "Many rows with little ink", "bar_charts::lollipops", |k, size, name| {
        lollipops(k, size, name, &PROJECTS)
    }),
    chart(Purpose::Compare, "Bullet chart", "A value against its target", "bar_charts::bullets", |k, size, name| {
        let goals = [
            Bullet { name: "Stories done", value: 34.0, target: 30.0, full: 48.0 },
            Bullet { name: "Bugs closed", value: 18.0, target: 26.0, full: 32.0 },
            Bullet { name: "Reviews in one day", value: 41.0, target: 38.0, full: 50.0 },
        ];
        bullets(k, size, name, &goals)
    }),
    chart(Purpose::Compare, "Dumbbell chart", "Two values and the gap between them", "point_charts::ranges", |k, size, name| {
        let hours = [("Orchard", 9.0, 5.0), ("Lantern", 16.0, 11.0), ("Compass", 4.0, 3.0), ("Harbour", 14.0, 19.0), ("Signal", 12.0, 7.0)];
        ranges(k, size, name, ["Last year", "This year"], &hours)
    }),
    chart(Purpose::Compare, "Waterfall", "How a total changes step by step", "bar_charts::waterfall", |k, size, name| {
        let steps = [("New", 18.0), ("Split", 7.0), ("Done", -26.0), ("Removed", -5.0)];
        waterfall(k, size, name, ("Start", 40.0), &steps, "End")
    }),
    chart(Purpose::Compare, "Radar chart", "Profiles over the same qualities", "round_charts::radar", |k, size, name| {
        let axes = ["Speed", "Tests", "Docs", "Reviews", "Access"];
        radar(k, size, name, &axes, 10.0, &[("Orchard", &[8.0, 6.0, 5.0, 9.0, 7.0]), ("Lantern", &[5.0, 9.0, 8.0, 6.0, 4.0])])
    }),
    diagram(Purpose::Compare, "XY chart", "Bars and a line on the same axes", text::XY),
    chart(Purpose::Compare, "Pareto chart", "The few causes of most of the effect", "compare_charts::pareto", |k, size, name| {
        pareto(k, size, name, &[("Flaky", 46.0), ("Types", 24.0), ("Lint", 13.0), ("Network", 9.0), ("Disk", 5.0), ("Other", 3.0)])
    }),
    chart(Purpose::Compare, "Population pyramid", "Two sides for each group", "compare_charts::mirror_bars", |k, size, name| {
        let ages =
            [("0-1 day", 42.0, 31.0), ("2-3 days", 28.0, 34.0), ("4-7 days", 17.0, 22.0), ("1-2 weeks", 9.0, 14.0), ("Older", 4.0, 11.0)];
        mirror_bars(k, size, name, ["Orchard", "Lantern"], &ages)
    }),
    chart(Purpose::Compare, "Tile map", "A value for each place", "matrix_charts::tile_map", |k, size, name| {
        tile_map(k, size, name, &COUNTRIES)
    }),
    chart(Purpose::Trend, "Line chart", "Several values over time", "line_charts::lines", |k, size, name| {
        let list = VISITS.map(|(name, values)| Line { name, values, dashed: false });
        lines(k, size, name, &MONTHS, &list[..3])
    }),
    chart(Purpose::Trend, "Burndown", "The work that stays, against the plan", "line_charts::lines", |k, size, name| {
        let days = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "10"];
        let left = [60.0, 58.0, 55.0, 49.0, 48.0, 39.0, 33.0];
        let plan = [60.0, 53.3, 46.7, 40.0, 33.3, 26.7, 20.0, 13.3, 6.7, 0.0];
        let list = [Line { name: "Points left", values: &left, dashed: false }, Line { name: "Plan", values: &plan, dashed: true }];
        lines(k, size, name, &days, &list)
    }),
    chart(Purpose::Trend, "Area chart", "The amount of one value over time", "line_charts::areas", |k, size, name| {
        areas(k, size, name, &MONTHS, &VISITS[..1], Stack::Sum)
    }),
    chart(Purpose::Trend, "Stacked areas", "A total over time and its parts", "line_charts::areas", |k, size, name| {
        areas(k, size, name, &MONTHS, &VISITS, Stack::Sum)
    }),
    chart(Purpose::Trend, "100% stacked areas", "How a mix changes over time", "line_charts::areas", |k, size, name| {
        areas(k, size, name, &MONTHS, &VISITS, Stack::Share)
    }),
    chart(Purpose::Trend, "Stream graph", "How parts grow and shrink", "line_charts::areas", |k, size, name| {
        areas(k, size, name, &MONTHS, &VISITS, Stack::Stream)
    }),
    chart(Purpose::Trend, "Sparklines", "Many small trends below each other", "line_charts::sparklines", |k, size, name| {
        sparklines(k, size, name, &VISITS)
    }),
    chart(Purpose::Trend, "Slope chart", "Two moments for each name", "line_charts::slopes", |k, size, name| {
        let list = [("Orchard", 42.0, 58.0), ("Lantern", 36.0, 31.0), ("Compass", 24.0, 40.0), ("Harbour", 20.0, 12.0)];
        slopes(k, size, name, ["2025", "2026"], &list)
    }),
    chart(Purpose::Trend, "Candlesticks", "First, highest, lowest and last value", "line_charts::candles", |k, size, name| {
        let list = [
            ("1", 52.0, 58.0, 50.0, 56.0),
            ("2", 56.0, 61.0, 54.0, 60.0),
            ("3", 60.0, 62.0, 53.0, 54.0),
            ("4", 54.0, 57.0, 48.0, 50.0),
            ("5", 50.0, 59.0, 49.0, 58.0),
            ("6", 58.0, 66.0, 57.0, 65.0),
            ("7", 65.0, 68.0, 61.0, 62.0),
            ("8", 62.0, 71.0, 61.0, 70.0),
            ("9", 70.0, 72.0, 64.0, 66.0),
            ("10", 66.0, 75.0, 65.0, 74.0),
        ];
        candles(k, size, name, &list.map(|(name, open, high, low, close)| Candle { name, open, high, low, close }))
    }),
    chart(Purpose::Trend, "Step line", "A value that jumps", "change_charts::steps", |k, size, name| {
        steps(k, size, name, &MONTHS, &[10.0, 10.0, 15.0, 15.0, 15.0, 25.0, 20.0, 20.0])
    }),
    chart(Purpose::Trend, "Bump chart", "How ranks change", "change_charts::bumps", |k, size, name| {
        let list: [(&str, &[usize]); 5] = [
            ("Orchard", &[2, 1, 1, 2, 1]),
            ("Lantern", &[1, 2, 3, 3, 4]),
            ("Compass", &[4, 4, 2, 1, 2]),
            ("Harbour", &[3, 3, 4, 5, 5]),
            ("Signal", &[5, 5, 5, 4, 3]),
        ];
        bumps(k, size, name, &MONTHS[..5], &list)
    }),
    chart(Purpose::Trend, "Forecast", "What can come next, with its range", "change_charts::forecast", |k, size, name| {
        let guess = [[43.0, 46.0, 49.0], [44.0, 51.0, 57.0], [46.0, 55.0, 65.0]];
        forecast(k, size, name, ["Measured", "Forecast"], &MONTHS, &[20.0, 24.0, 30.0, 34.0, 41.0], &guess)
    }),
    chart(Purpose::Parts, "Donut", "Parts with the total in the middle", "round_charts::donut", |k, size, name| {
        donut(k, size, name, "items", &KINDS)
    }),
    diagram(Purpose::Parts, "Pie chart", "Parts of one whole", text::PIE),
    chart(Purpose::Parts, "Rose chart", "Parts as slices of the same angle", "round_charts::rose", |k, size, name| {
        rose(k, size, name, &KINDS)
    }),
    chart(Purpose::Parts, "Radial bars", "Progress of several goals", "round_charts::radial_bars", |k, size, name| {
        radial_bars(k, size, name, 100.0, &[("Build", 92.0), ("Tests", 74.0), ("Docs", 48.0), ("Access", 61.0)])
    }),
    chart(Purpose::Parts, "Gauge", "One value and the zone it is in", "round_charts::gauge", |k, size, name| {
        gauge(k, size, name, 72.0, &[("Low", 40.0), ("Fair", 65.0), ("Good", 85.0), ("High", 100.0)])
    }),
    chart(Purpose::Parts, "Progress line", "The parts of one total on one line", "line_charts::progress", |k, size, name| {
        progress(k, size, name, &[("Done", 46.0), ("In review", 14.0), ("Active", 22.0), ("New", 18.0)])
    }),
    chart(Purpose::Parts, "Treemap", "Many parts as boxes", "grid_charts::treemap", |k, size, name| {
        let list = [
            ("Interface", 34.0),
            ("Services", 26.0),
            ("Tests", 18.0),
            ("Data", 12.0),
            ("Scripts", 7.0),
            ("Docs", 6.0),
            ("Styles", 5.0),
            ("Config", 3.0),
        ];
        treemap(k, size, name, &list)
    }),
    chart(Purpose::Parts, "Sunburst", "Parts of parts", "round_charts::sunburst", |k, size, name| {
        let groups: [(&str, &[(&str, f32)]); 3] = [
            ("Orchard", &[("Stories", 18.0), ("Bugs", 11.0)]),
            ("Lantern", &[("Stories", 9.0), ("Bugs", 14.0)]),
            ("Compass", &[("Stories", 12.0), ("Bugs", 4.0)]),
        ];
        sunburst(k, size, name, &groups)
    }),
    chart(Purpose::Parts, "Waffle chart", "Each cell is 1%", "grid_charts::waffle", |k, size, name| waffle(k, size, name, &KINDS)),
    chart(Purpose::Parts, "Funnel", "How many stay after each step", "bar_charts::funnel", |k, size, name| {
        funnel(k, size, name, &[("Opened", 240.0), ("Reviewed", 196.0), ("Approved", 148.0), ("Merged", 131.0), ("Released", 64.0)])
    }),
    chart(Purpose::Parts, "Mosaic chart", "Two shares at the same time", "compare_charts::mosaic", |k, size, name| {
        let series: [Series; 3] = [("Done", &[24.0, 12.0, 17.0, 6.0]), ("Active", &[11.0, 14.0, 5.0, 4.0]), ("New", &[7.0, 9.0, 4.0, 8.0])];
        mosaic(k, size, name, &["Orchard", "Lantern", "Compass", "Harbour"], &series)
    }),
    chart(Purpose::Parts, "Circle packing", "Groups and their parts as circles", "hierarchy_charts::circle_pack", |k, size, name| {
        circle_pack(k, size, name, &FOLDERS)
    }),
    chart(Purpose::Parts, "Pyramid", "Levels on a wide base", "hierarchy_charts::pyramid", |k, size, name| {
        pyramid(k, size, name, &[("By hand", 12.0), ("End to end", 48.0), ("Screens", 190.0), ("Unit tests", 720.0)])
    }),
    chart(Purpose::Parts, "Word cloud", "How often each word occurs", "matrix_charts::word_cloud", |k, size, name| {
        let list = [
            ("review", 64.0),
            ("build", 51.0),
            ("release", 44.0),
            ("tests", 40.0),
            ("branch", 31.0),
            ("merge", 29.0),
            ("sprint", 27.0),
            ("comment", 24.0),
            ("conflict", 21.0),
            ("bug", 20.0),
            ("story", 18.0),
            ("search", 15.0),
            ("owner", 14.0),
            ("draft", 12.0),
            ("vote", 11.0),
            ("label", 9.0),
            ("board", 8.0),
            ("query", 7.0),
            ("epic", 6.0),
            ("fix", 5.0),
        ];
        word_cloud(k, size, name, &list)
    }),
    chart(Purpose::Spread, "Histogram", "How often each range occurs", "bar_charts::histogram", |k, size, name| {
        histogram(k, size, name, &BUILDS, 12)
    }),
    chart(Purpose::Spread, "Box plot", "The middle half and the far values", "point_charts::box_plot", |k, size, name| {
        box_plot(k, size, name, &HOURS)
    }),
    chart(Purpose::Spread, "Violin plot", "The shape of each group", "point_charts::violins", |k, size, name| {
        violins(k, size, name, &HOURS)
    }),
    chart(Purpose::Spread, "Strip plot", "Every value as a dot", "point_charts::strips", |k, size, name| strips(k, size, name, &HOURS)),
    chart(Purpose::Spread, "Ridgeline", "Shapes one behind the other", "change_charts::ridges", |k, size, name| {
        ridges(k, size, name, &HOURS)
    }),
    chart(Purpose::Spread, "Cumulative curve", "The share at or below a value", "change_charts::cumulative", |k, size, name| {
        cumulative(k, size, name, "Hours", &HOURS[..3])
    }),
    chart(Purpose::Spread, "Error bars", "A value and how sure it is", "compare_charts::error_bars", |k, size, name| {
        let list = [("Orchard", 6.8, 4.9, 9.2), ("Lantern", 11.8, 9.9, 13.6), ("Compass", 3.4, 2.5, 4.4), ("Harbour", 14.1, 10.8, 17.5)];
        error_bars(k, size, name, &list)
    }),
    chart(Purpose::Spread, "Hexbin", "Where many points are dense", "matrix_charts::hexagons", |k, size, name| {
        hexagons(k, size, name, ["Lines", "Hours"], &reviews())
    }),
    chart(Purpose::Relation, "Scatter plot", "How two values belong together", "point_charts::scatter", |k, size, name| {
        scatter(k, size, name, ["Lines", "Hours"], &[("Small team", &SMALL), ("Large team", &LARGE)])
    }),
    chart(Purpose::Relation, "Bubble chart", "Three values for each name", "point_charts::bubbles", |k, size, name| {
        let list = [
            ("Orchard", 12.0, 42.0, 30.0),
            ("Lantern", 30.0, 32.0, 18.0),
            ("Compass", 16.0, 15.0, 9.0),
            ("Harbour", 40.0, 48.0, 22.0),
            ("Signal", 45.0, 20.0, 5.0),
        ];
        bubbles(k, size, name, ["Age", "Open items"], &list)
    }),
    chart(Purpose::Relation, "Heatmap", "A value for each pair", "grid_charts::heatmap", |k, size, name| {
        let hours = ["08", "10", "12", "14", "16", "18"];
        let values: [&[f32]; 5] = [
            &[2.0, 9.0, 4.0, 11.0, 8.0, 1.0],
            &[3.0, 12.0, 6.0, 14.0, 10.0, 2.0],
            &[1.0, 8.0, 5.0, 16.0, 12.0, 4.0],
            &[4.0, 11.0, 3.0, 9.0, 13.0, 3.0],
            &[2.0, 7.0, 2.0, 6.0, 3.0, 0.0],
        ];
        heatmap(k, size, name, &DAYS, &hours, &values)
    }),
    chart(Purpose::Relation, "Parallel coordinates", "Rows through many scales", "line_charts::parallels", |k, size, name| {
        let list: [(usize, &[f32]); 7] = [
            (0, &[12.0, 82.0, 4.0, 9.0]),
            (0, &[15.0, 88.0, 5.0, 8.0]),
            (0, &[18.0, 79.0, 7.0, 9.5]),
            (0, &[11.0, 91.0, 3.0, 8.5]),
            (1, &[34.0, 61.0, 14.0, 6.0]),
            (1, &[39.0, 55.0, 17.0, 5.0]),
            (1, &[30.0, 64.0, 12.0, 6.5]),
        ];
        parallels(k, size, name, &["Files", "Tests", "Hours", "Score"], &["Merged", "Sent back"], &list)
    }),
    diagram(Purpose::Relation, "Quadrant chart", "Two values that make four fields", text::QUADRANT),
    chart(Purpose::Relation, "Venn diagram", "What three sets share", "round_charts::venn", |k, size, name| {
        venn(k, size, name, ["Web", "Desktop", "Mobile"], [42.0, 31.0, 18.0], [12.0, 6.0, 9.0], 5.0)
    }),
    chart(Purpose::Relation, "Chord diagram", "How much goes between groups", "round_charts::chord", |k, size, name| {
        let flows: [&[f32]; 4] = [&[0.0, 14.0, 8.0, 5.0], &[9.0, 0.0, 11.0, 3.0], &[6.0, 7.0, 0.0, 10.0], &[2.0, 4.0, 9.0, 0.0]];
        chord(k, size, name, &["Orchard", "Lantern", "Compass", "Harbour"], &flows)
    }),
    chart(Purpose::Relation, "Network graph", "Things and their links", "graph_charts::network", |k, size, name| {
        network(k, size, name, &SERVICES, &CALLS)
    }),
    chart(Purpose::Relation, "Arc diagram", "Links between things on one line", "graph_charts::arcs", |k, size, name| {
        arcs(k, size, name, &SERVICES, &CALLS)
    }),
    chart(Purpose::Relation, "Correlation matrix", "Which values rise together", "matrix_charts::correlations", |k, size, name| {
        let values: [&[f32]; 5] = [
            &[1.0, 0.82, 0.64, -0.35, 0.12],
            &[0.82, 1.0, 0.71, -0.48, 0.05],
            &[0.64, 0.71, 1.0, -0.66, -0.2],
            &[-0.35, -0.48, -0.66, 1.0, 0.31],
            &[0.12, 0.05, -0.2, 0.31, 1.0],
        ];
        correlations(k, size, name, &["Lines", "Files", "Hours", "Score", "Tests"], &values)
    }),
    chart(Purpose::Relation, "Punch card", "Busy times as dots", "matrix_charts::punch_card", |k, size, name| {
        let values: [&[f32]; 5] = [
            &[1.0, 9.0, 12.0, 3.0, 11.0, 7.0, 1.0],
            &[2.0, 12.0, 15.0, 4.0, 14.0, 9.0, 2.0],
            &[1.0, 8.0, 11.0, 5.0, 18.0, 12.0, 4.0],
            &[3.0, 11.0, 13.0, 3.0, 10.0, 13.0, 3.0],
            &[2.0, 7.0, 9.0, 2.0, 6.0, 3.0, 0.0],
        ];
        punch_card(k, size, name, &DAYS, &["06", "08", "10", "12", "14", "16", "18"], &values)
    }),
    chart(Purpose::Relation, "Adjacency matrix", "The links of a graph as a table", "matrix_charts::link_matrix", |k, size, name| {
        link_matrix(k, size, name, &SERVICES, &CALLS)
    }),
    diagram(Purpose::Flow, "Flowchart", "Steps and decisions", text::FLOW),
    diagram(Purpose::Flow, "Sequence diagram", "Messages in their order", text::SEQUENCE),
    diagram(Purpose::Flow, "State diagram", "States and what changes them", text::STATE),
    diagram(Purpose::Flow, "Sankey diagram", "Where an amount goes", text::SANKEY),
    diagram(Purpose::Flow, "Git graph", "Branches and merges", text::GIT),
    diagram(Purpose::Flow, "User journey", "How each step feels", text::JOURNEY),
    diagram(Purpose::Flow, "Block diagram", "Parts of a system in a grid", text::BLOCK),
    chart(Purpose::Flow, "Swimlanes", "Who does each step", "hierarchy_charts::swimlanes", |k, size, name| {
        let steps = [("Open", 0, 0), ("Check", 1, 1), ("Review", 2, 2), ("Reply", 0, 3), ("Merge", 1, 3)];
        swimlanes(k, size, name, &["Author", "Pipeline", "Reviewer"], &steps, &[(0, 1), (1, 2), (2, 3), (2, 4)])
    }),
    chart(Purpose::Flow, "Cycle diagram", "Steps that start again", "hierarchy_charts::cycle", |k, size, name| {
        cycle(k, size, name, &["Plan", "Build", "Review", "Release", "Measure"])
    }),
    chart(Purpose::Structure, "Tree", "What belongs to what", "graph_charts::org_tree", |k, size, name| {
        let nodes = [
            ("Platform", 0, None),
            ("Web", 1, Some(0)),
            ("Services", 2, Some(0)),
            ("Design", 1, Some(1)),
            ("Client", 1, Some(1)),
            ("Rooms", 2, Some(2)),
            ("Mail", 2, Some(2)),
        ];
        org_tree(k, size, name, &nodes)
    }),
    diagram(Purpose::Structure, "Mind map", "Ideas around one topic", text::MIND),
    diagram(Purpose::Structure, "Class diagram", "Types and how they are related", text::CLASS),
    diagram(Purpose::Structure, "Entity relationship", "Tables and their keys", text::ENTITY),
    diagram(Purpose::Structure, "Requirement diagram", "Needs and what meets them", text::REQUIREMENT),
    diagram(Purpose::Structure, "C4 context", "People and systems", text::CONTEXT),
    chart(Purpose::Structure, "Radial tree", "A wide tree around its root", "hierarchy_charts::radial_tree", |k, size, name| {
        radial_tree(k, size, name, &TEAM)
    }),
    chart(Purpose::Structure, "Icicle", "Levels side by side", "hierarchy_charts::icicle", |k, size, name| {
        icicle(k, size, name, "All files", &FOLDERS)
    }),
    chart(Purpose::Structure, "Fishbone", "The causes of one effect", "hierarchy_charts::fishbone", |k, size, name| {
        let causes: [(&str, &[&str]); 6] = [
            ("People", &["New team", "Few owners"]),
            ("Tools", &["Old cache", "Slow disk"]),
            ("Process", &["Late review", "Big changes"]),
            ("Tests", &["Flaky", "No data"]),
            ("Code", &["Long file", "No types"]),
            ("Network", &["Timeouts", "Old proxy"]),
        ];
        fishbone(k, size, name, "Slow build", &causes)
    }),
    diagram(Purpose::Time, "Gantt chart", "Tasks on a calendar", text::GANTT),
    diagram(Purpose::Time, "Timeline", "Events in their order", text::TIMELINE),
    chart(Purpose::Time, "Calendar heatmap", "One cell for each day", "grid_charts::calendar", |k, size, name| {
        calendar(k, size, name, &commits(), &[(0, "Jan"), (5, "Feb"), (9, "Mar"), (13, "Apr"), (18, "May"), (22, "Jun")])
    }),
];
