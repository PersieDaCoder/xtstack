//! Opens and watches terminal sessions with the `rex` command.
//!
//! A run starts with its task as the first prompt, `claude "<prompt>"`. Nothing here sends a
//! second text or answers an agent.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::Value;
use xtstack_core::runs::read_run_status::{is_step_file, state_of, step_of};
use xtstack_core::runs::run_model::{Job, Run, RunAsk, RunReply, RunState, Sight};

const NO_REX: &str = "Rex is not installed, or its command was not found.";
const NO_FOLDER: &str = "The SXP folder was not found. Set a folder in Settings, Tasks.";
/// Milliseconds after which an agent has started, or waits for the user.
const START_TIME: i64 = 20_000;

fn home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).filter(|h| !h.is_empty()).map(PathBuf::from)
}

/// An app that starts from the Finder has a short `PATH`, so the folder of the Rex server counts too.
fn find_rex() -> Option<PathBuf> {
    let name = format!("rex{}", std::env::consts::EXE_SUFFIX);
    let mut folders: Vec<PathBuf> = std::env::var_os("PATH").map(|path| std::env::split_paths(&path).collect()).unwrap_or_default();
    if let Some(home) = home() {
        folders
            .push(home.join("Library/Application Support/com.superlogical.rex/RexServer/Versions/Current/Rex Server.app/Contents/MacOS"));
        folders.push(home.join(".local/bin"));
    }
    folders.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    folders.into_iter().map(|folder| folder.join(&name)).find(|path| path.is_file())
}

fn rex(args: &[&str]) -> Result<String, String> {
    let path = find_rex().ok_or(NO_REX)?;
    let out = Command::new(path)
        .args(args)
        // A command without a target would act on the terminal that started XTStack.
        .env_remove("REX_BLOCK")
        .env_remove("REX_SESSION")
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("Rex did not start: {}", error.kind()))?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
    }
    let said = String::from_utf8_lossy(&out.stderr);
    Err(said.lines().next().unwrap_or("Rex reported an error").trim_start_matches("Error: ").to_owned())
}

fn rex_json(args: &[&str]) -> Result<Value, String> {
    serde_json::from_str(&rex(args)?).map_err(|_| "Rex sent a reply that XTStack cannot read.".to_owned())
}

/// The folder that XTStack finds without a setting.
fn is_workspace(folder: &Path) -> bool {
    folder.join("apps/TMRW-XP-POC").is_dir()
}

fn workspace(typed: &str) -> Result<PathBuf, String> {
    let typed = typed.trim();
    let home = home().ok_or("The home folder is not known.")?;
    if typed.is_empty() {
        let parents = ["", "coding", "code", "dev", "projects", "Projects"].map(|name| home.join(name));
        return parents.iter().map(|parent| parent.join("SXP")).find(|folder| is_workspace(folder)).ok_or(NO_FOLDER.to_owned());
    }
    let folder = typed.strip_prefix("~/").map_or_else(|| PathBuf::from(typed), |rest| home.join(rest));
    if folder.is_dir() { Ok(folder) } else { Err(format!("{typed} is not a folder.")) }
}

fn check(folder: &str) -> Result<String, String> {
    find_rex().ok_or(NO_REX)?;
    workspace(folder).map(|folder| folder.display().to_string())
}

fn call(session: &str, block: &str, method: &str) -> Result<Value, String> {
    rex_json(&["--autostart=false", "block", "call", "-s", session, "-b", block, method])
}

fn start(folder: &str, job: &Job) -> Result<Run, String> {
    let made = rex_json(&["new", &job.label(), "--cwd", folder, "--json", "--", "claude", &job.prompt])?;
    let part = |value: &Value| value.as_str().map(str::to_owned).ok_or("Rex did not name the new session.".to_owned());
    let session = part(&made["session_id"])?;
    let block = part(&made["initial_windows"][0]["block_ids"][0])?;
    Ok(job.clone().started(session, block, xtstack_core::dates::now()))
}

fn start_all(folder: &str, jobs: &[Job]) -> RunReply {
    let folder = match check(folder) {
        Ok(folder) => folder,
        Err(error) => return RunReply::Started(Vec::new(), Some(error)),
    };
    let mut runs = Vec::new();
    for job in jobs {
        match start(&folder, job) {
            Ok(run) => runs.push(run),
            Err(error) => return RunReply::Started(runs, Some(format!("{}: {error}", job.label()))),
        }
    }
    RunReply::Started(runs, None)
}

/// xt-build, if the agent uses it, writes one file for each spec here.
fn step(id: u32, since: i64) -> Option<String> {
    let files = std::fs::read_dir(std::env::temp_dir().join("xt-rules-marks")).ok()?;
    files
        .flatten()
        .filter(|file| is_step_file(&file.file_name().to_string_lossy(), id))
        .filter_map(|file| Some((file.metadata().ok()?.modified().ok()?, file.path())))
        .max()
        .and_then(|(_, path)| serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok())
        .and_then(|marks: Value| step_of(&marks, since))
}

fn look(runs: &[Run]) -> Result<Vec<Sight>, String> {
    let listed = rex_json(&["--autostart=false", "ls", "--json"])?;
    let alive = |id: &str| listed["sessions"].as_array().is_some_and(|all| all.iter().any(|s| s["session_id"] == id));
    let mut out = Vec::new();
    for run in runs {
        let step = match run.subjects.as_slice() {
            [one] if one.repo.is_none() => step(one.id, run.started),
            _ => None,
        };
        let state = if alive(&run.session) {
            let (Ok(status), Ok(process)) = (call(&run.session, &run.block, "program_status"), call(&run.session, &run.block, "process"))
            else {
                // The pane is closed or Rex is busy. The next look tells.
                let blocks = rex_json(&["--autostart=false", "block", "ls", "-s", &run.session, "--json"])?;
                let here = blocks["blocks"].as_array().is_some_and(|all| all.iter().any(|b| b["block_id"] == run.block.as_str()));
                let state = if here { run.state } else { RunState::Closed };
                out.push(Sight { block: run.block.clone(), state, step });
                continue;
            };
            state_of(&status, &process, run.seen, xtstack_core::dates::now() - run.started > START_TIME)
        } else {
            RunState::Closed
        };
        out.push(Sight { block: run.block.clone(), state, step });
    }
    Ok(out)
}

fn show(session: &str, label: &str) -> Result<(), String> {
    if cfg!(target_os = "macos") {
        let opened = Command::new("/usr/bin/open").args(["-a", "Rex"]).stdin(Stdio::null()).status();
        if !opened.is_ok_and(|status| status.success()) {
            return Err("The Rex app did not open.".into());
        }
    }
    rex(&["do", "session.select", &format!("session_id={session}")])
        .map(drop)
        .map_err(|_| format!("Choose the session {label} in Rex. XTStack can choose it for you when Remote Control is on in Rex."))
}

pub fn answer(ask: RunAsk) -> RunReply {
    match ask {
        RunAsk::Check { folder } => RunReply::Checked(check(&folder)),
        RunAsk::Start { folder, jobs } => start_all(&folder, &jobs),
        RunAsk::Look(runs) => RunReply::Looked(look(&runs)),
        RunAsk::Show { session, label } => RunReply::Shown(show(&session, &label)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typed_folder_must_exist() {
        let root = std::env::temp_dir().join(format!("xtstack-workspace-{}", std::process::id()));
        std::fs::create_dir_all(root.join("apps")).unwrap();
        let path = root.display().to_string();
        assert!(!is_workspace(&root));
        assert_eq!(workspace(&path), Ok(root.clone()));
        std::fs::remove_dir_all(root).unwrap();
        assert!(workspace(&path).is_err());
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
        let RunReply::Started(runs, error) = answer(RunAsk::Start { folder: String::new(), jobs: vec![job] }) else { panic!() };
        assert_eq!(error, None);
        let run = runs[0].clone();
        let mut state = RunState::Starting;
        for _ in 0..150 {
            state = look(&runs).map_or(state, |sights| sights[0].state);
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
        let after = look(&runs);
        assert_eq!(state, RunState::Working);
        assert!(screen.contains("Fix the bug"), "{screen}");
        assert_eq!(after.unwrap()[0].state, RunState::Closed);
    }
}
