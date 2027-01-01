use clap::Subcommand;
use serde_json::json;
use xtstack_core::connectors::dispatch;
use xtstack_core::dates::{day_at, day_start as local_day_start, iso, local_iso, now as now_millis};
use xtstack_core::home::home_events::look;
use xtstack_core::home::home_view_model::Lens;
use xtstack_core::home::read_home::HomeAsk;
use xtstack_core::storage::store::Shelf;
use xtstack_core::storage::write_log::last_writes;

use crate::context::Context;
use crate::output::output_format::text_columns;

#[derive(Subcommand, Debug)]
pub enum ConfigCmd {
    /// Show local settings
    Show,
    /// Remember the email address for an account
    SetEmail { account: String, email: String },
}

pub fn run_paths(ctx: &Context) -> Result<(), String> {
    if ctx.format.json {
        ctx.format.value(&json!({
            "config": ctx.folders.config, "data": ctx.folders.data, "old_pats": ctx.folders.old_pats,
        }));
    } else {
        ctx.format.line_always(&format!(
            "config   {}\ndata     {}\nold PATs {}",
            ctx.folders.config.display(),
            ctx.folders.data.display(),
            ctx.folders.old_pats.display()
        ));
    }
    Ok(())
}

pub fn run_log(count: usize, ctx: &Context) -> Result<(), String> {
    let path = ctx.folders.config.join("audit.jsonl");
    let entries = last_writes(&path, count);
    if ctx.format.json {
        let rows: Vec<_> =
            entries.iter().map(|e| json!({"at": e.at, "who": e.who, "target": e.target, "what": e.what, "result": e.result})).collect();
        ctx.format.data(&rows)?;
        return Ok(());
    }
    let rows: Vec<Vec<String>> =
        entries.iter().map(|e| vec![local_iso(&e.at), e.who.clone(), e.target.clone(), e.what.clone(), e.result.clone()]).collect();
    ctx.format.line_always(&text_columns(&rows, &["WHEN", "WHO", "TARGET", "WHAT", "RESULT"]));
    Ok(())
}

pub fn run_config(command: ConfigCmd, ctx: &Context) -> Result<(), String> {
    let shelf = Shelf::new(&ctx.folders.data);
    match command {
        ConfigCmd::Show => {
            let settings = shelf.settings()?;
            if ctx.format.json {
                ctx.format.data(&settings)?;
            } else {
                ctx.format.line(&format!("emails: {}", settings.emails.len()));
                for (account, email) in &settings.emails {
                    ctx.format.line(&format!("  {account} = {email}"));
                }
                ctx.format.line(&format!("switches: {:?}", settings.switches));
            }
            Ok(())
        }
        ConfigCmd::SetEmail { account, email } => {
            let mut settings = shelf.settings()?;
            settings.emails.retain(|(a, _)| !a.eq_ignore_ascii_case(&account));
            settings.emails.push((account.clone(), email.clone()));
            shelf.save_settings(&settings)?;
            if ctx.format.json {
                ctx.format.value(&json!({"account": account, "email": email}));
            } else {
                ctx.format.line(&format!("Set email for {account} to {email}"));
            }
            Ok(())
        }
    }
}

pub fn run_home(deep: bool, ctx: &Context) -> Result<(), String> {
    let found = ctx.found()?;
    let shelf = Shelf::new(&ctx.folders.data);
    let settings = shelf.settings().unwrap_or_default();
    let now = now_millis();
    let today = day_at(now);
    let day_start = local_day_start(now);
    let ask = HomeAsk { emails: settings.emails.clone(), since: iso(day_start), deep, ..HomeAsk::default() };
    let load = dispatch::home(ctx.transport(), found, &ask);
    let data = load.data;
    let lens = Lens { now, day_start, today, project: None, focus: None, switches: settings.switches };
    let marks = shelf.marks().unwrap_or_default();
    let result = look(&data, &marks, &lens);
    if ctx.format.json {
        let groups: Vec<_> = result
            .view
            .groups
            .iter()
            .map(|group| {
                json!({
                    "group": format!("{:?}", group.kind),
                    "idle": group.idle,
                    "rows": group.rows.iter().map(|row| json!({
                        "name": row.name, "title": row.title, "reason": row.reason.text(),
                        "url": row.url, "when": row.when, "fresh": row.fresh,
                    })).collect::<Vec<_>>()
                })
            })
            .collect();
        ctx.format.value(&json!({
            "data": data,
            "view": {"groups": groups, "need_you": result.view.need_you, "fresh": result.view.fresh, "elsewhere": result.view.elsewhere},
            "problem": load.retry_after,
        }));
        return Ok(());
    }
    ctx.format.line(&format!("Home: {} need you, {} fresh, {} elsewhere", result.view.need_you, result.view.fresh, result.view.elsewhere));
    for group in &result.view.groups {
        if group.rows.is_empty() && group.idle == 0 {
            continue;
        }
        ctx.format.line(&format!("{:?} ({} more idle)", group.kind, group.idle));
        for row in &group.rows {
            ctx.format.line(&format!("  {:<12} {} - {} [{}]", row.name, row.title, row.reason.text(), row.url));
        }
    }
    for problem in &data.problems {
        ctx.format.line(&format!("problem: {problem}"));
    }
    Ok(())
}
