//! Times the real reads of the app. Reads only. Prints routes and times, never names or tokens.
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use xtstack_core::accounts::account_desk::Desk;
use xtstack_core::ado_http::cache::{Cache, Cached};
use xtstack_core::ado_http::client::{HttpRequest, HttpResponse, Transport, UreqTransport};
use xtstack_core::ado_http::memo::Memo;
use xtstack_core::ado_http::read_helpers::Limits;
use xtstack_core::ado_http::reuse::Reuse;
use xtstack_core::data::read_dispatch::Read;
use xtstack_core::data::{live_pulse, read_snapshot};
use xtstack_core::home::read_home;
use xtstack_core::home::read_home::HomeAsk;
use xtstack_core::pull_requests::read_pr_files;
use xtstack_core::work_items::{read_item, read_item_lists};
use xtstack_platform::{folders::Folders, vault::Keychain};

type Row = (String, f64, f64, usize, u16, Option<u64>);

struct Timed(UreqTransport, Arc<Mutex<Vec<Row>>>, Arc<Mutex<f64>>, Instant);

fn route(url: &str) -> String {
    let (path, query) = url.split_once('?').unwrap_or((url, ""));
    let path = path.split("/_apis/").nth(1).unwrap_or("?");
    let mut out: Vec<&str> =
        path.split('/').map(|p| if p.len() > 24 || p.chars().any(|c| c.is_ascii_digit()) || p.contains('%') { "*" } else { p }).collect();
    if out.first() == Some(&"git") && out.get(1) == Some(&"repositories") && out.len() > 2 {
        out[2] = "*";
    }
    let status = query.split('&').find_map(|q| q.strip_prefix("searchCriteria.status=")).map(|s| format!(" [{s}]")).unwrap_or_default();
    format!("{}{status}", out.join("/"))
}

impl Transport for Timed {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, String> {
        let start = self.3.elapsed().as_secs_f64();
        let reply = self.0.send(request);
        let end = self.3.elapsed().as_secs_f64();
        let (size, status, wait) = reply.as_ref().map_or((0, 0, None), |r| (r.body.len(), r.status, r.retry_after));
        self.1.lock().unwrap().push((route(&request.url), start, end, size, status, wait));
        reply
    }
    fn pause(&self, duration: Duration) {
        *self.2.lock().unwrap() += duration.as_secs_f64();
        self.0.pause(duration);
    }
    fn memo(&self) -> Option<&Memo> {
        self.0.memo()
    }
    fn cache(&self) -> Option<&Cache> {
        self.0.cache()
    }
}

fn main() {
    let folders = Folders::find().expect("folders");
    let rows: Arc<Mutex<Vec<Row>>> = Arc::default();
    let paused: Arc<Mutex<f64>> = Arc::default();
    let web = Reuse::new(Cached::new(Timed(UreqTransport::new(true), rows.clone(), paused.clone(), Instant::now())));
    let desk = Desk::new(Arc::new(web), Arc::new(Keychain), &folders.config, None, || String::new());
    let step = |name: &str, work: &mut dyn FnMut() -> String| {
        rows.lock().unwrap().clear();
        *paused.lock().unwrap() = 0.0;
        let start = Instant::now();
        let note = work();
        let wall = start.elapsed().as_secs_f64();
        let rows = rows.lock().unwrap();
        let bytes: usize = rows.iter().map(|r| r.3).sum();
        println!(
            "\n== {name}: {wall:.2} s, {} requests, {} KB, {} throttled, {} retry-after, slept {:.1} s | {note}",
            rows.len(),
            bytes / 1024,
            rows.iter().filter(|r| r.4 == 429 || r.4 == 503).count(),
            rows.iter().filter(|r| r.5.is_some()).count(),
            *paused.lock().unwrap()
        );
        let zero = rows.iter().map(|r| r.1).fold(f64::MAX, f64::min);
        let mut by: BTreeMap<&str, Vec<&Row>> = BTreeMap::new();
        for row in rows.iter() {
            by.entry(&row.0).or_default().push(row);
        }
        let mut by: Vec<_> = by.into_iter().collect();
        by.sort_by(|a, b| a.1.iter().map(|r| r.1).fold(f64::MAX, f64::min).total_cmp(&b.1.iter().map(|r| r.1).fold(f64::MAX, f64::min)));
        for (route, all) in by {
            let mut each: Vec<f64> = all.iter().map(|r| r.2 - r.1).collect();
            each.sort_by(f64::total_cmp);
            println!(
                "{:4}x {:62} {:5.2}..{:5.2} s  median {:4.0} ms  max {:5.0} ms  {:6} KB  status {:?}",
                all.len(),
                route,
                all.iter().map(|r| r.1).fold(f64::MAX, f64::min) - zero,
                all.iter().map(|r| r.2).fold(0.0, f64::max) - zero,
                each[each.len() / 2] * 1e3,
                each[each.len() - 1] * 1e3,
                all.iter().map(|r| r.3).sum::<usize>() / 1024,
                all.iter().map(|r| r.4).collect::<std::collections::BTreeSet<_>>()
            );
        }
    };
    let mut snap = None;
    step("snapshot, cold", &mut || {
        let start = Instant::now();
        let shown = std::cell::Cell::new(0.0);
        let early = |_| shown.set(start.elapsed().as_secs_f64());
        let s = read_snapshot::load_snapshot_early(desk.transport(), desk.connections().expect("accounts"), Some(&early)).0;
        let note = format!(
            "lists shown at {:.2} s, {} items, {} PRs ({} active), {} errors",
            shown.get(),
            s.work_items.len(),
            s.pull_requests.len(),
            s.pull_requests.iter().filter(|p| p.status == xtstack_core::model::PrStatus::Active).count(),
            s.errors.len()
        );
        snap = Some(s);
        note
    });
    let snap = snap.unwrap();
    let since = xtstack_core::dates::iso(xtstack_core::dates::day_start(
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64,
    ));
    let mut home = None;
    step("home deep, cold", &mut || {
        desk.transport().forget();
        let ask = HomeAsk { since: since.clone(), deep: true, ..HomeAsk::default() };
        let h = read_home::load_home_with(desk.transport(), desk.connections().unwrap(), &ask).data;
        let note = format!("{} PRs, {} items, {} problems", h.prs.len(), h.items.len(), h.problems.len());
        home = Some(h);
        note
    });
    let before = home.unwrap();
    step("home light poll", &mut || {
        desk.transport().stale();
        let ask = HomeAsk { since: since.clone(), before: Some(Box::new(before.clone())), ..HomeAsk::default() };
        read_home::load_home_with(desk.transport(), desk.connections().unwrap(), &ask);
        String::new()
    });
    step("work item lists only", &mut || {
        desk.transport().stale();
        {
            let lists = read_item_lists::load_items_with(desk.transport(), &desk.connections().unwrap(), &[]);
            format!("{} items, {} missing", lists.items.len(), lists.missing.len())
        }
    });
    let key = snap.pull_requests.iter().find(|p| p.status == xtstack_core::model::PrStatus::Active).map(|p| p.key());
    let look = |prs: bool, days: i64| live_pulse::PulseAsk {
        since: xtstack_core::dates::iso(
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64 - days * 86_400_000 - 60_000,
        ),
        items: snap.work_items.iter().map(|i| (i.org.clone(), i.id)).collect(),
        prs,
        threads: key.iter().cloned().collect(),
        ..Default::default()
    };
    for (name, prs, days) in [
        ("pulse, first", false, 0),
        ("pulse, nothing new", false, 0),
        ("pulse, 7 days of changes", false, 7),
        ("pulse with PR lists", true, 0),
    ] {
        step(name, &mut || {
            let p = live_pulse::load_pulse_with(desk.transport(), desk.connections().unwrap(), &look(prs, days));
            format!("{} items, {:?} PRs, {} talks, failed {}", p.items.len(), p.prs.map(|p| p.len()), p.threads.len(), p.failed)
                + &format!(", {} in trouble", p.trouble.len())
        });
    }
    // `--soak`: five minutes at the pace of the app, to see if Azure DevOps slows it down.
    if std::env::args().any(|a| a == "--soak") {
        let active: Vec<_> =
            snap.pull_requests.iter().filter(|p| p.status == xtstack_core::model::PrStatus::Active).map(|p| p.key()).collect();
        step("five minutes of pulses", &mut || {
            let start = Instant::now();
            let (mut all, mut failed, mut lists, mut turn) = (Vec::new(), 0, -8.0, 0);
            while start.elapsed().as_secs() < 300 {
                let prs = start.elapsed().as_secs_f64() - lists >= 8.0;
                let mut ask = look(prs, 0);
                if prs {
                    lists = start.elapsed().as_secs_f64();
                    ask.threads.extend((0..12.min(active.len())).map(|i| active[(turn + i) % active.len()].clone()));
                    turn += 12;
                }
                let at = Instant::now();
                failed += usize::from(live_pulse::load_pulse_with(desk.transport(), desk.connections().unwrap(), &ask).failed);
                all.push(at.elapsed().as_secs_f64());
                std::thread::sleep(Duration::from_secs(2));
            }
            all.sort_by(f64::total_cmp);
            format!(
                "{} looks, {failed} failed, median {:.2} s, p95 {:.2} s, max {:.2} s",
                all.len(),
                all[all.len() / 2],
                all[all.len() * 95 / 100],
                all[all.len() - 1]
            )
        });
        return;
    }
    if let Some(pr) = snap.pull_requests.iter().find(|p| p.status == xtstack_core::model::PrStatus::Active).or(snap.pull_requests.first()) {
        step("open PR: files", &mut || {
            read_pr_files::load_pr_detail_with(desk.transport(), desk.connections().unwrap(), pr, Limits::default())
                .map(|d| format!("{} files", d.files.len()))
                .unwrap_or("failed".into())
        });
        step("open PR: overview", &mut || desk.read(&Read::Overview(pr.key())).map(|_| "ok").unwrap_or("failed").into());
    }
    if let Some(item) = snap.work_items.first() {
        step("open work item", &mut || {
            read_item::load_item_detail_with(desk.transport(), desk.connections().unwrap(), &item.reference())
                .map(|_| "ok")
                .unwrap_or("failed")
                .into()
        });
        step("work item form", &mut || desk.read(&Read::Form(item.reference())).map(|_| "ok").unwrap_or("failed").into());
    }
}
