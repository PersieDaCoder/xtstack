//! Sessions in herdr-core, with the `hc` command. Herdr shows them.
//!
//! Written from the documents of herdr-core 0.1.23 and not tried with a real `hc`. See `docs/run-tracker.md`.

use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::Value;
use xtstack_core::runs::read_run_status::state_in_hc;
use xtstack_core::runs::run_model::{Multiplexer, Run, RunState};

use crate::multiplexers::{Launch, Sessions, Spot, find_program, is_late, not_found, run};

/// The label that XTStack gives its terminals. An address alone could be of another program.
const LABEL: &str = "xtstack";

pub(crate) struct Hc;

/// The kind and the message of an error.
struct Trouble(String, String);

impl From<Trouble> for String {
    fn from(trouble: Trouble) -> String {
        trouble.1
    }
}

/// `hc` writes `{"error": {"kind", "message", "hint"}}`.
fn trouble_in(said: &str) -> Trouble {
    let error = said.lines().find_map(|line| serde_json::from_str::<Value>(line).ok()).map(|value| value["error"].clone());
    let part = |name: &str| error.as_ref().and_then(|error| error[name].as_str()).filter(|text| !text.is_empty()).map(str::to_owned);
    let plain = || said.lines().next().unwrap_or("Herdr reported an error").trim_start_matches("error: ").to_owned();
    Trouble(part("kind").unwrap_or_default(), part("message").unwrap_or_else(plain))
}

fn hc(args: &[String]) -> Result<Value, Trouble> {
    let path = find_program("hc").ok_or_else(|| trouble_in(&not_found(Multiplexer::Hc.name(), "hc")))?;
    // The session belongs to the user and not to the terminal that started XTStack.
    let out = run(Command::new(path).args(args).env_remove("HC_TERMINAL_ID"), "Herdr").map_err(|said| trouble_in(&said))?;
    serde_json::from_str(&out).map_err(|_| trouble_in("Herdr sent a reply that XTStack cannot read."))
}

/// What follows `hc`. The program and its arguments are at least two words, so `hc` runs them as they
/// are. One word with spaces would go to a shell.
fn command_of(launch: &Launch, named: bool) -> Vec<String> {
    let label = format!("{LABEL}={}", launch.label);
    let mut args = ["run", "--json", "--bg", "--no-parent", "--cwd", &launch.folder, "--label", &label].map(str::to_owned).to_vec();
    // A longer name is not allowed.
    if named && launch.label.len() <= 32 {
        args.extend(["--name".to_owned(), launch.label.clone()]);
    }
    args.extend(["--".to_owned(), launch.program.clone()]);
    args.extend(launch.args.iter().cloned());
    args
}

/// `t7`. Anything else could be read as an option or as another computer.
fn is_address(text: &str) -> bool {
    text.starts_with('t') && text.chars().all(|c| c.is_ascii_alphanumeric())
}

fn address_in(reply: &Value) -> Result<String, String> {
    let address = reply["address"].as_str().filter(|address| is_address(address));
    address.map(str::to_owned).ok_or("Herdr did not name the new terminal.".to_owned())
}

/// `found` is the answer to `hc get`.
fn state(run: &Run, found: Result<Value, Trouble>) -> Result<RunState, String> {
    match found {
        Ok(terminal) if terminal["labels"][LABEL] == run.label.as_str() => Ok(state_in_hc(run.agent, &terminal, run.seen, is_late(run))),
        Ok(terminal) if terminal["address"].is_string() => Ok(RunState::Closed),
        Ok(_) => Err("Herdr sent a reply that XTStack cannot read.".into()),
        Err(Trouble(kind, _)) if kind == "not_found" => Ok(RunState::Closed),
        Err(trouble) => Err(trouble.into()),
    }
}

impl Sessions for Hc {
    fn check(&self) -> Result<(), String> {
        find_program("hc").map(drop).ok_or_else(|| not_found(Multiplexer::Hc.name(), "hc"))
    }

    fn start(&self, launch: &Launch) -> Result<Spot, String> {
        let made = match hc(&command_of(launch, true)) {
            // An older terminal has the name, so nothing started.
            Err(Trouble(kind, _)) if kind == "name_taken" => hc(&command_of(launch, false)),
            made => made,
        };
        let address = address_in(&made?)?;
        Ok((address.clone(), address))
    }

    fn look(&self, runs: &[&Run]) -> Result<Vec<RunState>, String> {
        let look = |run: &&Run| {
            if !is_address(&run.block) {
                return Err(format!("{} is not a terminal of Herdr.", run.block));
            }
            state(run, hc(&["get", "--json", &run.block].map(str::to_owned)))
        };
        runs.iter().map(look).collect()
    }

    /// In the window of Herdr, when it is open.
    fn show(&self, run: &Run) -> Result<(), String> {
        let quiet = |app: &Path, args: &[&str]| {
            let mut command = Command::new(app);
            command.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
            command
        };
        if is_address(&run.block)
            && let Some(app) = find_program("herdr-app")
            && quiet(&app, &["do", "agent.focus", "--terminal", &run.block]).status().is_ok_and(|status| status.success())
        {
            // A second start only brings the open window to the front.
            let front = quiet(&app, &[]).spawn();
            return front.map(|mut child| drop(std::thread::spawn(move || child.wait()))).map_err(|_| "Herdr did not open.".into());
        }
        let command = if run.state.is_open() { "attach" } else { "read" };
        Err(format!("Open Herdr and choose {}, or use `hc {command} {}` in a terminal.", run.label, run.block))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use xtstack_core::runs::run_model::RunAgent;

    use super::*;
    use crate::multiplexers::tests::{HARD_PROMPT, launch, run_in};

    #[test]
    fn hc_gets_the_prompt_as_one_word_after_the_program() {
        for agent in RunAgent::ALL {
            let args = command_of(&launch(agent, HARD_PROMPT), true);
            let at = args.iter().position(|arg| arg == "--").unwrap();
            assert_eq!(args[at + 1], "/bin/agent");
            assert_eq!(args.last().unwrap(), HARD_PROMPT);
            assert!(args.len() > at + 2, "one word alone would go to a shell");
            assert!(args[..at].contains(&"--bg".to_owned()) && args[..at].contains(&"--name".to_owned()));
        }
        assert!(!command_of(&launch(RunAgent::Codex, "x"), false).contains(&"--name".to_owned()));
        let long = Launch { label: "build-feature-1234567-and-12-more".into(), ..launch(RunAgent::Codex, "x") };
        assert!(!command_of(&long, true).contains(&"--name".to_owned()));
    }

    #[test]
    fn a_reply_names_the_terminal_and_an_error_its_kind() {
        assert_eq!(address_in(&json!({"address": "t7", "state": "live", "turn": 0, "agent": "claude"})).unwrap(), "t7");
        for reply in [json!({}), json!({"address": "--help"}), json!({"address": "box/t7"}), json!([])] {
            assert!(address_in(&reply).is_err(), "{reply}");
        }
        let Trouble(kind, message) = trouble_in(r#"{"error":{"kind":"not_found","message":"no terminal t9","hint":"..."}}"#);
        assert_eq!((kind.as_str(), message.as_str()), ("not_found", "no terminal t9"));
        let Trouble(kind, message) = trouble_in("error: cannot start core\nhint: none");
        assert_eq!((kind.as_str(), message.as_str()), ("", "cannot start core"));
    }

    #[test]
    fn a_terminal_that_is_gone_or_of_another_program_is_closed() {
        let mut run = run_in(Multiplexer::Hc, "t7", "t7");
        run.label = "fix-bug-1".into();
        let terminal =
            |label: &str| json!({"address": "t7", "labels": {"xtstack": label}, "state": "live", "status": {"state": "working"}});
        assert_eq!(state(&run, Ok(terminal("fix-bug-1"))), Ok(RunState::Working));
        assert_eq!(state(&run, Ok(terminal("fix-bug-2"))), Ok(RunState::Closed));
        let trouble = |kind: &str| Err(Trouble(kind.into(), "why".into()));
        assert_eq!(state(&run, trouble("not_found")), Ok(RunState::Closed));
        assert_eq!(state(&run, trouble("unavailable")), Err("why".into()), "no answer does not close a run");
        assert!(state(&run, Ok(json!(null))).is_err());
    }
}
