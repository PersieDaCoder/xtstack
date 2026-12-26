use std::path::PathBuf;

use clap::Subcommand;
use serde_json::json;
use xtstack_core::live::{load_queries_with, run_query_with};
use xtstack_core::model::SavedQuery;
use xtstack_core::store::{LocalQuery, load_queries, save_queries};

use crate::context::Context;
use crate::output::text_columns;

#[derive(Subcommand, Debug)]
pub enum QueryCmd {
    /// List saved queries in Azure DevOps
    List,
    /// List queries saved on this computer
    Local,
    /// Run a WIQL query, a saved local query, or a saved Azure DevOps query
    Run {
        #[arg(long)]
        wiql: Option<String>,
        #[arg(long)]
        file: Option<PathBuf>,
        #[arg(long)]
        saved: Option<String>,
        #[arg(long)]
        id: Option<String>,
        #[arg(long)]
        top: Option<usize>,
    },
    /// Save a query on this computer
    Save {
        name: String,
        #[arg(long)]
        wiql: Option<String>,
        #[arg(long)]
        file: Option<PathBuf>,
    },
    /// Remove a query saved on this computer
    Remove { name: String },
}

fn local_path(ctx: &Context) -> PathBuf {
    ctx.folders.config.join("queries.json")
}

fn read_query_text(wiql: Option<String>, file: Option<PathBuf>, what: &str) -> Result<String, String> {
    match (wiql, file) {
        (_, Some(path)) => std::fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display())),
        (Some(text), None) => Ok(text),
        (None, None) => Err(format!("{what} needs --wiql or --file")),
    }
}

fn find_remote<'a>(nodes: &'a [SavedQuery], wanted: &str) -> Option<&'a SavedQuery> {
    for node in nodes {
        if node.name.eq_ignore_ascii_case(wanted) || node.id.eq_ignore_ascii_case(wanted) {
            return Some(node);
        }
        if let Some(found) = find_remote(&node.children, wanted) {
            return Some(found);
        }
    }
    None
}

fn flatten(nodes: &[SavedQuery], depth: usize, rows: &mut Vec<Vec<String>>) {
    for node in nodes {
        if !node.folder {
            rows.push(vec![node.id.clone(), format!("{}{}", "  ".repeat(depth), node.name), node.wiql.clone()]);
        }
        flatten(&node.children, depth + 1, rows);
    }
}

pub fn run(command: QueryCmd, ctx: &Context) -> Result<(), String> {
    let place = ctx.place(false)?;
    let found = ctx.found()?;
    match command {
        QueryCmd::List => {
            let tree = load_queries_with(ctx.transport(), found, &place)?;
            if ctx.format.json {
                ctx.format.data(&tree)?;
            } else {
                let mut rows = Vec::new();
                flatten(&tree.roots, 0, &mut rows);
                ctx.format.line_always(&text_columns(&rows, &["ID", "NAME", "WIQL"]));
                for note in &tree.notes {
                    ctx.format.line(note);
                }
            }
            Ok(())
        }
        QueryCmd::Local => {
            let queries = load_queries(&local_path(ctx))?;
            let here: Vec<&LocalQuery> = queries.iter().filter(|q| q.org.eq_ignore_ascii_case(&place.org) && q.project.eq_ignore_ascii_case(&place.project)).collect();
            if ctx.format.json {
                ctx.format.data(&here)?;
            } else {
                let rows: Vec<Vec<String>> = here.iter().map(|q| vec![q.name.clone(), q.wiql.clone()]).collect();
                ctx.format.line_always(&text_columns(&rows, &["NAME", "WIQL"]));
            }
            Ok(())
        }
        QueryCmd::Run { wiql, file, saved, id, top } => {
            let text = if let Some(wiql) = wiql {
                wiql
            } else if let Some(path) = file {
                std::fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?
            } else if let Some(name) = &saved {
                let local = load_queries(&local_path(ctx))?;
                if let Some(q) = local.iter().find(|q| q.org.eq_ignore_ascii_case(&place.org) && q.project.eq_ignore_ascii_case(&place.project) && q.name.eq_ignore_ascii_case(name)) {
                    q.wiql.clone()
                } else {
                    let tree = load_queries_with(ctx.transport(), found.clone(), &place)?;
                    find_remote(&tree.roots, name).map(|q| q.wiql.clone()).ok_or_else(|| format!("query {name} was not found"))?
                }
            } else if let Some(id) = &id {
                let tree = load_queries_with(ctx.transport(), found.clone(), &place)?;
                find_remote(&tree.roots, id).map(|q| q.wiql.clone()).ok_or_else(|| format!("query {id} was not found"))?
            } else {
                return Err("query run needs --wiql, --file, --saved, or --id".into());
            };
            if text.trim().is_empty() {
                return Err("the query is empty".into());
            }
            let mut set = run_query_with(ctx.transport(), found, &place, ctx.options.team.as_deref(), &text)?;
            if let Some(top) = top {
                set.items.truncate(top);
                let ids: Vec<u32> = set.items.iter().map(|i| i.id).collect();
                set.rows.retain(|(id, _)| ids.contains(id));
            }
            if ctx.format.json {
                ctx.format.data(&set)?;
            } else {
                let rows: Vec<Vec<String>> = set
                    .items
                    .iter()
                    .map(|i| vec![i.org.clone(), i.id.to_string(), i.kind.clone(), i.state.clone(), i.assigned_to.clone(), i.title.clone()])
                    .collect();
                ctx.format.line_always(&text_columns(&rows, &["ORG", "ID", "TYPE", "STATE", "ASSIGNEE", "TITLE"]));
                for note in &set.notes {
                    ctx.format.line(note);
                }
            }
            Ok(())
        }
        QueryCmd::Save { name, wiql, file } => {
            let text = read_query_text(wiql, file, "query save")?;
            if text.trim().is_empty() {
                return Err("the query is empty".into());
            }
            let path = local_path(ctx);
            let mut queries = load_queries(&path)?;
            queries.retain(|q| !(q.org.eq_ignore_ascii_case(&place.org) && q.project.eq_ignore_ascii_case(&place.project) && q.name.eq_ignore_ascii_case(&name)));
            queries.push(LocalQuery { org: place.org.clone(), project: place.project.clone(), name: name.clone(), wiql: text });
            save_queries(&path, &queries)?;
            if ctx.format.json {
                ctx.format.value(&json!({"saved": name, "org": place.org, "project": place.project}));
            } else {
                ctx.format.line(&format!("Saved query {name} for {}/{}", place.org, place.project));
            }
            Ok(())
        }
        QueryCmd::Remove { name } => {
            let path = local_path(ctx);
            let mut queries = load_queries(&path)?;
            let before = queries.len();
            queries.retain(|q| !(q.org.eq_ignore_ascii_case(&place.org) && q.project.eq_ignore_ascii_case(&place.project) && q.name.eq_ignore_ascii_case(&name)));
            if queries.len() == before {
                return Err(format!("query {name} was not found"));
            }
            save_queries(&path, &queries)?;
            if ctx.format.json {
                ctx.format.value(&json!({"removed": name}));
            } else {
                ctx.format.line(&format!("Removed query {name}"));
            }
            Ok(())
        }
    }
}
