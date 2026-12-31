#[path = "../tests/support/rune.rs"]
mod rune_check;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use rune_check::{fingerprint, through_rune};
use xtstack_core::accounts::credentials::import;
use xtstack_core::accounts::probe_connections::probe_connections;
use xtstack_core::ado_http::client::{AdoError, UreqTransport};
use xtstack_core::ado_http::read_helpers::Limits;
use xtstack_core::data::read_snapshot::load_snapshot_with;
use xtstack_core::html::{is_standard_issue, round_trip_issues, to_text};
use xtstack_core::model::{ChangedFile, Side, Thread};
use xtstack_core::pull_requests::read_pr_files::load_pr_detail_with;

const SAMPLE: usize = 200;

fn code(error: &AdoError) -> String {
    error.status.map_or_else(|| format!("{:?}", error.kind), |s| s.to_string())
}

fn fits(thread: &Thread, files: &[ChangedFile]) -> bool {
    let (Some(path), Some(line)) = (&thread.path, thread.line) else { return false };
    files.iter().any(|f| {
        let text = if thread.side == Side::Old { &f.old_text } else { &f.new_text };
        &f.path == path && line as usize <= text.lines().count()
    })
}

fn main() -> Result<(), String> {
    let path = std::env::args().nth(1).map(PathBuf::from).unwrap_or_else(|| {
        let home = std::env::var("HOME").unwrap_or_default();
        PathBuf::from(home).join(".config/xp-kb/ado-credentials.json")
    });
    let transport = UreqTransport::new(true);
    let found = import(&path)?;
    println!("PATs imported: {}, skipped: {}", found.connections.len(), found.problems.len());
    for problem in &found.problems {
        println!("  {problem}");
    }

    let probes = probe_connections(&transport, &found, SAMPLE);
    for probe in &probes {
        let identity = probe.identity.as_ref().map_or_else(code, |()| "200".into());
        let items = match &probe.my_items {
            Some(Ok(count)) => format!("200, {count} open items assigned"),
            Some(Err(error)) => code(error),
            None => "not run".into(),
        };
        println!("PAT {} @ {}: identity {identity}; my items {items}", probe.key, probe.org);
        if let Err(error) = &probe.identity {
            println!("  {}", error.hint);
        }
    }

    let started = std::time::Instant::now();
    let (snapshot, errors) = load_snapshot_with(&transport, import(&path)?);
    println!("snapshot loaded in {:.1} s", started.elapsed().as_secs_f64());
    let prs = &snapshot.pull_requests;
    let count = |f: &dyn Fn(&xtstack_core::model::PullRequest) -> bool| prs.iter().filter(|p| f(p)).count();
    println!(
        "snapshot: accounts {}, work items {}, pull requests {} (voting {}, required {}, draft {}, conflicts {}, with open threads {}), errors {}",
        snapshot.accounts.len(),
        snapshot.work_items.len(),
        prs.len(),
        count(&|p| p.my_vote.is_some()),
        count(&|p| p.required),
        count(&|p| p.draft),
        count(&|p| p.conflicts),
        count(&|p| p.open_threads > 0),
        errors.len(),
    );
    let mut per_org: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for item in &snapshot.work_items {
        per_org.entry(item.org.as_str()).or_default().0 += 1;
    }
    for pr in prs {
        per_org.entry(pr.org.as_str()).or_default().1 += 1;
    }
    for (org, (items, pulls)) in &per_org {
        println!("  {org}: work items {items}, pull requests {pulls}");
    }
    for error in &errors {
        println!("  error: PAT {} @ {}: {} -> {}", error.key, error.org, error.operation, code(error));
    }

    let mut detailed: BTreeMap<&str, usize> = BTreeMap::new();
    for pr in prs.iter().filter(|p| p.open_threads > 0) {
        let taken = detailed.entry(pr.org.as_str()).or_default();
        if *taken == 4 {
            continue;
        }
        *taken += 1;
        match load_pr_detail_with(&transport, import(&path)?, pr, Limits::default()) {
            Ok(detail) => println!(
                "PR detail in {}: files {} (with text {}), threads {} (on a file {}, with line {}, old side {}, line inside file text {}, open {}), notes {}",
                pr.org,
                detail.files.len(),
                detail.files.iter().filter(|f| !f.old_text.is_empty() || !f.new_text.is_empty()).count(),
                detail.threads.len(),
                detail.threads.iter().filter(|t| t.path.is_some()).count(),
                detail.threads.iter().filter(|t| t.line.is_some()).count(),
                detail.threads.iter().filter(|t| t.side == Side::Old).count(),
                detail.threads.iter().filter(|t| fits(t, &detail.files)).count(),
                detail.pr.open_threads,
                detail.errors.len(),
            ),
            Err(_) => println!("PR detail in {}: failed", pr.org),
        }
    }

    let mut fields: Vec<(&str, &str)> = Vec::new();
    let mut seen = BTreeSet::new();
    for index in 0..SAMPLE {
        for probe in &probes {
            if let Some(html) = probe.rich_fields.get(index)
                && fields.len() < SAMPLE
                && seen.insert(html.as_str())
            {
                fields.push((probe.org.as_str(), html.as_str()));
            }
        }
    }
    let mut orgs: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    let mut issues: BTreeMap<String, usize> = BTreeMap::new();
    let (mut safe, mut no_markup, mut attributes_only, mut tables) = (0, 0, 0, 0);
    let (mut safe_and_kept, mut unsafe_but_kept) = (0, 0);
    for (org, html) in &fields {
        let found = round_trip_issues(html);
        let kept = fingerprint(html) == fingerprint(&through_rune(html));
        safe_and_kept += usize::from(found.is_empty() && kept);
        unsafe_but_kept += usize::from(!found.is_empty() && kept);
        let entry = orgs.entry(org).or_default();
        entry.1 += 1;
        if found.is_empty() {
            safe += 1;
            entry.0 += 1;
        } else if found.iter().all(|i| i.contains('@')) {
            attributes_only += 1;
        }
        tables += usize::from(found.iter().any(|i| i == "table"));
        no_markup += usize::from(!html.contains('<') && !to_text(html).is_empty());
        let named: BTreeSet<String> = found.into_iter().map(|i| if is_standard_issue(&i) { i } else { "other".into() }).collect();
        for issue in named {
            *issues.entry(issue).or_default() += 1;
        }
    }
    let percent = |part: usize, whole: usize| if whole == 0 { 0.0 } else { 100.0 * part as f64 / whole as f64 };
    println!(
        "rich text: {} fields sampled, {safe} round-trip safe ({:.1}%), {no_markup} without markup, {attributes_only} unsafe only because of attributes, {tables} with tables",
        fields.len(),
        percent(safe, fields.len()),
    );
    println!(
        "rune editor check: {safe_and_kept} of {safe} safe fields keep their text and formatting after a real round trip; {unsafe_but_kept} fields called unsafe also keep them (attributes such as margins are not compared)"
    );
    for (org, (ok, total)) in &orgs {
        println!("  {org}: {ok}/{total} safe ({:.1}%)", percent(*ok, *total));
    }
    let mut ranked: Vec<(String, usize)> = issues.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    println!("fields made unsafe, by tag or attribute:");
    for (issue, count) in ranked {
        println!("  {issue}: {count}");
    }
    Ok(())
}
