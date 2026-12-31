//! Prints what each user action costs in Azure DevOps requests. No network, invented data.
//!
//! `cargo run -p xtstack-core --example ado_eval [-- --delay-ms 50] [--routes] [--direct]`
//!
//! `--direct` measures without the app's `Reuse` transport, to see what the reads ask for.
//!
//! Requests and repeats are exact. Bytes use invented payloads. Time is a simulated round
//! trip per request, so "trips" is the longest chain of requests that wait for each other.

#[path = "../tests/support/meter.rs"]
mod meter;
#[path = "../tests/support/world.rs"]
mod world;

use std::time::Duration;

use meter::{Call, Stats};
use world::{PLACES, actions, idle_hour};

const KB: f64 = 1024.0;

fn row(name: &str, s: &Stats, timed: bool) {
    let (asked, again) = s.item_asks();
    let time =
        if timed { format!("{:5} {:5} {:6}", s.peak, s.depth(), s.wall.as_millis()) } else { format!("{:>5} {:>5} {:>6}", "-", "-", "-") };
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

fn line(what: &str, before: usize, after: usize) {
    println!("{what:66} {before:6} -> {after:5}  -{:.0}%", 100.0 * (before - after) as f64 / before.max(1) as f64);
}

/// Not built: estimates from the calls of one idle hour, for the next steps.
fn what_if(lists: usize, deep: usize, hour: &Stats) {
    println!("\n== What-if for the idle hour: computed from the recorded calls, NOT implemented ==");
    let n = hour.requests();
    // With a watermark, an unchanged project is one reporting call, and nothing else for work items.
    let sync = PLACES.len() * (lists + deep);
    line("revisions watermark instead of wiql + batch", n, hour.without(is_items) + sync);
    let quiet = hour.without(|c| is_items(c) || c.route.starts_with("git/repositories") || c.route == "policy/evaluations");
    line("... + no per-PR reads in the background (on open, or on push)", n, quiet + sync);
    println!("  Only Service Hooks push (needs a public HTTPS relay) removes polling: {n} -> about 0.");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let delay = args.iter().position(|a| a == "--delay-ms").and_then(|at| args.get(at + 1)?.parse().ok()).unwrap_or(50);
    let all_routes = args.iter().any(|a| a == "--routes");
    let reuse = !args.iter().any(|a| a == "--direct");
    let measured = actions(Duration::from_millis(delay), reuse);
    let missing: Vec<&str> = measured.iter().flat_map(|m| m.stats.unanswered()).collect();
    assert!(missing.is_empty(), "the invented server has no answer for: {missing:#?}");

    println!("2 organizations, 2 PATs, 3 projects, 30 open items and 12 open PRs. Round trip {delay} ms.");
    println!("Transport: {}", if reuse { "Reuse (as in the app); actions are 30 s apart in one session" } else { "direct" });
    println!("conn = connectionData reads; exact = identical request repeated; same = same resource read again");
    println!("ids/again = work items asked for / asked for more than once; peak = requests in flight\n");
    println!(
        "{:30} {:>5} {:>4} {:>4} {:>5} {:>9} {:>8} {:>8} {:>5} {:>5} {:>6}",
        "action", "req", "conn", "exct", "same", "ids/again", "sent KB", "recv KB", "peak", "trips", "ms"
    );
    for m in &measured {
        row(m.name, &m.stats, true);
    }
    let (lists, deep, hour) = idle_hour(reuse);
    row("idle hour, nothing changes", &hour, false);
    println!("  = {lists} x list poll + {deep} x (deep poll + snapshot), run at the times of home::Pace");
    println!("  retries in all actions: {}", measured.iter().map(|m| m.stats.retries()).sum::<usize>());

    what_if(lists, deep, &hour);

    for m in &measured {
        if all_routes || ["startup", "open pull request"].contains(&m.name) {
            routes(m.name, &m.stats);
        }
    }
    routes("idle hour", &hour);
}
