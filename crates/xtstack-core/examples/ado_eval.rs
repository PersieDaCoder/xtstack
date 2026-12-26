//! Prints what each user action costs in Azure DevOps requests. No network, invented data.
//!
//! `cargo run -p xtstack-core --example ado_eval [-- --delay-ms 50] [--routes]`
//!
//! Requests and repeats are exact. Bytes use invented payloads. Time is a simulated round
//! trip per request, so "trips" is the longest chain of requests that wait for each other.

#[path = "../tests/support/meter.rs"]
mod meter;
#[path = "../tests/support/world.rs"]
mod world;

use std::time::Duration;

use meter::{Call, Stats};
use world::{Measured, PLACES, actions, idle_hour};

const KB: f64 = 1024.0;

fn row(name: &str, s: &Stats, timed: bool) {
    let (asked, again) = s.item_asks();
    let time = if timed { format!("{:5} {:5} {:6}", s.peak, s.depth(), s.wall.as_millis()) } else { format!("{:>5} {:>5} {:>6}", "-", "-", "-") };
    println!(
        "{name:30} {:5} {:4} {:4} {:5} {:4}/{:<4} {:8.1} {:8.1} {time}",
        s.requests(),
        s.identity_reads(),
        s.exact_repeats(),
        s.resource_repeats(),
        asked,
        again,
        s.sent() as f64 / KB,
        s.received() as f64 / KB,
    );
}

fn routes(name: &str, s: &Stats) {
    println!("\n-- {name}: {} requests --", s.requests());
    println!("{:>5} {:>9} {:>9}  method host route", "count", "sent KB", "recv KB");
    let mut rows: Vec<_> = s.routes().into_iter().collect();
    rows.sort_by_key(|(_, r)| std::cmp::Reverse(r.0));
    for (route, (count, sent, received)) in rows {
        println!("{count:5} {:9.1} {:9.1}  {route}", sent as f64 / KB, received as f64 / KB);
    }
}

fn is_items(c: &Call) -> bool {
    ["wit/wiql", "wit/workitemsbatch", "wit/workitemtypes"].contains(&c.route.as_str())
}

/// Reads that change rarely: who I am, project list, work item types, the current sprint.
fn is_static(c: &Call) -> bool {
    ["connectionData", "projects", "wit/workitemtypes", "work/teamsettings/iterations"].contains(&c.route.as_str())
}

fn line(what: &str, before: usize, after: usize) {
    let factor = if after == 0 { "inf".to_owned() } else { format!("{:.1}x", before as f64 / after as f64) };
    println!("{what:66} {before:6} -> {after:5}  {factor:>6}  -{:.0}%", 100.0 * (before - after) as f64 / before.max(1) as f64);
}

fn what_if(measured: &[Measured]) {
    let cost = |name: &str| &measured.iter().find(|m| m.name == name).expect(name).stats;
    let (lists, deep, hour) = idle_hour(measured);
    println!("\n== What-if: computed from the recorded calls, not implemented ==");
    for name in ["startup", "open work item", "open pull request", "home: poll, lists (2 min)"] {
        let s = cost(name);
        println!("{name}:");
        line("  identity (connectionData) cached per PAT", s.requests(), s.without(|c| c.route == "connectionData"));
        line("  same resource read once per action", s.requests(), s.requests() - s.resource_repeats());
        line("  both", s.requests(), s.once(|c| c.route == "connectionData"));
    }
    for name in ["open pull request", "compare iterations"] {
        let s = cost(name);
        line(&format!("{name}, seen before: blobs cached by SHA, identity cached"), s.requests(), s.once(|c| c.route == "connectionData" || c.route.ends_with("blobs/{sha}")));
    }
    let prs = cost("cli: pr list");
    let only = prs.once(|c| c.route == "connectionData" || c.route.starts_with("wit/") || c.route.starts_with("work/"));
    line("cli: pr list without work items, sprints and identity", prs.requests(), only);

    println!("idle hour ({lists} list polls + {deep} deep polls):");
    let n = hour.requests();
    line("  A identity cached", n, hour.without(|c| c.route == "connectionData"));
    line("  B static reads cached (identity, projects, types, sprint)", n, hour.without(is_static));
    let home_only = lists * cost("home: poll, lists (2 min)").requests() + deep * cost("home: poll, deep (5 min)").requests();
    line("  C deep tick feeds lists from Home, no second snapshot", n, home_only);
    let mut home = Stats::default();
    home.add(cost("home: poll, lists (2 min)"), lists);
    home.add(cost("home: poll, deep (5 min)"), deep);
    line("  B + C", n, home.without(is_static));
    // With a watermark, an unchanged project is one reporting call, and nothing else for work items.
    let sync = PLACES.len() * (lists + deep);
    let rest = home.without(|c| is_static(c) || is_items(c) || (c.route == "wit/workitemsbatch"));
    line("  B + C + revisions watermark (1 call per project per poll)", n, rest + sync);
    let slow = home.without(|c| is_static(c) || is_items(c) || (c.route.starts_with("git/repositories") || c.route == "policy/evaluations"));
    line("  ... + no per-PR reads in the background (on open, or on push)", n, slow + sync);
    // One org-wide reporting call and the PR lists only, every 10 minutes, window hidden or idle.
    let lists_only = home.without(|c| !c.route.starts_with("git/pullrequests"));
    let orgs = 2;
    line("  ... + org-wide watermark, 10 min cadence", n, lists_only / 5 + orgs * 6);
    println!("  Only Service Hooks push (needs a public HTTPS relay) removes polling: {n} -> about 0.");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let delay = args.iter().position(|a| a == "--delay-ms").and_then(|at| args.get(at + 1)?.parse().ok()).unwrap_or(50);
    let all_routes = args.iter().any(|a| a == "--routes");
    let measured = actions(Duration::from_millis(delay));
    let missing: Vec<&str> = measured.iter().flat_map(|m| m.stats.unanswered()).collect();
    assert!(missing.is_empty(), "the invented server has no answer for: {missing:#?}");

    println!("2 organizations, 2 PATs, 3 projects, 30 open items and 12 open PRs. Round trip {delay} ms.");
    println!("conn = connectionData reads; exact = identical request repeated; same = same resource read again");
    println!("ids/again = work items asked for / asked for more than once; peak = requests in flight\n");
    println!("{:30} {:>5} {:>4} {:>4} {:>5} {:>9} {:>8} {:>8} {:>5} {:>5} {:>6}", "action", "req", "conn", "exct", "same", "ids/again", "sent KB", "recv KB", "peak", "trips", "ms");
    for m in &measured {
        row(m.name, &m.stats, true);
    }
    let (lists, deep, hour) = idle_hour(&measured);
    row("idle hour, nothing changes", &hour, false);
    println!("  = {lists} x list poll + {deep} x (deep poll + snapshot), from home::Pace");
    println!("  retries in all actions: {}", measured.iter().map(|m| m.stats.retries()).sum::<usize>());

    what_if(&measured);

    for m in &measured {
        if all_routes || ["startup", "open work item", "open pull request"].contains(&m.name) {
            routes(m.name, &m.stats);
        }
    }
    routes("idle hour", &hour);
}
