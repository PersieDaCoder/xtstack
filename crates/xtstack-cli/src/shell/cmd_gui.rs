//! `xtstack gui`: moves the window of the running app. It never writes to Azure DevOps.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use clap::{Args, Subcommand, ValueEnum};
use xtstack_core::shell::gui_protocol::{Act, Ask, Page, Place, PrTab, Reply, View, WAIT_SECS};
use xtstack_platform::channel as line;
use xtstack_platform::channel::Address;

use crate::context::Context;
use crate::output::output_format::text_columns;

const START: Duration = Duration::from_secs(30);

#[derive(Args, Debug)]
pub struct GuiArgs {
    /// Bring the window to the front
    #[arg(long, global = true)]
    pub focus: bool,
    /// Start the app when it is not running
    #[arg(long, global = true)]
    pub launch: bool,
    /// Reply at once, before the data is on the screen
    #[arg(long, global = true)]
    pub no_wait: bool,
    /// Move the demo app, not the live app
    #[arg(long, global = true)]
    pub demo: bool,
    #[command(subcommand)]
    pub command: GuiCmd,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum ScreenArg {
    Home,
    Work,
    Sprint,
    Query,
    Prs,
    Board,
    Repos,
    Runs,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum TabArg {
    Mine,
    Active,
    Completed,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum PageArg {
    Overview,
    Files,
    Activity,
}

#[derive(Subcommand, Debug)]
pub enum OpenCmd {
    /// Open a work item by ID or URL
    Item { id: String },
    /// Open a pull request by ID or URL
    Pr { id: String },
}

#[derive(Subcommand, Debug)]
pub enum GuiCmd {
    /// Print what the window shows
    State,
    /// Show a screen
    Show {
        #[arg(value_enum)]
        screen: ScreenArg,
    },
    /// Show a tab of the pull request list
    Tab {
        #[arg(value_enum)]
        tab: TabArg,
    },
    /// Open a work item or a pull request
    Open {
        #[command(subcommand)]
        what: OpenCmd,
    },
    /// Select a row of the current list
    Select { id: u32 },
    /// Sort the current list by a column, for example changed, state or updated
    Sort {
        column: String,
        /// Largest or newest first
        #[arg(long)]
        desc: bool,
    },
    /// Filter Work or Pull requests, for example state=Active assignee="Mai Tran"
    Filter {
        /// facet=value. Repeat a facet for more values; an empty value clears it
        #[arg(required_unless_present = "clear")]
        pairs: Vec<String>,
        /// Clear every filter of the list
        #[arg(long, conflicts_with = "pairs")]
        clear: bool,
    },
    /// Type in the search box of the current list; "" clears it
    Search { text: String },
    /// Switch project: org/project, a project name, or all
    Project {
        #[arg(value_name = "PROJECT")]
        name: String,
    },
    /// Go back from an open item or pull request
    Back,
    /// Show a page of the open pull request
    Page {
        #[arg(value_enum)]
        page: PageArg,
    },
    /// Show a changed file of the open pull request
    File {
        path: String,
        #[arg(long)]
        line: Option<u32>,
    },
    /// Show a comment thread of the open pull request
    Thread { id: u32 },
}

fn act(command: GuiCmd) -> Result<Act, String> {
    Ok(match command {
        GuiCmd::State => Act::State,
        GuiCmd::Show { screen } => Act::Show(match screen {
            ScreenArg::Home => Place::Home,
            ScreenArg::Work => Place::Work,
            ScreenArg::Sprint => Place::Sprint,
            ScreenArg::Query => Place::Query,
            ScreenArg::Prs => Place::Prs,
            ScreenArg::Board => Place::Board,
            ScreenArg::Repos => Place::Repos,
            ScreenArg::Runs => Place::Runs,
        }),
        GuiCmd::Tab { tab } => Act::Tab(match tab {
            TabArg::Mine => PrTab::Mine,
            TabArg::Active => PrTab::Active,
            TabArg::Completed => PrTab::Completed,
        }),
        GuiCmd::Open { what: OpenCmd::Item { id } } => Act::OpenItem(id),
        GuiCmd::Open { what: OpenCmd::Pr { id } } => Act::OpenPr(id),
        GuiCmd::Select { id } => Act::Select(id),
        GuiCmd::Sort { column, desc } => Act::Sort { column, down: desc },
        GuiCmd::Filter { clear: true, .. } => Act::ClearFilters,
        GuiCmd::Filter { pairs, .. } => Act::Filter(
            pairs
                .iter()
                .map(|pair| {
                    pair.split_once('=')
                        .map(|(name, value)| (name.to_owned(), value.to_owned()))
                        .ok_or_else(|| format!("{pair} is not facet=value, for example state=Active"))
                })
                .collect::<Result<_, _>>()?,
        ),
        GuiCmd::Search { text } => Act::Search(text),
        GuiCmd::Project { name } => Act::Project(name),
        GuiCmd::Back => Act::Back,
        GuiCmd::Page { page } => Act::Page(match page {
            PageArg::Overview => Page::Overview,
            PageArg::Files => Page::Files,
            PageArg::Activity => Page::Activity,
        }),
        GuiCmd::File { path, line } => Act::File { path, line },
        GuiCmd::Thread { id } => Act::Thread(id),
    })
}

/// The app beside this command: in the same folder, or one folder up on Windows.
fn beside(folder: &Path) -> Option<PathBuf> {
    let names: &[&str] = if cfg!(windows) { &["xtstack-gui.exe", "../XTStack.exe"] } else { &["xtstack-gui"] };
    names.iter().map(|name| folder.join(name)).find(|path| path.is_file())
}

fn launch(demo: bool) -> Result<(), String> {
    let mode = if demo { "--demo" } else { "--live" };
    let own = std::env::current_exe().ok().and_then(|exe| exe.canonicalize().ok());
    let app = own.as_deref().and_then(Path::parent).and_then(beside);
    let mut command = if cfg!(target_os = "macos") {
        // An app in a bundle must start through the system, or macOS gives it no name and no icon.
        let bundle = app.as_ref().and_then(|app| app.ancestors().find(|p| p.extension().is_some_and(|e| e == "app")));
        match (&app, bundle) {
            (Some(app), None) => Command::new(app),
            (_, bundle) => {
                let mut open = Command::new("open");
                open.arg("-g");
                if demo {
                    open.arg("-n");
                }
                match bundle {
                    Some(bundle) => open.arg(bundle),
                    None => open.args(["-b", "dev.xtstack.app"]),
                };
                open.arg("--args");
                open
            }
        }
    } else {
        Command::new(app.unwrap_or_else(|| "xtstack-gui".into()))
    };
    command.arg(mode).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0000_0008);
    command.spawn().map(drop).map_err(|error| format!("XTStack did not start: {error}"))
}

fn start(at: &Address, demo: bool) -> Result<(), String> {
    if line::is_live(at) {
        return Ok(());
    }
    launch(demo)?;
    let end = Instant::now() + START;
    while !line::is_live(at) {
        if Instant::now() >= end {
            return Err("XTStack did not start in 30 seconds.".into());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Ok(())
}

fn summary(view: &View) -> String {
    let mut parts = vec![view.screen.clone(), view.project.clone().unwrap_or_else(|| "all projects".into())];
    parts.extend(view.tab.clone());
    if let Some(item) = &view.item {
        parts.push(format!("{} {} ({})", item.id, item.title, item.state));
    }
    if let Some(pr) = &view.pr {
        parts.push(format!("{} {} ({})", pr.id, pr.title, pr.page));
        parts.extend(pr.file.clone());
    }
    if matches!(view.screen.as_str(), "home" | "work" | "sprint" | "query" | "prs") {
        parts.push(format!("{} rows", view.count));
    }
    if let Some(sort) = &view.sort {
        parts.push(format!("sorted by {}{}", sort.column, if sort.desc { ", descending" } else { "" }));
    }
    parts.extend(view.filters.iter().map(|(name, values)| format!("{name}={}", values.join(", "))));
    if !view.search.is_empty() {
        parts.push(format!("search \u{201C}{}\u{201D}", view.search));
    }
    if view.loading {
        parts.push("still loading".into());
    }
    parts.join(" \u{00B7} ")
}

pub fn run(args: GuiArgs, ctx: &Context) -> Result<(), String> {
    let at = Address::new(&ctx.folders.data, args.demo);
    let state = matches!(args.command, GuiCmd::State);
    let ask = Ask { act: act(args.command)?, wait: !args.no_wait, focus: args.focus };
    if args.launch {
        start(&at, args.demo)?;
    }
    let text = serde_json::to_string(&ask).map_err(|e| e.to_string())?;
    // The app replies in time; the rest is for a window that hangs.
    let reply = line::call(&at, &text, Duration::from_secs(WAIT_SECS + 15)).map_err(|error| match error.kind() {
        ErrorKind::NotFound | ErrorKind::ConnectionRefused => {
            format!("XTStack is not running{}. Start it, or add --launch.", if args.demo { " with --demo" } else { "" })
        }
        _ => format!("XTStack did not reply: {error}"),
    })?;
    let view = match serde_json::from_str::<Reply>(&reply) {
        Ok(Reply::Ok(view)) => view,
        Ok(Reply::Error(error)) => return Err(error),
        Err(_) => return Err("The reply is not clear. Use the same version of xtstack and the app.".into()),
    };
    if ctx.format.json {
        return ctx.format.data(&view);
    }
    ctx.format.line(&summary(&view));
    if let Some(message) = &view.message {
        ctx.format.line_always(message);
    }
    if state && !view.rows.is_empty() {
        let rows: Vec<Vec<String>> = view
            .rows
            .iter()
            .map(|row| {
                let mark = if view.selected == Some(row.id) { ">" } else { "" };
                vec![mark.into(), row.id.to_string(), row.state.clone(), format!("{}{}", "  ".repeat(row.depth as usize), row.title)]
            })
            .collect();
        ctx.format.line_always(&text_columns(&rows, &["", "ID", "STATE", "TITLE"]));
    }
    Ok(())
}
