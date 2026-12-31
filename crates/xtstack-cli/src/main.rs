mod admin;
mod auth;
mod context;
mod diff;
mod gui;
mod home;
mod items;
mod meta;
mod output;
mod prs;
mod queries;
mod sprint;
mod util;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

use context::{Context, Options};
use output::error_json;

#[derive(Parser, Debug)]
#[command(name = "xtstack", version, about = "Azure DevOps command line client", long_about = "XTStack CLI: work items, pull requests, sprints, queries, admin and any Azure DevOps REST endpoint.")]
pub struct Cli {
    /// Azure DevOps organization name or URL
    #[arg(long, global = true, env = "XTSTACK_ORG")]
    pub org: Option<String>,
    /// Project name (defaults when only one is configured)
    #[arg(long, global = true, env = "XTSTACK_PROJECT")]
    pub project: Option<String>,
    /// Account sign-in name (defaults to the configured route)
    #[arg(long, global = true, env = "XTSTACK_ACCOUNT")]
    pub account: Option<String>,
    /// Team name
    #[arg(long, global = true, env = "XTSTACK_TEAM")]
    pub team: Option<String>,
    /// Config folder override
    #[arg(long, global = true)]
    pub config_dir: Option<PathBuf>,
    /// Data folder override
    #[arg(long, global = true)]
    pub data_dir: Option<PathBuf>,
    /// Machine-readable JSON output
    #[arg(long, global = true)]
    pub json: bool,
    /// Suppress human success messages
    #[arg(long, global = true)]
    pub quiet: bool,
    /// Confirm writes without an interactive prompt
    #[arg(long, global = true)]
    pub yes: bool,
    /// Preview writes without sending them
    #[arg(long, global = true)]
    pub dry_run: bool,
    #[command(subcommand)]
    pub command: Command,
}

impl Cli {
    fn options(&self) -> Options {
        Options {
            org: self.org.clone(),
            project: self.project.clone(),
            account: self.account.clone(),
            team: self.team.clone(),
            config_dir: self.config_dir.clone(),
            data_dir: self.data_dir.clone(),
            json: self.json,
            quiet: self.quiet,
            yes: self.yes,
            dry_run: self.dry_run,
        }
    }
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Manage accounts and PATs
    Auth {
        #[command(subcommand)]
        command: auth::AuthCmd,
    },
    /// Work items
    Item {
        #[command(subcommand)]
        command: items::ItemCmd,
    },
    /// Saved and ad hoc queries
    Query {
        #[command(subcommand)]
        command: queries::QueryCmd,
    },
    /// Sprints and sprint items
    Sprint {
        #[command(subcommand)]
        command: sprint::SprintCmd,
    },
    /// Boards
    Board {
        #[command(subcommand)]
        command: sprint::BoardCmd,
    },
    /// Backlogs
    Backlog {
        #[command(subcommand)]
        command: sprint::BacklogCmd,
    },
    /// Work item metadata
    Meta {
        #[command(subcommand)]
        command: meta::MetaCmd,
    },
    /// Pull requests
    Pr {
        #[command(subcommand)]
        command: prs::PrCmd,
    },
    /// Move the window of the running app
    Gui(gui::GuiArgs),
    /// Home summary
    Home {
        /// Read every project and pull request instead of the short list
        #[arg(long)]
        deep: bool,
    },
    /// Local audit log
    Log {
        /// Show this many newest log entries
        #[arg(long, default_value_t = 20)]
        count: usize,
    },
    /// Show local folders
    Paths,
    /// Local settings
    Config {
        #[command(subcommand)]
        command: home::ConfigCmd,
    },
    /// Projects
    Project {
        #[command(subcommand)]
        command: admin::ProjectCmd,
    },
    /// Teams
    Team {
        #[command(subcommand)]
        command: admin::TeamCmd,
    },
    /// Users
    User {
        #[command(subcommand)]
        command: admin::UserCmd,
    },
    /// Permissions and security namespaces
    Permission {
        #[command(subcommand)]
        command: admin::PermissionCmd,
    },
    /// Git repositories and policies
    Repo {
        #[command(subcommand)]
        command: admin::RepoCmd,
    },
    /// Build pipelines and builds
    Pipeline {
        #[command(subcommand)]
        command: admin::PipelineCmd,
    },
    /// Release pipelines and deployments
    Release {
        #[command(subcommand)]
        command: admin::ReleaseCmd,
    },
    /// Test plans and runs
    Test {
        #[command(subcommand)]
        command: admin::TestCmd,
    },
    /// Wikis
    Wiki {
        #[command(subcommand)]
        command: admin::WikiCmd,
    },
    /// Service hooks
    Hook {
        #[command(subcommand)]
        command: admin::HookCmd,
    },
    /// Search work items
    Search {
        #[command(subcommand)]
        command: admin::SearchCmd,
    },
    /// Call any Azure DevOps REST endpoint
    Api(admin::ApiCmd),
    /// Generate shell completions
    Completions {
        /// Shell to generate completions for
        #[arg(value_enum)]
        shell: clap_complete::Shell,
    },
}

/// The derived clap builder for the whole command tree needs more stack in a
/// debug build than the 1 MB main thread gets on Windows. Run the CLI on a
/// thread with room to spare.
const STACK_SIZE: usize = 16 * 1024 * 1024;

fn main() -> ExitCode {
    std::thread::Builder::new()
        .name("xtstack".into())
        .stack_size(STACK_SIZE)
        .spawn(run_cli)
        .expect("start the xtstack thread")
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

fn run_cli() -> ExitCode {
    let cli = Cli::parse();
    let options = cli.options();
    let json = cli.json;
    let ctx = match Context::new(options) {
        Ok(ctx) => ctx,
        Err(error) => return fail(json, &error),
    };
    let result = run(cli.command, &ctx);
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => fail(json, &error),
    }
}

fn fail(json: bool, error: &str) -> ExitCode {
    if json {
        error_json(error, "error");
    } else {
        eprintln!("xtstack: {error}");
    }
    ExitCode::from(1)
}

fn run(command: Command, ctx: &Context) -> Result<(), String> {
    match command {
        Command::Auth { command } => auth::run(command, ctx),
        Command::Item { command } => items::run(command, ctx),
        Command::Query { command } => queries::run(command, ctx),
        Command::Sprint { command } => sprint::run_sprint(command, ctx),
        Command::Board { command } => sprint::run_board(command, ctx),
        Command::Backlog { command } => sprint::run_backlog(command, ctx),
        Command::Meta { command } => meta::run(command, ctx),
        Command::Pr { command } => prs::run(command, ctx),
        Command::Gui(args) => gui::run(args, ctx),
        Command::Home { deep } => home::run_home(deep, ctx),
        Command::Log { count } => home::run_log(count, ctx),
        Command::Paths => home::run_paths(ctx),
        Command::Config { command } => home::run_config(command, ctx),
        Command::Project { command } => admin::run_project(command, ctx),
        Command::Team { command } => admin::run_team(command, ctx),
        Command::User { command } => admin::run_user(command, ctx),
        Command::Permission { command } => admin::run_permission(command, ctx),
        Command::Repo { command } => admin::run_repo(command, ctx),
        Command::Pipeline { command } => admin::run_pipeline(command, ctx),
        Command::Release { command } => admin::run_release(command, ctx),
        Command::Test { command } => admin::run_test(command, ctx),
        Command::Wiki { command } => admin::run_wiki(command, ctx),
        Command::Hook { command } => admin::run_hook(command, ctx),
        Command::Search { command } => admin::run_search(command, ctx),
        Command::Api(command) => admin::run_api(command, ctx),
        Command::Completions { shell } => {
            use clap::CommandFactory;
            let mut command = Cli::command();
            clap_complete::generate(shell, &mut command, "xtstack", &mut std::io::stdout());
            Ok(())
        }
    }
}
