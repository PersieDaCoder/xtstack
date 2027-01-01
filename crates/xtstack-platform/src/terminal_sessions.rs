//! Sessions in the terminal app of the system. This is the usual way: it needs no other program.
//!
//! Each session gets its own window, or its own tab where a terminal opens one without a permission. It
//! runs a small script that only its user can read and that deletes itself first. The script leaves three
//! notes for XTStack: its process, its terminal device, and the exit code of the agent.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime};

use xtstack_core::dates;
use xtstack_core::runs::run_model::{Run, RunState};

use crate::multiplexers::{Launch, Sessions, Spot, find_program, run};

const PREFIX: &str = "xtstack-run-";
/// Milliseconds after which a window that did not start its script does not come any more.
const OPEN_TIME: i64 = 5 * 60_000;
/// Files that no run asked for are deleted after this time.
const KEEP: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// The usual terminals of Linux, and what each one wants before a command. Some open a tab.
const LINUX: [(&str, &[&str]); 8] = [
    ("xdg-terminal-exec", &[]),
    ("x-terminal-emulator", &["-e"]),
    ("gnome-terminal", &["--tab", "--"]),
    ("konsole", &["--new-tab", "-e"]),
    ("xfce4-terminal", &["--tab", "-x"]),
    ("kitty", &[]),
    ("alacritty", &["-e"]),
    ("xterm", &["-e"]),
];

pub(crate) struct Terminal {
    /// Holds one folder for each run.
    root: PathBuf,
    /// Opens a terminal that runs this file, and does not wait for its end.
    open: fn(&Path) -> Result<(), String>,
}

/// One word for `sh`. Nothing in single quotes has a meaning, except the quote itself.
fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// `files` is where the script leaves its notes.
fn script(launch: &Launch, files: &Path) -> Result<String, String> {
    let words: Vec<String> = std::iter::once(&launch.program).chain(&launch.args).map(|word| quoted(word)).collect();
    let note = |name: &str| quoted(&files.join(name).display().to_string());
    let pause = "printf '\\nPress Return to close. '; read -r _";
    let out = [
        "#!/bin/sh".to_owned(),
        "rm -f -- \"$0\"".to_owned(),
        format!("tty > {}", note("tty")),
        format!("echo \"$$\" > {}", note("pid")),
        // The agent gets Ctrl+C, and the script stays to write the exit code.
        "trap : INT QUIT".to_owned(),
        format!("printf '\\033]0;%s\\007' {}", quoted(&launch.label)),
        // Claude Code would replace the title, and the user could not tell the windows apart.
        "export CLAUDE_CODE_DISABLE_TERMINAL_TITLE=1".to_owned(),
        format!("cd -- {} && {}", quoted(&launch.folder), words.join(" ")),
        "code=$?".to_owned(),
        format!("echo \"$code\" > {}", note("exit")),
        if launch.exits { pause.to_owned() } else { format!("if [ \"$code\" -ne 0 ]; then {pause}; fi") },
    ];
    let out = out.join("\n") + "\n";
    if out.contains('\0') { Err("The task has a character that a terminal cannot take.".into()) } else { Ok(out) }
}

/// Only this user can open the folder. It must be new.
fn private_folder(path: &Path) -> std::io::Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(path)
}

fn private_file(path: &Path, text: &str) -> std::io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o700);
    std::io::Write::write_all(&mut options.open(path)?, text.as_bytes())
}

fn number_in(file: &Path) -> Option<i64> {
    std::fs::read_to_string(file).ok()?.trim().parse().ok()
}

/// The script of this run still runs. A number that another process has now does not count.
fn is_alive(pid: i64, block: &str) -> Result<bool, String> {
    let out = Command::new("ps").args(["-ww", "-o", "command=", "-p", &pid.to_string()]).stdin(Stdio::null()).output();
    let out = out.map_err(|error| format!("The processes cannot be read: {}", error.kind()))?;
    Ok(String::from_utf8_lossy(&out.stdout).contains(block))
}

fn delete(files: &Path) {
    for name in ["start.command", "tty", "pid", "exit"] {
        let _ = std::fs::remove_file(files.join(name));
    }
    let _ = std::fs::remove_dir(files);
}

fn is_block(text: &str) -> bool {
    text.starts_with(PREFIX) && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn linux_terminal() -> Option<(PathBuf, &'static [&'static str])> {
    LINUX.iter().find_map(|(name, before)| Some((find_program(name)?, *before)))
}

/// macOS opens a window for each file. A tab would need the permission to control Terminal.
fn open_window(file: &Path) -> Result<(), String> {
    if cfg!(target_os = "macos") {
        return run(Command::new("/usr/bin/open").args(["-a", "Terminal"]).arg(file), "Terminal").map(drop);
    }
    let (program, before) = linux_terminal().ok_or(NO_TERMINAL)?;
    let mut command = Command::new(program);
    command.args(before).arg("/bin/sh").arg(file).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    // Ctrl+C in the terminal that started XTStack does not reach the window.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut window = command.spawn().map_err(|error| format!("The terminal did not start: {}", error.kind()))?;
    std::thread::spawn(move || window.wait());
    Ok(())
}

const NO_TERMINAL: &str = "No terminal app was found.";

impl Terminal {
    pub(crate) fn new(data: &Path) -> Terminal {
        Terminal { root: data.join("terminal-runs"), open: open_window }
    }

    /// Writes the script in a new folder, and gives the name of the folder.
    fn prepare(&self, launch: &Launch) -> Result<String, String> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let block = format!("{PREFIX}{}-{}-{}", dates::now(), std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let files = self.root.join(&block);
        let text = script(launch, &files)?;
        let made = std::fs::create_dir_all(&self.root)
            .and_then(|()| private_folder(&files))
            .and_then(|()| private_file(&files.join("start.command"), &text));
        if let Err(error) = made {
            delete(&files);
            return Err(format!("The start file was not written: {}", error.kind()));
        }
        Ok(block)
    }

    /// The process of the run lives, so its window is open.
    fn is_open(&self, block: &str) -> Result<bool, String> {
        number_in(&self.root.join(block).join("pid")).map_or(Ok(false), |pid| is_alive(pid, block))
    }

    /// Deletes what is left of runs that the user removed from the list.
    fn sweep(&self) {
        let Ok(entries) = std::fs::read_dir(&self.root) else { return };
        let is_old = |at: SystemTime| at.elapsed().is_ok_and(|age| age > KEEP);
        for entry in entries.flatten().filter(|entry| is_block(&entry.file_name().to_string_lossy())) {
            let files = entry.path();
            let open = self.is_open(&entry.file_name().to_string_lossy()) != Ok(false);
            if !open && entry.metadata().and_then(|about| about.modified()).is_ok_and(is_old) {
                delete(&files);
            }
        }
    }

    fn state(&self, run: &Run) -> Result<RunState, String> {
        if !is_block(&run.block) {
            return Ok(RunState::Closed);
        }
        let files = self.root.join(&run.block);
        if matches!(run.state, RunState::Finished | RunState::Broken) {
            // The list has the result. The window can still show the answer.
            if !self.is_open(&run.block)? {
                delete(&files);
            }
            return Ok(run.state);
        }
        let ended = || number_in(&files.join("exit")).map(|code| if code == 0 { RunState::Finished } else { RunState::Broken });
        if let Some(state) = ended() {
            return Ok(state);
        }
        if self.is_open(&run.block)? {
            return Ok(RunState::Running);
        }
        if !files.join("pid").exists() && dates::now() - run.started <= OPEN_TIME && files.exists() {
            return Ok(RunState::Starting);
        }
        // It can end between the two questions. Else its window was closed, or never came.
        Ok(ended().unwrap_or_else(|| {
            delete(&files);
            RunState::Closed
        }))
    }
}

impl Sessions for Terminal {
    fn check(&self) -> Result<(), String> {
        if cfg!(windows) {
            return Err("XTStack cannot open an agent in a terminal on Windows yet.".into());
        }
        if cfg!(target_os = "macos") || linux_terminal().is_some() { Ok(()) } else { Err(NO_TERMINAL.into()) }
    }

    fn start(&self, launch: &Launch) -> Result<Spot, String> {
        self.sweep();
        let block = self.prepare(launch)?;
        let files = self.root.join(&block);
        (self.open)(&files.join("start.command")).inspect_err(|_| delete(&files))?;
        Ok((block.clone(), block))
    }

    fn look(&self, runs: &[&Run]) -> Result<Vec<RunState>, String> {
        runs.iter().map(|run| self.state(run)).collect()
    }

    /// Terminal of macOS brings a window to the front when its device gets this sequence. The agent does not
    /// get it, and it needs no permission. Other terminals ignore it.
    fn show(&self, asked: &Run) -> Result<(), String> {
        let find = format!("Look for the window {}.", asked.label);
        if !cfg!(target_os = "macos") {
            return Err(format!("XTStack cannot bring a terminal to the front on this system. {find}"));
        }
        // The device of a window that is closed can belong to another window now.
        let open = is_block(&asked.block) && self.is_open(&asked.block)?;
        let raised = open && std::fs::read_to_string(self.root.join(&asked.block).join("tty")).is_ok_and(|device| raise(device.trim()));
        run(Command::new("/usr/bin/open").args(["-a", "Terminal"]), "Terminal")?;
        if raised { Ok(()) } else { Err(format!("Terminal is in front, but not the window of this run. {find}")) }
    }
}

fn raise(device: &str) -> bool {
    let write = || std::io::Write::write_all(&mut std::fs::OpenOptions::new().write(true).open(device)?, b"\x1b[5t");
    device.starts_with("/dev/tty") && write().is_ok()
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use xtstack_core::runs::run_model::{Job, Multiplexer, RunAgent, RunReply};
    use xtstack_core::tasks::task_prompts::Subject;

    use super::*;
    use crate::multiplexers::start_each;
    use crate::multiplexers::tests::{HARD_PROMPT, launch, run_in};

    struct Data(PathBuf);

    impl Data {
        fn new(name: &str) -> Data {
            // A space and a quote, as a folder of a user can have.
            Data(std::env::temp_dir().join(format!("xtstack it's {name} {}", std::process::id())))
        }

        /// Runs the scripts without a window. What each one writes is in `said`.
        fn terminal(&self) -> Terminal {
            Terminal { open: play, ..Terminal::new(&self.0) }
        }

        fn said(&self, block: &str) -> String {
            std::fs::read_to_string(self.0.join("terminal-runs").join(format!("{block}.out"))).unwrap()
        }
    }

    impl Drop for Data {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn play(file: &Path) -> Result<(), String> {
        let out = std::fs::File::create(file.parent().unwrap().with_extension("out")).unwrap();
        let mut window = Command::new("/bin/sh").arg(file).stdin(Stdio::null()).stdout(out).stderr(Stdio::null()).spawn().unwrap();
        std::thread::spawn(move || window.wait());
        Ok(())
    }

    fn program(path: &str, args: &[&str]) -> Launch {
        let args = args.iter().map(|arg| (*arg).to_owned()).collect();
        Launch { label: "fix-bug-1".into(), folder: "/".into(), program: path.into(), args, exits: true }
    }

    fn started(terminal: &Terminal, launch: &Launch) -> Run {
        let (session, block) = terminal.start(launch).unwrap();
        run_in(Multiplexer::Terminal, &session, &block)
    }

    fn state(terminal: &Terminal, run: &Run) -> RunState {
        terminal.look(&[run]).unwrap()[0]
    }

    fn wait_for(terminal: &Terminal, run: &Run, want: RunState) {
        for _ in 0..200 {
            if state(terminal, run) == want {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("the run is {:?} and not {want:?}", state(terminal, run));
    }

    /// Ends the script as a closed window does.
    fn hang_up(terminal: &Terminal, run: &Run) {
        let pid = number_in(&terminal.root.join(&run.block).join("pid")).unwrap();
        assert!(Command::new("kill").args(["-HUP", &pid.to_string()]).status().unwrap().success());
    }

    #[test]
    fn a_shell_gives_the_prompt_to_the_agent_as_it_is() {
        let data = Data::new("prompt");
        let terminal = data.terminal();
        for prompt in [HARD_PROMPT, "--version", "-n", "'", "''\\''", "$(touch /tmp/no)\n`id`", "a\\", "\r\n!x"] {
            let args: Vec<String> = launch(RunAgent::Codex, prompt).args;
            let made = Launch { args: [vec!["<%s>".to_owned()], args.clone()].concat(), ..program("/usr/bin/printf", &[]) };
            let run = started(&terminal, &made);
            wait_for(&terminal, &run, RunState::Finished);
            let said = data.said(&run.block);
            assert!(said.contains(&format!("<{}>", args[0])), "{prompt:?} became {said:?}");
            assert_eq!(said.matches('<').count(), 1 + args[0].matches('<').count(), "it is one word");
        }
        assert!(terminal.start(&program("/bin/echo", &["a\0b"])).is_err());
    }

    #[test]
    fn each_job_has_its_own_terminal_folder_title_prompt_and_end() {
        let data = Data::new("jobs");
        let terminal = data.terminal();
        let job = |id: u32, prompt: &str| {
            let folder = data.0.join(format!("project {id}"));
            std::fs::create_dir_all(&folder).unwrap();
            let subject = Subject { org: "demo".into(), project: "Demo".into(), repo: None, id, kind: "Bug".into(), title: "Demo".into() };
            let job = Job::new(Default::default(), vec![subject], "");
            Job { prompt: prompt.into(), folder: folder.display().to_string(), ..job }
        };
        // The end of each one is its number: 0, 1 and 2.
        let start = |job: &Job| {
            let id = job.subjects[0].id.to_string();
            let args = ["-c", "pwd; echo \"<$1>\"; exit $2", "sh", job.prompt.as_str(), id.as_str()];
            let launch = Launch { label: job.label(), folder: job.folder.clone(), ..program("/bin/sh", &args) };
            let (session, block) = terminal.start(&launch)?;
            Ok(job.clone().started(Multiplexer::Terminal, session, block, dates::now()))
        };
        let jobs = [job(0, "it's one"), job(1, "$two"), job(2, "three\nlines")];
        let RunReply::Started(runs, None) = start_each(&jobs, start) else { panic!() };
        assert_eq!(runs.len(), 3);
        for (run, (job, want)) in runs.iter().zip(jobs.iter().zip([RunState::Finished, RunState::Broken, RunState::Broken])) {
            wait_for(&terminal, run, want);
            let said = data.said(&run.block);
            for part in [format!("\x1b]0;{}\x07", job.label()), format!("project {}\n", job.subjects[0].id), format!("<{}>", job.prompt)] {
                assert!(said.contains(&part), "{part:?} is not in {said:?}");
            }
        }

        let jobs = [job(0, "a"), job(7, "a character \0 that fails"), job(2, "c")];
        let RunReply::Started(runs, Some(error)) = start_each(&jobs, start) else { panic!() };
        let ids: Vec<u32> = runs.iter().map(|run| run.subjects[0].id).collect();
        assert_eq!(ids, [0, 2], "the one that failed does not stop the others");
        assert!(error.starts_with(&jobs[1].label()) && error.lines().count() == 1, "{error}");
        wait_for(&terminal, &runs[1], RunState::Broken);
    }

    #[test]
    fn a_failed_start_in_a_multiplexer_stops_the_rest_as_before() {
        let job = |multiplexer| Job { multiplexer, ..Job::new(Default::default(), Vec::new(), "") };
        for (multiplexer, tries) in [(Multiplexer::Rex, 1), (Multiplexer::Hc, 1), (Multiplexer::Terminal, 3)] {
            let count = std::cell::Cell::new(0);
            let start = |_: &Job| {
                count.set(count.get() + 1);
                Err("no".to_owned())
            };
            start_each(&[job(multiplexer), job(multiplexer), job(multiplexer)], start);
            assert_eq!(count.get(), tries, "{multiplexer:?}");
        }
    }

    #[test]
    fn the_script_is_private_and_deletes_itself_and_the_notes_go_after_the_end() {
        let data = Data::new("files");
        let terminal = Terminal { open: |_| Ok(()), ..data.terminal() };
        let mut run = started(&terminal, &program("/bin/sh", &["-c", "exit 3"]));
        let files = terminal.root.join(&run.block);
        for path in [files.clone(), files.join("start.command")] {
            assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o700, "{path:?}");
        }
        assert_eq!(state(&terminal, &run), RunState::Starting);
        play(&files.join("start.command")).unwrap();
        wait_for(&terminal, &run, RunState::Broken);
        assert!(!files.join("start.command").exists());
        run.state = RunState::Broken;
        for _ in 0..100 {
            assert_eq!(state(&terminal, &run), RunState::Broken, "the result stays");
            if !files.exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(!files.exists());

        let fails = Terminal { open: |_| Err("no window".into()), ..data.terminal() };
        assert_eq!(fails.start(&program("/bin/echo", &["x"])), Err("no window".into()));
        let left = std::fs::read_dir(&terminal.root).unwrap().flatten().filter(|entry| entry.path().is_dir()).count();
        assert_eq!(left, 0, "a start that failed leaves no prompt behind");
    }

    #[test]
    fn a_window_that_never_came_does_not_start_for_ever() {
        let data = Data::new("late");
        let terminal = Terminal { open: |_| Ok(()), ..data.terminal() };
        let run = started(&terminal, &program("/bin/echo", &["x"]));
        assert_eq!(state(&terminal, &Run { started: run.started - OPEN_TIME - 1, ..run.clone() }), RunState::Closed);
        assert!(!terminal.root.join(&run.block).exists());
    }

    #[test]
    fn after_a_restart_of_the_app_each_run_still_has_its_own_state() {
        let data = Data::new("restart");
        let before = data.terminal();
        let long = started(&before, &program("/bin/sleep", &["30"]));
        let closed = started(&before, &program("/bin/sleep", &["31"]));
        let done = started(&before, &program("/bin/echo", &["x"]));
        let failed = started(&before, &program("/bin/sh", &["-c", "exit 9"]));
        wait_for(&before, &long, RunState::Running);
        wait_for(&before, &closed, RunState::Running);
        for run in [&done, &failed] {
            let exit = before.root.join(&run.block).join("exit");
            (0..200).take_while(|_| number_in(&exit).is_none()).for_each(|_| std::thread::sleep(Duration::from_millis(50)));
        }
        drop(before);
        // The window closes while the app is closed.
        let after = data.terminal();
        hang_up(&after, &closed);
        let runs: Vec<Run> = serde_json::from_str(&serde_json::to_string(&[&long, &closed, &done, &failed]).unwrap()).unwrap();
        wait_for(&after, &runs[1], RunState::Closed);
        let states = after.look(&[&runs[0], &runs[2], &runs[3]]).unwrap();
        assert_eq!(states, [RunState::Running, RunState::Finished, RunState::Broken]);
        hang_up(&after, &long);
        wait_for(&after, &long, RunState::Closed);
        // The process number of a run that is gone can belong to another process.
        assert_eq!(is_alive(std::process::id().into(), "xtstack-run-0"), Ok(false));
    }

    #[test]
    fn a_name_that_is_not_ours_touches_no_file() {
        let data = Data::new("names");
        std::fs::create_dir_all(data.0.join("other")).unwrap();
        std::fs::write(data.0.join("other/exit"), "0").unwrap();
        assert_eq!(state(&data.terminal(), &run_in(Multiplexer::Terminal, "", "../other")), RunState::Closed);
        assert!(data.0.join("other/exit").exists());
        assert!(!raise("/etc/hosts") && !raise("not a tty"));
    }

    /// Opens three windows of the real terminal app, with programs that only wait or write a line.
    /// Run it by hand: `cargo test -p xtstack-platform real_windows -- --ignored`
    #[test]
    #[ignore = "opens three windows"]
    fn real_windows_run_side_by_side() {
        let data = Data::new("real");
        let terminal = Terminal::new(&data.0);
        let named = |label: &str, launch: Launch| Launch { label: label.into(), exits: false, ..launch };
        let runs = [
            started(&terminal, &named("xtstack-test-1", program("/bin/sleep", &["60"]))),
            started(&terminal, &named("xtstack-test-2", program("/bin/echo", &["XTStack test"]))),
            started(&terminal, &named("xtstack-test-3", program("/bin/sleep", &["61"]))),
        ];
        wait_for(&terminal, &runs[0], RunState::Running);
        wait_for(&terminal, &runs[1], RunState::Finished);
        wait_for(&terminal, &runs[2], RunState::Running);
        if cfg!(target_os = "macos") {
            assert_eq!(terminal.show(&runs[0]), Ok(()));
            // The time to look at the order of the windows from outside.
            std::thread::sleep(Duration::from_secs(4));
            assert!(terminal.show(&Run { block: "xtstack-run-0".into(), ..runs[0].clone() }).is_err());
        }
        for run in [&runs[0], &runs[2]] {
            hang_up(&terminal, run);
            wait_for(&terminal, run, RunState::Closed);
        }
    }
}
