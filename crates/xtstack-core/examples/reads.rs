use std::path::PathBuf;
use std::time::{Instant, SystemTime};

use xtstack_core::accounts::credentials::import;
use xtstack_core::ado_http::client::UreqTransport;
use xtstack_core::data::read_dispatch::{Data, Read, read_with};
use xtstack_core::dates::{Day, millis, utc};
use xtstack_core::home::home_data::{SourceState, Switches};
use xtstack_core::home::home_events::{Marks, look};
use xtstack_core::home::home_view_model::Lens;
use xtstack_core::home::read_home::{HomeAsk, load_home_with};
use xtstack_core::model::Project;
use xtstack_core::work_items::search_items::Link;

fn clean(text: &str) -> String {
    text.split_whitespace()
        .map(|w| if w.contains('@') || w.contains("://") { "***" } else { w })
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(160)
        .collect()
}

fn size(data: &Data) -> String {
    match data {
        Data::Any(all) => format!("{} items, {} pull requests, {} notes", all.items.len(), all.prs.len(), all.notes.len()),
        Data::Form(form) => format!(
            "{} fields, assignee {}, {} markdown fields, {} relations, {} files, {} comments, {} notes",
            form.fields.len(),
            form.assignee.is_some(),
            form.markdown.len(),
            form.relations.len(),
            form.files.len(),
            form.comments.len(),
            form.notes.len()
        ),
        Data::Kinds(kinds) => format!("{} types, {} with transitions", kinds.len(), kinds.iter().filter(|k| !k.moves.is_empty()).count()),
        Data::Kind(kind) => {
            format!(
                "{} fields, {} required, {} with allowed values, {} first states",
                kind.fields.len(),
                kind.required().count(),
                kind.fields.iter().filter(|f| !f.allowed.is_empty()).count(),
                kind.first_states().len()
            )
        }
        Data::Tree(tree) => format!("{} paths", tree.paths().len()),
        Data::Tags(tags) => format!("{} tags", tags.len()),
        Data::People(people) => format!("{} people, {} with id", people.len(), people.iter().filter(|p| !p.id.is_empty()).count()),
        Data::File(bytes) => format!("{} bytes", bytes.len()),
        Data::Items(set) => format!("{} items, {} rows, {} notes", set.items.len(), set.rows.len(), set.notes.len()),
        Data::Mentions(all) => format!("{} mentions", all.len()),
        Data::Boards(boards) => format!("{} boards, {} columns", boards.len(), boards.iter().map(|b| b.columns.len()).sum::<usize>()),
        Data::Overview(all) => format!(
            "{} reviewers, {} checks, {} blockers, {} commits, {} iterations, {} items, {} strategies, {} threads, my last {}, notes: {}",
            all.reviewers.len(),
            all.checks.len(),
            all.blockers().count(),
            all.commits.len(),
            all.iterations.len(),
            all.items.len(),
            all.strategies.len(),
            all.threads.len(),
            all.my_last.is_some(),
            all.notes.iter().map(|n| clean(n)).collect::<Vec<_>>().join(" | ")
        ),
        Data::Compare(detail) => format!("{} files, {} threads, {} notes", detail.files.len(), detail.threads.len(), detail.errors.len()),
        Data::Repos(repos) => format!("{} repositories", repos.len()),
        Data::Branches(branches) => format!("{} branches", branches.len()),
        Data::Builds(builds) => format!("{} builds", builds.len()),
        Data::Contributors(all) => format!(
            "{} pull requests, {} with a main contributor",
            all.len(),
            all.iter().filter(|(_, result)| result.as_ref().is_ok_and(|found| found.is_some())).count()
        ),
    }
}

fn main() -> Result<(), String> {
    let path = std::env::args().nth(1).map(PathBuf::from).ok_or("give the path of the credentials file")?;
    let transport = UreqTransport::new(true);
    let found = import(&path)?;
    let now = utc(SystemTime::now());
    let today = Day::from_iso(&now).ok_or("no date")?;
    let start = Instant::now();
    let ask = HomeAsk { since: format!("{today}T00:00:00Z"), deep: true, ..HomeAsk::default() };
    let load = load_home_with(&transport, found.clone(), &ask);
    let data = load.data;
    println!(
        "home: {} ms, {} pull requests ({} mine), {} items ({} done today), {} sprints",
        start.elapsed().as_millis(),
        data.prs.len(),
        data.prs.iter().filter(|p| p.mine).count(),
        data.items.len(),
        data.items.iter().filter(|i| i.done.is_some()).count(),
        data.sprints.len()
    );
    println!(
        "home: {} items with links read, {} with a pull request, {} linked states unknown",
        data.items.iter().filter(|i| i.prs.is_some()).count(),
        data.items.iter().filter(|i| i.prs.as_ref().is_some_and(|p| !p.is_empty())).count(),
        data.items.iter().flat_map(|i| i.prs.iter().flatten()).filter(|p| p.status.is_none()).count()
    );
    let checked = |test: fn(&xtstack_core::model::Check) -> bool| data.prs.iter().filter(|p| p.checks.iter().flatten().any(test)).count();
    println!(
        "home: {} pull requests with checks, {} with a blocking check, {} failed, {} with threads, {} where I acted",
        checked(|_| true),
        checked(|c| c.blocking),
        checked(|c| c.blocking && c.failed()),
        data.prs.iter().filter(|p| p.threads.as_ref().is_some_and(|t| !t.is_empty())).count(),
        data.prs.iter().filter(|p| p.my_last.is_some()).count()
    );
    for source in &data.sources {
        let state = match &source.state {
            SourceState::Failed(why) => clean(why),
            other => format!("{other:?}"),
        };
        println!("home source: {} accounts, {state}", source.accounts.len());
    }
    data.problems.iter().for_each(|p| println!("home problem: {}", clean(p)));
    let at = millis(&now).ok_or("no time")?;
    let lens = Lens {
        now: at,
        day_start: millis(&ask.since).unwrap_or_default(),
        today,
        project: None,
        focus: None,
        switches: Switches::default(),
    };
    let first = look(&data, &Marks::default(), &lens);
    for group in &first.view.groups {
        println!("home group {:?}: {} rows, {} idle", group.kind, group.rows.len(), group.idle);
    }
    println!("home: {} events on the first run, {} need you", first.events.len(), first.view.need_you);
    let start = Instant::now();
    let quick = HomeAsk { deep: false, marks: first.marks.clone(), before: Some(Box::new(data.clone())), ..ask };
    let again = load_home_with(&transport, found.clone(), &quick).data;
    println!(
        "home refresh: {} ms, {} events",
        start.elapsed().as_millis(),
        look(&again, &first.marks, &Lens { now: at + 1000, ..lens }).events.len()
    );

    let mut done: Vec<String> = Vec::new();
    for connection in &found.connections {
        let Some(me) = data.me.iter().find(|m| m.org.eq_ignore_ascii_case(&connection.org)) else { continue };
        let place = Project { org: connection.org.clone(), project: connection.project.clone(), account: me.account.clone() };
        let name = format!("{}/{}", place.org, place.project);
        if done.contains(&name) {
            continue;
        }
        done.push(name);
        let mut reads = vec![
            Read::Kinds(place.clone()),
            Read::Areas(place.clone()),
            Read::Iterations(place.clone()),
            Read::Tags(place.clone()),
            Read::People { place: place.clone(), wanted: String::new() },
            Read::Search { place: place.clone(), words: "page".into() },
            Read::Changed { place: place.clone(), since: format!("{}T00:00:00Z", today.plus(-7)), known: Vec::new() },
            Read::Mentions { place: place.clone(), days: 7 },
            Read::Boards { place: place.clone(), team: None },
            Read::Repos(place.clone()),
        ];
        let here = |org: &str, project: &str| org.eq_ignore_ascii_case(&place.org) && project.eq_ignore_ascii_case(&place.project);
        if let Some(item) = data.items.iter().map(|i| &i.item).find(|i| here(&i.org, &i.project)) {
            reads.push(Read::Form(item.reference()));
            reads.push(Read::Any(Link::Item { org: item.org.clone(), id: item.id }));
            reads.push(Read::Kind { place: place.clone(), kind: item.kind.clone() });
        }
        if let Some(watch) = data.prs.iter().find(|p| here(&p.pr.org, &p.pr.project)) {
            reads.push(Read::Overview(watch.pr.key()));
            reads.push(Read::Builds(watch.pr.key()));
            reads.push(Read::Branches { place: place.clone(), repo: watch.pr.repo.clone(), wanted: "dev".into() });
        }
        for read in &reads {
            let label: String = format!("{read:?}").chars().take_while(|c| c.is_alphabetic()).collect();
            let start = Instant::now();
            let result = read_with(&transport, found.clone(), read);
            let shown = result.as_ref().map_or_else(|e| format!("FAILED {}", clean(e)), size);
            println!("place {}: {label}: {shown} ({} ms)", done.len(), start.elapsed().as_millis());
            let next = match &result {
                Ok(Data::Overview(all)) if all.latest() > 1 => {
                    Some(Read::Compare { pr: Box::new(all.pr.clone()), from: all.latest() - 1, to: all.latest() })
                }
                Ok(Data::Items(set)) if label == "Search" => set.items.iter().take(15).find_map(|item| {
                    let Ok(Data::Form(form)) = read_with(&transport, found.clone(), &Read::Form(item.reference())) else { return None };
                    form.files.first().map(|f| Read::File { place: place.clone(), url: f.url.clone(), max_bytes: 5_000_000 })
                }),
                _ => None,
            };
            if let Some(next) = next {
                let result = read_with(&transport, found.clone(), &next);
                println!(
                    "place {}: then {}: {}",
                    done.len(),
                    format!("{next:?}").chars().take_while(|c| c.is_alphabetic()).collect::<String>(),
                    result.as_ref().map_or_else(|e| format!("FAILED {}", clean(e)), size)
                );
            }
        }
    }
    Ok(())
}
