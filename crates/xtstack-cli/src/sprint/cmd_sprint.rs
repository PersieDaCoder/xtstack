use clap::Subcommand;
use serde_json::Value;
use xtstack_core::ado_http::client::{Method, Payload};
use xtstack_core::ado_http::raw_api::{ApiRequest, api_with};
use xtstack_core::data::read_dispatch::{Data, Read, Reply, Request};
use xtstack_core::dates::Day;

use crate::context::Context;
use crate::output::output_format::text_columns;

#[derive(Subcommand, Debug)]
pub enum SprintCmd {
    /// List teams and sprints
    List,
    /// List work items in a sprint
    Items {
        /// Sprint name, path, or ID (defaults to the current or first sprint)
        #[arg(long)]
        sprint: Option<String>,
    },
}

#[derive(Subcommand, Debug)]
pub enum BoardCmd {
    /// List boards and columns
    List,
}

pub fn run_sprint(command: SprintCmd, ctx: &Context) -> Result<(), String> {
    let place = ctx.place(false)?;
    let team = ctx.options.team.clone();
    let Reply::Sprints(plan) = ctx.answer(&Request::Sprints { place: place.clone(), team: team.clone() })? else {
        return Err("unexpected sprint reply".into());
    };
    match command {
        SprintCmd::List => {
            if ctx.format.json {
                ctx.format.data(&plan)?;
            } else {
                if let Some(team) = &plan.team {
                    ctx.format.line(&format!("team: {team}"));
                }
                let rows: Vec<Vec<String>> = plan
                    .sprints
                    .iter()
                    .map(|s| {
                        vec![
                            s.id.clone(),
                            s.name.clone(),
                            s.path.clone(),
                            s.start.clone().unwrap_or_default(),
                            s.finish.clone().unwrap_or_default(),
                        ]
                    })
                    .collect();
                if rows.is_empty() {
                    ctx.format.line("No sprints found.");
                } else {
                    ctx.format.line_always(&text_columns(&rows, &["ID", "NAME", "PATH", "START", "FINISH"]));
                }
                for note in &plan.notes {
                    ctx.format.line(note);
                }
            }
            Ok(())
        }
        SprintCmd::Items { sprint } => {
            let chosen = match sprint {
                Some(wanted) => plan
                    .sprints
                    .iter()
                    .find(|s| {
                        s.name.eq_ignore_ascii_case(&wanted) || s.id.eq_ignore_ascii_case(&wanted) || s.path.eq_ignore_ascii_case(&wanted)
                    })
                    .or_else(|| plan.sprints.iter().find(|s| s.name.to_lowercase().contains(&wanted.to_lowercase())))
                    .ok_or_else(|| format!("sprint {wanted} was not found"))?
                    .clone(),
                None => {
                    let now = xtstack_core::dates::day_at(xtstack_core::dates::now());
                    plan.sprints
                        .iter()
                        .find(|s| {
                            let start = s.start.as_deref().and_then(Day::from_iso);
                            let finish = s.finish.as_deref().and_then(Day::from_iso);
                            start.zip(finish).is_some_and(|(a, b)| a <= now && now <= b)
                        })
                        .or_else(|| plan.sprints.first())
                        .ok_or("no sprint was found")?
                        .clone()
                }
            };
            let Reply::Items(set) = ctx.answer(&Request::SprintItems { place, team, sprint: chosen.clone() })? else {
                return Err("unexpected sprint reply".into());
            };
            if ctx.format.json {
                ctx.format.data(&set)?;
            } else {
                ctx.format.line(&format!("sprint: {} ({})", chosen.name, chosen.path));
                if set.items.is_empty() {
                    ctx.format.line("No items in this sprint.");
                } else {
                    let rows: Vec<Vec<String>> = set
                        .items
                        .iter()
                        .map(|i| {
                            vec![
                                i.id.to_string(),
                                i.kind.clone(),
                                i.state.clone(),
                                i.assigned_to.clone(),
                                i.title.clone(),
                                i.remaining_work.map(|h| h.to_string()).unwrap_or_default(),
                            ]
                        })
                        .collect();
                    ctx.format.line_always(&text_columns(&rows, &["ID", "TYPE", "STATE", "ASSIGNEE", "TITLE", "REMAINING"]));
                }
                for note in &set.notes {
                    ctx.format.line(note);
                }
            }
            Ok(())
        }
    }
}

pub fn run_board(command: BoardCmd, ctx: &Context) -> Result<(), String> {
    match command {
        BoardCmd::List => {
            let place = ctx.place(false)?;
            let Data::Boards(boards) = ctx.read(&Read::Boards { place, team: ctx.options.team.clone() })? else {
                return Err("unexpected board reply".into());
            };
            if ctx.format.json {
                ctx.format.data(&boards)?;
            } else {
                let rows: Vec<Vec<String>> = boards
                    .iter()
                    .map(|b| {
                        vec![
                            b.name.clone(),
                            b.columns
                                .iter()
                                .map(|c| {
                                    let limit = if c.limit > 0 { format!(" (limit {})", c.limit) } else { String::new() };
                                    let states = if c.states.is_empty() {
                                        String::new()
                                    } else {
                                        format!(" [{}]", c.states.values().cloned().collect::<Vec<_>>().join("/"))
                                    };
                                    format!("{}{}{}", c.name, limit, states)
                                })
                                .collect::<Vec<_>>()
                                .join(", "),
                        ]
                    })
                    .collect();
                ctx.format.line_always(&text_columns(&rows, &["BOARD", "COLUMNS"]));
            }
            Ok(())
        }
    }
}

#[derive(Subcommand, Debug)]
pub enum BacklogCmd {
    /// List backlogs for a team
    List,
    /// List work items in a backlog
    Items {
        /// Backlog ID
        #[arg(long)]
        id: String,
    },
}

pub fn run_backlog(command: BacklogCmd, ctx: &Context) -> Result<(), String> {
    let org = ctx.azure_org()?;
    let team = ctx.options.team.clone().ok_or("--team is required for backlog commands")?;
    let project = ctx.project(&org)?;
    let path = match command {
        BacklogCmd::List => format!("{}/_apis/work/backlogs?api-version=7.1", xtstack_core::ado_http::client::segment(&team)),
        BacklogCmd::Items { id } => format!(
            "{}/_apis/work/backlogs/{}/workItems?api-version=7.1",
            xtstack_core::ado_http::client::segment(&team),
            xtstack_core::ado_http::client::segment(&id)
        ),
    };
    let full = format!("{}/{}", xtstack_core::ado_http::client::segment(&project), path);
    let found = ctx.found()?;
    let request = ApiRequest {
        method: Method::Get,
        org,
        project: Some(project),
        account: ctx.options.account.clone(),
        path: full,
        payload: Payload::Nothing,
        content_type: None,
        api_version: Some("7.1".into()),
        max_bytes: 32 * 1024 * 1024,
    };
    let reply = api_with(ctx.transport(), &found, &request)?;
    let value: Value = if reply.body.trim_ascii().is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&reply.body).map_err(|e| format!("response is not JSON: {e}"))?
    };
    if ctx.format.json {
        ctx.format.value(&value);
    } else {
        println!("{}", serde_json::to_string_pretty(&value).unwrap_or_else(|_| value.to_string()));
    }
    Ok(())
}
