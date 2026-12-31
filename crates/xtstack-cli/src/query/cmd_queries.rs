use std::collections::HashMap;
use std::path::PathBuf;

use clap::Subcommand;
use serde_json::json;
use xtstack_core::model::SavedQuery;
use xtstack_core::query::read_queries::{load_queries_with, run_query_with};
use xtstack_core::storage::store::{LocalQuery, load_queries, save_queries};

use crate::context::Context;
use crate::output::output_format::text_columns;

#[derive(Subcommand, Debug)]
pub enum QueryCmd {
    /// List saved queries in Azure DevOps
    List,
    /// List queries saved on this computer
    Local,
    /// Run a WIQL query, a saved local query, or a saved Azure DevOps query
    Run {
        /// WIQL text to run
        #[arg(long)]
        wiql: Option<String>,
        /// Path to a file that contains the WIQL text
        #[arg(long)]
        file: Option<PathBuf>,
        /// Name or ID of a saved query (local first, then Azure DevOps)
        #[arg(long)]
        saved: Option<String>,
        /// ID of a saved Azure DevOps query
        #[arg(long)]
        id: Option<String>,
        /// Show at most this many results from the start of the query result
        #[arg(long)]
        top: Option<usize>,
    },
    /// Save a query on this computer
    Save {
        /// Name for the local query
        name: String,
        /// WIQL text to save
        #[arg(long)]
        wiql: Option<String>,
        /// Path to a file that contains the WIQL text
        #[arg(long)]
        file: Option<PathBuf>,
    },
    /// Remove a query saved on this computer
    Remove {
        /// Name of the local query to remove
        name: String,
    },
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
    // A query is WIQL text, which only Azure DevOps reads.
    let place = ctx.azure_place()?;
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
            let here: Vec<&LocalQuery> = queries
                .iter()
                .filter(|q| q.org.eq_ignore_ascii_case(&place.org) && q.project.eq_ignore_ascii_case(&place.project))
                .collect();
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
                if let Some(q) = local.iter().find(|q| {
                    q.org.eq_ignore_ascii_case(&place.org)
                        && q.project.eq_ignore_ascii_case(&place.project)
                        && q.name.eq_ignore_ascii_case(name)
                }) {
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
                let lookup: HashMap<u32, &xtstack_core::model::WorkItem> = set.items.iter().map(|i| (i.id, i)).collect();
                let parents: HashMap<u32, Option<u32>> = set.rows.iter().copied().collect();
                let tree = set.rows.iter().any(|(_, parent)| parent.is_some());
                let depth = |id: u32| {
                    let (mut at, mut level) = (id, 0usize);
                    while let Some(Some(parent)) = parents.get(&at) {
                        if *parent == at || level >= 32 {
                            break;
                        }
                        at = *parent;
                        level += 1;
                    }
                    level
                };
                let rows: Vec<Vec<String>> = set
                    .rows
                    .iter()
                    .filter_map(|(id, parent)| {
                        let item = *lookup.get(id)?;
                        Some(if tree {
                            let indent = "  ".repeat(depth(*id));
                            vec![
                                item.org.clone(),
                                item.id.to_string(),
                                parent.map(|p| p.to_string()).unwrap_or_default(),
                                item.kind.clone(),
                                item.state.clone(),
                                item.assigned_to.clone(),
                                format!("{indent}{}", item.title),
                            ]
                        } else {
                            vec![
                                item.org.clone(),
                                item.id.to_string(),
                                item.kind.clone(),
                                item.state.clone(),
                                item.assigned_to.clone(),
                                item.title.clone(),
                            ]
                        })
                    })
                    .collect();
                let headers: &[&str] = if tree {
                    &["ORG", "ID", "PARENT", "TYPE", "STATE", "ASSIGNEE", "TITLE"]
                } else {
                    &["ORG", "ID", "TYPE", "STATE", "ASSIGNEE", "TITLE"]
                };
                if rows.is_empty() {
                    ctx.format.line("No items match the query.");
                } else {
                    ctx.format.line_always(&text_columns(&rows, headers));
                }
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
            queries.retain(|q| {
                !(q.org.eq_ignore_ascii_case(&place.org)
                    && q.project.eq_ignore_ascii_case(&place.project)
                    && q.name.eq_ignore_ascii_case(&name))
            });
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
            queries.retain(|q| {
                !(q.org.eq_ignore_ascii_case(&place.org)
                    && q.project.eq_ignore_ascii_case(&place.project)
                    && q.name.eq_ignore_ascii_case(&name))
            });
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
