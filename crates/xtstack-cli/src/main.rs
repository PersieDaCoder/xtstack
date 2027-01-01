mod accounts {
    pub mod cmd_auth;
}

mod admin {
    pub mod cmd_admin;
    pub mod cmd_api;
}

mod home {
    pub mod cmd_home;
}

mod output {
    pub mod output_format;
    pub mod write_receipts;
}

mod pull_requests {
    pub mod cmd_prs;
    pub mod cmd_prs_edit;
    pub mod cmd_prs_list;
    pub mod cmd_prs_review;
    pub mod text_diff_lines;
}

mod query {
    pub mod cmd_queries;
}

mod shell {
    pub mod cmd_gui;
    pub mod cmd_meta;
}

mod sprint {
    pub mod cmd_sprint;
}

mod work_items {
    pub mod cmd_items;
    pub mod cmd_items_edit;
    pub mod cmd_items_list;
}

mod context;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

use crate::accounts::cmd_auth;
use crate::admin::{cmd_admin, cmd_api};
use crate::context::{Context, Options};
use crate::home::cmd_home;
use crate::output::output_format::error_json;
use crate::pull_requests::cmd_prs;
use crate::query::cmd_queries;
use crate::shell::{cmd_gui, cmd_meta};
use crate::sprint::cmd_sprint;
use crate::work_items::cmd_items;

#[derive(Parser, Debug)]
#[command(
    name = "xtstack",
    version,
    about = "Command line client for Azure DevOps, GitHub, GitLab and Jira",
    long_about = "XTStack CLI: work items, pull requests and sprints of Azure DevOps, GitHub, GitLab and Jira. Queries, admin commands and `api` work with Azure DevOps only."
)]
pub struct Cli {
    /// Azure DevOps organization, github:owner/repo, gitlab:host/group/repo, jira:host/KEY, or a web address
    #[arg(long, global = true, env = "XTSTACK_ORG")]
    pub org: Option<String>,
    /// Azure DevOps project name (defaults when only one is configured)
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
    pub(crate) fn options(&self) -> Options {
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
    /// Manage accounts and tokens
    Auth {
        #[command(subcommand)]
        command: cmd_auth::AuthCmd,
    },
    /// Work items
    Item {
        #[command(subcommand)]
        command: cmd_items::ItemCmd,
    },
    /// Saved and ad hoc queries (Azure DevOps)
    Query {
        #[command(subcommand)]
        command: cmd_queries::QueryCmd,
    },
    /// Sprints and sprint items
    Sprint {
        #[command(subcommand)]
        command: cmd_sprint::SprintCmd,
    },
    /// Boards
    Board {
        #[command(subcommand)]
        command: cmd_sprint::BoardCmd,
    },
    /// Backlogs (Azure DevOps)
    Backlog {
        #[command(subcommand)]
        command: cmd_sprint::BacklogCmd,
    },
    /// Work item metadata
    Meta {
        #[command(subcommand)]
        command: cmd_meta::MetaCmd,
    },
    /// Pull requests
    Pr {
        #[command(subcommand)]
        command: cmd_prs::PrCmd,
    },
    /// Move the window of the running app
    Gui(cmd_gui::GuiArgs),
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
        command: cmd_home::ConfigCmd,
    },
    /// Projects
    Project {
        #[command(subcommand)]
        command: cmd_admin::ProjectCmd,
    },
    /// Teams
    Team {
        #[command(subcommand)]
        command: cmd_admin::TeamCmd,
    },
    /// Users
    User {
        #[command(subcommand)]
        command: cmd_admin::UserCmd,
    },
    /// Permissions and security namespaces
    Permission {
        #[command(subcommand)]
        command: cmd_admin::PermissionCmd,
    },
    /// Git repositories and policies
    Repo {
        #[command(subcommand)]
        command: cmd_admin::RepoCmd,
    },
    /// Build pipelines and builds
    Pipeline {
        #[command(subcommand)]
        command: cmd_admin::PipelineCmd,
    },
    /// Release pipelines and deployments
    Release {
        #[command(subcommand)]
        command: cmd_admin::ReleaseCmd,
    },
    /// Test plans and runs
    Test {
        #[command(subcommand)]
        command: cmd_admin::TestCmd,
    },
    /// Wikis
    Wiki {
        #[command(subcommand)]
        command: cmd_admin::WikiCmd,
    },
    /// Service hooks
    Hook {
        #[command(subcommand)]
        command: cmd_admin::HookCmd,
    },
    /// Search work items
    Search {
        #[command(subcommand)]
        command: cmd_admin::SearchCmd,
    },
    /// Call any Azure DevOps REST endpoint
    Api(cmd_api::ApiCmd),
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
        Command::Auth { command } => cmd_auth::run(command, ctx),
        Command::Item { command } => cmd_items::run(command, ctx),
        Command::Query { command } => cmd_queries::run(command, ctx),
        Command::Sprint { command } => cmd_sprint::run_sprint(command, ctx),
        Command::Board { command } => cmd_sprint::run_board(command, ctx),
        Command::Backlog { command } => cmd_sprint::run_backlog(command, ctx),
        Command::Meta { command } => cmd_meta::run(command, ctx),
        Command::Pr { command } => cmd_prs::run(command, ctx),
        Command::Gui(args) => cmd_gui::run(args, ctx),
        Command::Home { deep } => cmd_home::run_home(deep, ctx),
        Command::Log { count } => cmd_home::run_log(count, ctx),
        Command::Paths => cmd_home::run_paths(ctx),
        Command::Config { command } => cmd_home::run_config(command, ctx),
        Command::Project { command } => cmd_admin::run_project(command, ctx),
        Command::Team { command } => cmd_admin::run_team(command, ctx),
        Command::User { command } => cmd_admin::run_user(command, ctx),
        Command::Permission { command } => cmd_admin::run_permission(command, ctx),
        Command::Repo { command } => cmd_admin::run_repo(command, ctx),
        Command::Pipeline { command } => cmd_admin::run_pipeline(command, ctx),
        Command::Release { command } => cmd_admin::run_release(command, ctx),
        Command::Test { command } => cmd_admin::run_test(command, ctx),
        Command::Wiki { command } => cmd_admin::run_wiki(command, ctx),
        Command::Hook { command } => cmd_admin::run_hook(command, ctx),
        Command::Search { command } => cmd_admin::run_search(command, ctx),
        Command::Api(command) => cmd_api::run_api(command, ctx),
        Command::Completions { shell } => {
            use clap::CommandFactory;
            let mut command = Cli::command();
            clap_complete::generate(shell, &mut command, "xtstack", &mut std::io::stdout());
            Ok(())
        }
    }
}
