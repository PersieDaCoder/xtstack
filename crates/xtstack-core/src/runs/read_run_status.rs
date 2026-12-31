//! Reads the state of a run from what Rex and xt-build report. It does not use the text of the agent.

use serde_json::Value;

use crate::runs::run_model::{RunState, Wait};

/// `status` is the reply of `program_status`, `process` the reply of `process`. `seen`: the agent
/// worked in this terminal before. `late`: a start takes less time than this run is open.
pub fn state_of(status: &Value, process: &Value, seen: bool, late: bool) -> RunState {
    let records = status["records"].as_array().map(Vec::as_slice).unwrap_or_default();
    if let Some(root) = records.iter().find(|r| r["id"].as_str().is_none_or(str::is_empty) && r["app"] == "claude-code") {
        return match root["state"].as_str() {
            Some("working") => RunState::Working,
            Some("blocked") => RunState::NeedsYou(match root["kind"].as_str() {
                Some("permission") => Wait::Permission,
                Some("question") => Wait::Question,
                Some("auth") => Wait::SignIn,
                _ => Wait::Other,
            }),
            Some("error") => RunState::Failed,
            // A short answer can end between two looks.
            _ if seen || late => RunState::YourTurn,
            _ => RunState::Starting,
        };
    }
    if process["foreground"]["argv0"].as_str().and_then(|name| name.rsplit('/').next()) == Some("claude") {
        // An agent that never reports asks something first, such as if it may trust the folder.
        return match (seen, late) {
            (true, _) => RunState::Working,
            (false, true) => RunState::NeedsYou(Wait::Other),
            (false, false) => RunState::Starting,
        };
    }
    // The login shell of the session runs before the agent.
    if seen || late { RunState::Ended } else { RunState::Starting }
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
