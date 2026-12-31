//! Opens and watches the sessions of the runs in the programs that can hold them.
//!
//! A run starts with its task as the first prompt, such as `claude "<prompt>"`. Nothing here sends
//! a second text or answers an agent. Each holder has its own file and implements [`Sessions`].

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::Value;
use xtstack_core::runs::read_run_status::{is_step_file, step_of};
use xtstack_core::runs::run_model::{Job, Looked, Multiplexer, Ready, Run, RunAgent, RunAsk, RunPlace, RunReply, RunState, Sight};

use crate::hc_sessions::Hc;
use crate::project_folders::{GitClone, clones, folder_for};
use crate::rex_sessions::Rex;
use crate::terminal_sessions::Terminal;

/// Milliseconds after which an agent has started, or waits for the user.
const START_TIME: i64 = 20_000;

/// The program of a new session.
pub(crate) struct Launch {
    pub label: String,
    pub folder: String,
    /// A whole path, because the shell of a session can have a shorter `PATH` than XTStack.
    pub program: String,
    /// Each one goes to the program as it is.
    pub args: Vec<String>,
    /// The program exits after its task, and the user reads its answer then.
    pub exits: bool,
}

/// Where a session is: the session and its terminal, in the words of the holder.
pub(crate) type Spot = (String, String);

/// What holds sessions. To add one, implement this, and add it to `Multiplexer` and to [`sessions`].
pub(crate) trait Sessions {
    /// `Err`: why it cannot be used on this computer.
    fn check(&self) -> Result<(), String>;
    fn start(&self, launch: &Launch) -> Result<Spot, String>;
    /// One state for each run, in the same order. `Err`: it does not answer.
    fn look(&self, runs: &[&Run]) -> Result<Vec<RunState>, String>;
    fn show(&self, run: &Run) -> Result<(), String>;
}

fn sessions(holder: Multiplexer, data: &Path) -> Box<dyn Sessions> {
    match holder {
        Multiplexer::Terminal => Box::new(Terminal::new(data)),
        Multiplexer::Rex => Box::new(Rex),
        Multiplexer::Hc => Box::new(Hc),
    }
}

fn home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).filter(|h| !h.is_empty()).map(PathBuf::from)
}

/// An app that starts from the Finder has a short `PATH`, so the usual folders of commands count too.
/// A link to a file that is gone does not count.
pub(crate) fn find_program(name: &str) -> Option<PathBuf> {
    let name = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let mut folders: Vec<PathBuf> = std::env::var_os("PATH").map(|path| std::env::split_paths(&path).collect()).unwrap_or_default();
    if let Some(home) = home() {
        folders
            .push(home.join("Library/Application Support/com.superlogical.rex/RexServer/Versions/Current/Rex Server.app/Contents/MacOS"));
        folders.extend([".local/bin", ".volta/bin"].map(|folder| home.join(folder)));
    }
    folders.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    first_file(folders, &name)
}

fn first_file(folders: Vec<PathBuf>, name: &str) -> Option<PathBuf> {
    folders.into_iter().map(|folder| folder.join(name)).find(|path| path.is_file())
}

pub(crate) fn not_found(name: &str, command: &str) -> String {
    format!("{name} is not installed, or its command `{command}` was not found.")
}

fn find_agent(agent: RunAgent) -> Result<String, String> {
    let path = find_program(agent.command());
    path.map(|path| path.display().to_string()).ok_or_else(|| not_found(agent.name(), agent.command()))
}

/// Runs a command to its end. `Err`: what it wrote about its error.
pub(crate) fn run(command: &mut Command, name: &str) -> Result<String, String> {
    let out = command.stdin(Stdio::null()).output().map_err(|error| format!("{name} did not start: {}", error.kind()))?;
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    if out.status.success() { Ok(text(&out.stdout)) } else { Err(text(&out.stderr)) }
}

fn usable(holder: Multiplexer, data: &Path) -> Result<Multiplexer, String> {
    sessions(holder, data).check().map(|()| holder).map_err(|why| holder.refusal(&why))
}

fn check(multiplexer: Multiplexer, agent: RunAgent, places: &[RunPlace], data: &Path) -> Ready {
    let folders = find_agent(agent).and_then(|_| {
        let home = home().ok_or("The home folder is not known.")?;
        let clones = clones(&home);
        Ok(places.iter().map(|place| folder_for(place, &home, &clones).map(|folder| folder.display().to_string())).collect())
    });
    let missing = |holder: Multiplexer| Some((holder, sessions(holder, data).check().err()?));
    Ready { holder: usable(multiplexer, data), folders, missing: Multiplexer::ALL.into_iter().filter_map(missing).collect() }
}

fn launch_of(job: &Job, folder: String, program: String) -> Launch {
    Launch { label: job.label(), folder, program, args: job.agent.arguments(&job.prompt), exits: !job.agent.stays_open() }
}

fn start(job: &Job, home: &Path, clones: &[GitClone], data: &Path) -> Result<Run, String> {
    let folder = folder_for(&job.place(), home, clones)?.display().to_string();
    let launch = launch_of(job, folder, find_agent(job.agent)?);
    let holder = usable(job.multiplexer, data)?;
    let (session, block) = sessions(holder, data).start(&launch)?;
    Ok(job.clone().started(holder, session, block, xtstack_core::dates::now()))
}

/// Each job gets its own session. In Terminal, one that fails does not stop the others.
pub(crate) fn start_each(jobs: &[Job], start: impl Fn(&Job) -> Result<Run, String>) -> RunReply {
    let (mut runs, mut errors) = (Vec::new(), Vec::new());
    for job in jobs {
        match start(job) {
            Ok(run) => runs.push(run),
            Err(error) => {
                errors.push(format!("{}: {error}", job.label()));
                if job.multiplexer != Multiplexer::Terminal {
                    break;
                }
            }
        }
    }
    RunReply::Started(runs, (!errors.is_empty()).then(|| errors.join("\n")))
}

fn start_all(jobs: &[Job], data: &Path) -> RunReply {
    let Some(home) = home() else { return RunReply::Started(Vec::new(), Some("The home folder is not known.".into())) };
    let clones = clones(&home);
    start_each(jobs, |job| start(job, &home, &clones, data))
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

/// The run is open for longer than a start takes.
pub(crate) fn is_late(run: &Run) -> bool {
    xtstack_core::dates::now() - run.started > START_TIME
}

fn look(holder: Multiplexer, runs: &[&Run], data: &Path) -> Result<Vec<Sight>, String> {
    let sight = |(run, state): (&&Run, RunState)| {
        let step = match run.subjects.as_slice() {
            [one] if one.repo.is_none() => step(one.id, run.started),
            _ => None,
        };
        Sight { block: run.block.clone(), state, step }
    };
    Ok(runs.iter().zip(sessions(holder, data).look(runs)?).map(sight).collect())
}

/// Looks at all holders at the same time, so a slow one does not hold up the others.
fn look_all(runs: &[Run], data: &Path) -> Vec<Looked> {
    std::thread::scope(|scope| {
        let looks: Vec<_> = Multiplexer::ALL
            .into_iter()
            .map(|holder| (holder, runs.iter().filter(|run| run.holder == holder).collect::<Vec<_>>()))
            .filter(|(_, runs)| !runs.is_empty())
            .map(|(holder, runs)| (holder, scope.spawn(move || look(holder, &runs, data))))
            .collect();
        let ended = |_| Err("The look stopped with an error.".to_owned());
        looks.into_iter().map(|(holder, look)| Looked { holder, sights: look.join().unwrap_or_else(ended) }).collect()
    })
}

/// `data` is the data folder of XTStack.
pub fn answer(ask: RunAsk, data: &Path) -> RunReply {
    match ask {
        RunAsk::Check { ticket, multiplexer, agent, places } => RunReply::Checked(ticket, check(multiplexer, agent, &places, data)),
        RunAsk::Start(jobs) => start_all(&jobs, data),
        RunAsk::Look(runs) => RunReply::Looked(look_all(&runs, data)),
        RunAsk::Show(run) => RunReply::Shown(sessions(run.holder, data).show(&run)),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A prompt with all that a shell would read.
    pub(crate) const HARD_PROMPT: &str = "Fix \"it\" and 'that'; echo $HOME `id` $(id) \\ !! %s\n- one\n\n* & | > x\ttab é";

    pub(crate) fn launch(agent: RunAgent, prompt: &str) -> Launch {
        let job = Job { prompt: prompt.into(), ..Job::new(Default::default(), Vec::new(), "") }.with(agent, &Default::default());
        launch_of(&job, "/work".into(), "/bin/agent".into())
    }

    pub(crate) fn run_in(holder: Multiplexer, session: &str, block: &str) -> Run {
        let job = Job::new(Default::default(), Vec::new(), "");
        job.started(holder, session.into(), block.into(), xtstack_core::dates::now())
    }

    #[test]
    fn a_link_to_a_program_that_is_gone_is_not_installed() {
        let folder = std::env::temp_dir().join(format!("xtstack-programs-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("rex"), "").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(folder.join("gone"), folder.join("hc")).unwrap();
        let found = |name: &str| first_file(vec![folder.join("none"), folder.clone()], name).is_some();
        assert_eq!((found("rex"), found("hc"), found("claude")), (true, false, false));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn the_trouble_of_one_holder_does_not_hide_the_runs_of_another() {
        let data = std::env::temp_dir().join(format!("xtstack-looks-{}", std::process::id()));
        // This one has no files, and its start is long ago. The block of the other one is not valid.
        let gone = Run { started: 0, ..run_in(Multiplexer::Terminal, "", "xtstack-run-1") };
        let odd = run_in(Multiplexer::Hc, "", "--help");
        let looks = look_all(&[odd, gone], &data);
        let found: Vec<(Multiplexer, Option<RunState>)> =
            looks.iter().map(|look| (look.holder, look.sights.as_ref().ok().map(|sights| sights[0].state))).collect();
        assert_eq!(found, [(Multiplexer::Terminal, Some(RunState::Closed)), (Multiplexer::Hc, None)]);
    }
}
