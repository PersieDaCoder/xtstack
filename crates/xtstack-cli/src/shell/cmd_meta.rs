use clap::Subcommand;
use xtstack_core::data::read_dispatch::{Data, Read};

use crate::context::Context;
use crate::output::output_format::text_columns;

#[derive(Subcommand, Debug)]
pub enum MetaCmd {
    /// Work item types and states
    Types,
    /// Fields and transitions of one work item type
    Kind { name: String },
    /// Area paths
    Areas,
    /// Iteration paths
    Iterations,
    /// Tags in the project
    Tags,
    /// People in the project (or organization)
    People {
        /// Only people whose name contains this text
        #[arg(long)]
        wanted: Option<String>,
    },
}

pub fn run(command: MetaCmd, ctx: &Context) -> Result<(), String> {
    let place = ctx.place(false)?;
    match command {
        MetaCmd::Types => match ctx.read(&Read::Kinds(place))? {
            Data::Kinds(kinds) => {
                if ctx.format.json {
                    let compact: Vec<serde_json::Value> = kinds
                        .iter()
                        .map(|k| {
                            serde_json::json!({
                                "name": k.name,
                                "states": k.states.iter().map(|(name, category)| serde_json::json!({"name": name, "category": category})).collect::<Vec<_>>(),
                            })
                        })
                        .collect();
                    ctx.format.data(&compact)?;
                } else {
                    let rows: Vec<Vec<String>> = kinds
                        .iter()
                        .map(|k| vec![k.name.clone(), k.states.iter().map(|(s, c)| format!("{s} ({c})")).collect::<Vec<_>>().join(", ")])
                        .collect();
                    if rows.is_empty() {
                        ctx.format.line("No work item types found.");
                    } else {
                        ctx.format.line_always(&text_columns(&rows, &["TYPE", "STATES"]));
                    }
                }
                Ok(())
            }
            _ => Err("unexpected metadata reply".into()),
        },
        MetaCmd::Kind { name } => match ctx.read(&Read::Kind { place, kind: name })? {
            Data::Kind(kind) => {
                if ctx.format.json {
                    ctx.format.data(&kind)?;
                } else {
                    ctx.format.line(&format!("{} type", kind.name));
                    for rule in &kind.fields {
                        let required = if rule.required { "required" } else { "optional" };
                        let allowed = if rule.allowed.is_empty() { String::new() } else { format!(" [{}]", rule.allowed.join(", ")) };
                        ctx.format.line(&format!("  {} {}{} {}", rule.field, rule.name, allowed, required));
                    }
                    for (from, to) in &kind.moves {
                        ctx.format.line(&format!("  {} -> {}", if from.is_empty() { "(new)" } else { from }, to.join(", ")));
                    }
                }
                Ok(())
            }
            _ => Err("unexpected metadata reply".into()),
        },
        MetaCmd::Areas => tree(ctx, Read::Areas(place)),
        MetaCmd::Iterations => tree(ctx, Read::Iterations(place)),
        MetaCmd::Tags => match ctx.read(&Read::Tags(place))? {
            Data::Tags(tags) => {
                if ctx.format.json {
                    ctx.format.data(&tags)?;
                } else {
                    for tag in tags {
                        ctx.format.line_always(&tag);
                    }
                }
                Ok(())
            }
            _ => Err("unexpected metadata reply".into()),
        },
        MetaCmd::People { wanted } => match ctx.read(&Read::People { place, wanted: wanted.unwrap_or_default() })? {
            Data::People(people) => {
                if ctx.format.json {
                    ctx.format.data(&people)?;
                } else {
                    let rows: Vec<Vec<String>> = people.iter().map(|p| vec![p.id.clone(), p.name.clone(), p.unique.clone()]).collect();
                    ctx.format.line_always(&text_columns(&rows, &["ID", "NAME", "UNIQUE"]));
                }
                Ok(())
            }
            _ => Err("unexpected metadata reply".into()),
        },
    }
}

fn tree(ctx: &Context, read: Read) -> Result<(), String> {
    match ctx.read(&read)? {
        Data::Tree(tree) => {
            if ctx.format.json {
                ctx.format.data(&tree)?;
            } else {
                for path in tree.paths() {
                    ctx.format.line_always(&path);
                }
            }
            Ok(())
        }
        _ => Err("unexpected metadata reply".into()),
    }
}
