//! Sessions in Rex, with the `rex` command.

use std::process::{Command, Stdio};

use serde_json::Value;
use xtstack_core::runs::read_run_status::state_of;
use xtstack_core::runs::run_model::{Multiplexer, Run, RunState};

use crate::multiplexers::{Launch, Sessions, Spot, find_program, is_late, not_found, run};

pub(crate) struct Rex;

fn rex(args: &[&str]) -> Result<String, String> {
    let path = find_program("rex").ok_or_else(|| not_found(Multiplexer::Rex.name(), "rex"))?;
    // A command without a target would act on the terminal that started XTStack.
    let out = run(Command::new(path).args(args).env_remove("REX_BLOCK").env_remove("REX_SESSION"), "Rex");
    out.map_err(|said| said.lines().next().unwrap_or("Rex reported an error").trim_start_matches("Error: ").to_owned())
}

fn rex_json(args: &[&str]) -> Result<Value, String> {
    serde_json::from_str(&rex(args)?).map_err(|_| "Rex sent a reply that XTStack cannot read.".to_owned())
}

fn call(session: &str, block: &str, method: &str) -> Result<Value, String> {
    rex_json(&["--autostart=false", "block", "call", "-s", session, "-b", block, method])
}

/// What follows `rex`. Each argument goes to the agent as it is, without a shell that reads it.
fn command_of(launch: &Launch) -> Vec<&str> {
    let mut args = vec!["new", &launch.label, "--cwd", &launch.folder, "--json"];
    if launch.exits {
        // Rex closes the terminal of a program that exits, and its result with it.
        args.push("--keep-open");
    }
    args.extend(["--", &launch.program]);
    args.extend(launch.args.iter().map(String::as_str));
    args
}

fn state(run: &Run) -> Result<RunState, String> {
    let (Ok(status), Ok(process)) = (call(&run.session, &run.block, "program_status"), call(&run.session, &run.block, "process")) else {
        // The pane is closed or Rex is busy. The next look tells.
        let blocks = rex_json(&["--autostart=false", "block", "ls", "-s", &run.session, "--json"])?;
        let here = blocks["blocks"].as_array().is_some_and(|all| all.iter().any(|b| b["block_id"] == run.block.as_str()));
        return Ok(if here { run.state } else { RunState::Closed });
    };
    Ok(state_of(run.agent, &status, &process, run.seen, is_late(run)))
}

impl Sessions for Rex {
    fn check(&self) -> Result<(), String> {
        find_program("rex").map(drop).ok_or_else(|| not_found(Multiplexer::Rex.name(), "rex"))
    }

    fn start(&self, launch: &Launch) -> Result<Spot, String> {
        let made = rex_json(&command_of(launch))?;
        let part = |value: &Value| value.as_str().map(str::to_owned).ok_or("Rex did not name the new session.".to_owned());
        Ok((part(&made["session_id"])?, part(&made["initial_windows"][0]["block_ids"][0])?))
    }

    fn look(&self, runs: &[&Run]) -> Result<Vec<RunState>, String> {
        let listed = rex_json(&["--autostart=false", "ls", "--json"])?;
        let alive = |id: &str| listed["sessions"].as_array().is_some_and(|all| all.iter().any(|s| s["session_id"] == id));
        runs.iter().map(|run| if alive(&run.session) { state(run) } else { Ok(RunState::Closed) }).collect()
    }

    fn show(&self, run: &Run) -> Result<(), String> {
        if cfg!(target_os = "macos") {
            let opened = Command::new("/usr/bin/open").args(["-a", "Rex"]).stdin(Stdio::null()).status();
            if !opened.is_ok_and(|status| status.success()) {
                return Err("The Rex app did not open.".into());
            }
        }
        rex(&["do", "session.select", &format!("session_id={}", run.session)]).map(drop).map_err(|_| {
            format!("Choose the session {} in Rex. XTStack can choose it for you when Remote Control is on in Rex.", run.label)
        })
    }
}

#[cfg(test)]
mod tests {
    use xtstack_core::runs::run_model::{Job, RunAgent, RunAsk, RunReply};

    use super::*;
    use crate::multiplexers::answer;
    use crate::multiplexers::tests::{HARD_PROMPT, launch};

    #[test]
    fn the_prompt_is_one_argument_and_only_an_agent_that_exits_keeps_its_terminal() {
        for agent in RunAgent::ALL {
            let launch = launch(agent, HARD_PROMPT);
            let args = command_of(&launch);
            let at = args.iter().position(|arg| *arg == "--").unwrap();
            assert_eq!(args[at + 1], "/bin/agent");
            assert_eq!(*args.last().unwrap(), HARD_PROMPT);
            assert_eq!(args[..at].contains(&"--keep-open"), agent == RunAgent::Dsh);
        }
    }

    /// Starts a real agent and closes its session when it begins to work. The item does not exist.
    /// Run it by hand: `cargo test -p xtstack-platform a_real_run -- --ignored`
    #[test]
    #[ignore = "needs Rex, Claude Code and an SXP folder, and sends one prompt"]
    fn a_real_run_works_without_a_key_press() {
        let wait = std::time::Duration::from_millis(100);
        let subject = xtstack_core::tasks::task_prompts::Subject {
            org: "demo".into(),
            project: "Demo".into(),
            repo: None,
            id: 999_999_999,
            kind: "Bug".into(),
            title: "Demo".into(),
        };
        let job = Job::new(xtstack_core::tasks::task_prompts::TaskKind::FixBug, vec![subject], "This is a test. Stop now.");
        let job = Job { multiplexer: Multiplexer::Rex, ..job };
        let RunReply::Started(runs, error) = answer(RunAsk::Start(vec![job]), &std::env::temp_dir()) else { panic!() };
        assert_eq!(error, None);
        let run = runs[0].clone();
        let mut state = RunState::Starting;
        for _ in 0..150 {
            state = Rex.look(&[&run]).map_or(state, |states| states[0]);
            if state != RunState::Starting {
                break;
            }
            std::thread::sleep(wait);
        }
        let mut screen = String::new();
        for _ in 0..30 {
            screen = rex(&["capture", "-s", &run.session, "-b", &run.block, "--trim"]).unwrap_or_default();
            if screen.contains("Fix the bug") {
                break;
            }
            std::thread::sleep(wait);
        }
        rex(&["session", "kill", &run.session]).unwrap();
        std::thread::sleep(wait * 10);
        let after = Rex.look(&[&run]);
        assert_eq!(state, RunState::Working);
        assert!(screen.contains("Fix the bug"), "{screen}");
        assert_eq!(after.unwrap()[0], RunState::Closed);
    }
}
