//! Reads the state of a run from what its holder and xt-build report. It does not use the text of the agent.
//!
//! Claude Code reports its state to the terminal. agy can do it too. Codex and dsh do not, so for them
//! only the process tells something: that the agent is open, or how it exited.

use serde_json::Value;

use crate::runs::run_model::{RunAgent, RunState, Wait};

/// A record names its program with `app`, or else by the process that it belongs to.
fn reported_by(record: &Value, agent: RunAgent) -> bool {
    let apps: &[&str] = match agent {
        RunAgent::ClaudeCode => &["claude-code"],
        RunAgent::Codex => &["codex"],
        RunAgent::Agy => &["agy", "antigravity", "antigravity-cli"],
        RunAgent::Dsh => &["dsh"],
    };
    match record["app"].as_str() {
        Some(app) => apps.contains(&app),
        None => record["owner"]["name"] == agent.command(),
    }
}

/// The agent can run under node, so the script counts too: `codex.js`, or a file of the package.
fn is_agent(process: &Value, agent: RunAgent) -> bool {
    let command = agent.command();
    let named = |field: &str| process[field].as_str().and_then(|path| path.rsplit('/').next()) == Some(command);
    let script = process["script"].as_str().is_some_and(|path| {
        let file = path.rsplit('/').next().unwrap_or_default();
        let package = path.rsplit_once("node_modules/").map_or("", |(_, rest)| rest);
        let package = if package.starts_with('@') { package.split('/').nth(1) } else { package.split('/').next() };
        file.split('.').next() == Some(command) || package == Some(command)
    });
    script || ["argv0", "invoked_path", "path"].into_iter().any(named)
}

fn exited(agent: RunAgent, code: i64) -> RunState {
    match (agent.stays_open(), code) {
        (true, _) => RunState::Ended,
        (false, 0) => RunState::Finished,
        (false, _) => RunState::Broken,
    }
}

/// `record` is what the agent said with the Program Status Protocol.
fn said(record: &Value, seen: bool, late: bool) -> RunState {
    match record["state"].as_str() {
        Some("working") => RunState::Working,
        Some("blocked") => RunState::NeedsYou(match record["kind"].as_str() {
            Some("permission") => Wait::Permission,
            Some("question") => Wait::Question,
            Some("auth") => Wait::SignIn,
            _ => Wait::Other,
        }),
        Some("error") => RunState::Failed,
        // A short answer can end between two looks.
        _ if seen || late => RunState::YourTurn,
        _ => RunState::Starting,
    }
}

/// The state in Rex. `status` is the reply of `program_status`, `process` the reply of `process`.
/// `seen`: the agent worked in this terminal before. `late`: a start takes less time than this run is open.
pub fn state_of(agent: RunAgent, status: &Value, process: &Value, seen: bool, late: bool) -> RunState {
    if let Some(code) = process["last_exit"]["exit_code"].as_i64() {
        return exited(agent, code);
    }
    let records = status["records"].as_array().map(Vec::as_slice).unwrap_or_default();
    if let Some(root) = records.iter().find(|r| r["id"].as_str().is_none_or(str::is_empty) && reported_by(r, agent)) {
        return said(root, seen, late);
    }
    let parents = process["ancestors"].as_array().map(Vec::as_slice).unwrap_or_default();
    if is_agent(&process["foreground"], agent) || parents.iter().any(|parent| is_agent(parent, agent)) {
        if agent != RunAgent::ClaudeCode {
            return RunState::Running;
        }
        // Claude Code always reports. If it does not, it asks something first, such as if it may
        // trust the folder.
        return match (seen, late) {
            (true, _) => RunState::Working,
            (false, true) => RunState::NeedsYou(Wait::Other),
            (false, false) => RunState::Starting,
        };
    }
    // The login shell of the session runs before the agent.
    if seen || late { RunState::Ended } else { RunState::Starting }
}

/// The state in `hc`. `terminal` is the reply of `hc get`. The agent is the program of the terminal, so
/// there is no shell around it and the record needs no check of its name.
pub fn state_in_hc(agent: RunAgent, terminal: &Value, seen: bool, late: bool) -> RunState {
    if terminal["state"] == "finished" {
        return match (terminal["reason"].as_str(), terminal["exit_code"].as_i64()) {
            // The user ended it, such as with its pane in Herdr.
            (Some("killed"), _) => RunState::Closed,
            (_, Some(code)) => exited(agent, code),
            // A signal or a restart ended it.
            (_, None) => exited(agent, -1),
        };
    }
    if terminal["status"].is_object() {
        return said(&terminal["status"], seen, late);
    }
    // No agent was seen in `hc`, so one that says nothing is only known to be open.
    if terminal["reason"] == "spawn_pending" || (agent == RunAgent::ClaudeCode && !seen && !late) {
        return RunState::Starting;
    }
    RunState::Running
}

/// The newest step in the step file of xt-build. Steps of an older run of the same item do not count.
pub fn step_of(marks: &Value, since: i64) -> Option<String> {
    let steps = marks["steps"].as_object()?;
    steps
        .iter()
        .flat_map(|(step, entry)| {
            let events = entry["events"].as_array().map(Vec::as_slice).unwrap_or_default();
            events.iter().filter_map(move |event| Some(((event["at"].as_f64()? * 1000.0) as i64, step)))
        })
        .filter(|(at, _)| *at >= since)
        .max()
        .map(|(_, step)| step.clone())
}

/// True for the step file of this work item: `123-some-title.json`.
pub fn is_step_file(name: &str, id: u32) -> bool {
    name.strip_suffix(".json").and_then(|stem| stem.split('-').next()) == Some(id.to_string().as_str())
}
