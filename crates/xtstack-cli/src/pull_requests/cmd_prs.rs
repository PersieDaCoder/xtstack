use std::path::PathBuf;

use clap::Subcommand;
use xtstack_core::data::read_dispatch::{Data, Read};
use xtstack_core::data::write_edits::Finish;
use xtstack_core::model::{Person, PrKey, PrOverview, Project};

use crate::context::{Context, named};
use crate::output::output_format::text_columns;
use crate::pull_requests::cmd_prs_edit::{complete, create, edit, finish, link_items, reviewer_add, reviewer_remove};
use crate::pull_requests::cmd_prs_list::{PrListArgs, PrListFilters, list};
use crate::pull_requests::cmd_prs_review::{comment, diff, resolve_thread, vote_cmd};
use crate::work_items::cmd_items_edit::resolve_person;

#[derive(Subcommand, Debug)]
pub enum PrCmd {
    /// List pull requests (active by default) with searchable filters
    #[command(long_about = "List pull requests. By default only active pull requests are listed.\
\n\nFilters combine with AND; repeated values of the same filter combine with OR.\
\nStatus names: active, draft, auto-complete, merge-conflicts, completed, abandoned, all.\
\n\nExamples:\n  xtstack pr list --repo TMRW-Graph --contributor \"Veronica\" --status merge-conflicts --json\n  xtstack pr list --mine --status draft\n  xtstack pr list --creator \"Sam\" --status completed --top 20\n  xtstack pr list --status all --search rebase --json")]
    List {
        /// Only pull requests opened by one of your accounts
        #[arg(long)]
        mine: bool,
        /// Only pull requests where your review is required
        #[arg(long)]
        to_review: bool,
        /// Only pull requests in a repository whose name contains this text (repeatable)
        #[arg(long = "repo", visible_alias = "repository", value_name = "REPO")]
        repo: Vec<String>,
        /// Only pull requests whose creator name/email contains this text (repeatable)
        #[arg(long, value_name = "TEXT")]
        creator: Vec<String>,
        /// Only pull requests whose main contributor name contains this text (repeatable)
        #[arg(long, visible_alias = "main-contributor", value_name = "TEXT")]
        contributor: Vec<String>,
        /// Only pull requests with a reviewer whose name/email contains this text (repeatable)
        #[arg(long, value_name = "TEXT")]
        reviewer: Vec<String>,
        /// Statuses to include: active, draft, auto-complete, merge-conflicts, completed, abandoned, all (repeatable or comma-separated; OR within statuses)
        #[arg(long, value_delimiter = ',', value_name = "STATUS")]
        status: Vec<String>,
        /// Include every status (active, completed and abandoned)
        #[arg(long, conflicts_with = "status")]
        all: bool,
        /// Search title, ID, repository, creator, main contributor, branches, org or project
        #[arg(long, value_name = "TEXT")]
        search: Option<String>,
        /// Show at most this many pull requests after filtering
        #[arg(long)]
        top: Option<usize>,
    },
    /// Show a pull request overview
    Show { id: String },
    /// Show changed files and threads
    Diff {
        id: String,
        /// Iteration to compare from (default 0: all changes in the pull request)
        #[arg(long)]
        from: Option<u32>,
        /// Iteration to compare to (default: the latest iteration)
        #[arg(long)]
        to: Option<u32>,
        /// Only show this file path
        #[arg(long)]
        file: Option<String>,
    },
    /// List review threads
    Threads { id: String },
    /// Comment on a pull request, file, line, or reply to a thread
    Comment {
        id: String,
        /// Comment text
        #[arg(long)]
        text: Option<String>,
        /// Read the comment text from a file
        #[arg(long)]
        text_file: Option<PathBuf>,
        /// Reply to this review thread ID
        #[arg(long)]
        reply: Option<u32>,
        /// Comment on this file path
        #[arg(long)]
        file: Option<String>,
        /// Comment on this line of the file
        #[arg(long)]
        line: Option<u32>,
        /// Line side for a file comment: new or old
        #[arg(long, default_value = "new")]
        side: String,
    },
    /// Vote on a pull request
    Vote {
        id: String,
        /// approve, approve-with-suggestions, no-vote, waiting, reject
        #[arg(long)]
        vote: String,
    },
    /// Set a review thread status
    Resolve {
        id: String,
        /// Review thread ID
        #[arg(long)]
        thread: u32,
        /// active, fixed, wontfix, closed, bydesign, pending
        #[arg(long, default_value = "fixed")]
        status: String,
    },
    /// Create a pull request
    Create {
        /// Repository name (default: from the `origin` remote, which also gives --org and --project)
        #[arg(long)]
        repo: Option<String>,
        /// Source branch name (default: the current git branch, linking the work item ID it starts with)
        #[arg(long)]
        source: Option<String>,
        /// Target branch name
        #[arg(long)]
        target: String,
        /// Pull request title (default: the last commit subject of the source branch)
        #[arg(long)]
        title: Option<String>,
        /// Pull request description
        #[arg(long)]
        description: Option<String>,
        /// Read the description from a file
        #[arg(long)]
        description_file: Option<PathBuf>,
        /// Create the pull request as a draft
        #[arg(long)]
        draft: bool,
        /// Reviewer email address or name (repeatable)
        #[arg(long)]
        reviewer: Vec<String>,
        /// Required reviewer email address or name (repeatable)
        #[arg(long)]
        required_reviewer: Vec<String>,
        /// Work item ID to link (repeatable)
        #[arg(long = "work-item")]
        work_item: Vec<u32>,
    },
    /// Edit a pull request title, description, target branch, or draft state
    Edit {
        id: String,
        /// New pull request title
        #[arg(long)]
        title: Option<String>,
        /// New pull request description
        #[arg(long)]
        description: Option<String>,
        /// Read the new description from a file
        #[arg(long)]
        description_file: Option<PathBuf>,
        /// New target branch name
        #[arg(long)]
        target: Option<String>,
        /// Mark the pull request as a draft
        #[arg(long)]
        draft: bool,
        /// Publish the draft pull request
        #[arg(long)]
        publish: bool,
    },
    /// Complete a pull request
    Complete {
        id: String,
        /// Merge strategy: squash, merge, rebase, or rebase-merge
        #[arg(long, default_value = "squash")]
        strategy: String,
        /// Delete the source branch after merging
        #[arg(long)]
        delete_source: bool,
        /// Close linked work items after merging
        #[arg(long)]
        close_items: bool,
        /// Custom merge commit message
        #[arg(long)]
        message: Option<String>,
        /// Set auto-complete instead of completing now
        #[arg(long)]
        auto: bool,
    },
    /// Abandon a pull request
    Abandon { id: String },
    /// Reactivate an abandoned pull request
    Reactivate { id: String },
    /// Add a reviewer
    ReviewerAdd {
        id: String,
        /// Reviewer email address or name
        #[arg(long)]
        person: String,
        /// Mark the reviewer as required
        #[arg(long)]
        required: bool,
    },
    /// Remove a reviewer
    ReviewerRemove {
        id: String,
        /// Reviewer email address or name
        #[arg(long)]
        person: String,
    },
    /// Link or unlink work items
    Link {
        id: String,
        /// Work item ID to link (repeatable)
        #[arg(long)]
        add: Vec<u32>,
        /// Work item ID to unlink (repeatable)
        #[arg(long)]
        remove: Vec<u32>,
    },
    /// Show checks and policies
    Checks { id: String },
    /// Show builds for a pull request
    Builds { id: String },
    /// List repositories
    Repos,
    /// List branches of a repository
    Branches {
        /// Repository name
        #[arg(long)]
        repo: String,
        /// Only branches whose name contains this text
        #[arg(long, default_value = "")]
        wanted: String,
    },
}

pub(crate) fn resolve_pr(ctx: &Context, typed: &str) -> Result<PrKey, String> {
    let link = ctx.link_of(typed, true).ok_or_else(|| format!("{typed} is not a pull request ID or URL"))?;
    let Data::Any(matches) = ctx.read(&Read::Any(link))? else { return Err("unexpected search reply".into()) };
    let mut prs = matches.prs;
    if let Some(org) = &ctx.options.org {
        let org = crate::context::normalise_org(org).unwrap_or_else(|_| org.clone());
        prs.retain(|p| p.org.eq_ignore_ascii_case(&org));
    }
    if let Some(project) = &ctx.options.project {
        prs.retain(|p| p.project.eq_ignore_ascii_case(project));
    }
    if let Some(account) = &ctx.options.account {
        prs.retain(|p| p.account.eq_ignore_ascii_case(account));
    }
    if prs.is_empty() {
        let detail = if matches.notes.is_empty() {
            "it was not found, or the PR is hidden from your accounts".into()
        } else {
            matches.notes.join("; ")
        };
        return Err(format!("pull request {typed}: {detail}"));
    }
    if prs.len() > 1 {
        let places: Vec<String> = prs.iter().map(|p| format!("{} in {}/{}", p.id, named(&p.org, &p.project), p.repo)).collect();
        return Err(format!("{typed} matches several pull requests ({}); pass --org, --project or --account", places.join(", ")));
    }
    Ok(prs.remove(0).key())
}

pub(crate) fn overview(ctx: &Context, key: &PrKey) -> Result<PrOverview, String> {
    match ctx.read(&Read::Overview(key.clone()))? {
        Data::Overview(overview) => Ok(*overview),
        _ => Err("unexpected pull request reply".into()),
    }
}

fn print_overview(overview: &PrOverview, ctx: &Context) {
    if ctx.format.json {
        let _ = ctx.format.data(overview);
        return;
    }
    let pr = &overview.pr;
    ctx.format.line(&format!("PR {} [{}] {} {}", pr.id, if pr.draft { "draft" } else { "active" }, pr.title, overview.url));
    ctx.format.line(&format!("  {} repo {}: {} -> {}", named(&pr.org, &pr.project), pr.repo, pr.source_branch, pr.target_branch));
    ctx.format.line(&format!("  status {:?}, merge {}, reader {}", overview.status, overview.merge, overview.reader));
    if !pr.main_contributor.is_empty() {
        let count = if pr.main_contributor_commits > 0 {
            format!(" ({} {})", pr.main_contributor_commits, if pr.main_contributor_commits == 1 { "commit" } else { "commits" })
        } else {
            String::new()
        };
        ctx.format.line(&format!("  main contributor: {}{count}", pr.main_contributor));
    }
    if let Some(by) = &overview.auto_complete {
        let name = if !by.name.is_empty() {
            by.name.clone()
        } else if !by.unique.is_empty() {
            by.unique.clone()
        } else {
            by.id.clone()
        };
        let extra = if !by.unique.is_empty() && by.unique != name { format!(" ({})", by.unique) } else { String::new() };
        ctx.format.line(&format!("  auto-complete: set by {name}{extra}"));
    }
    if let Some(vote) = pr.my_vote {
        ctx.format.line(&format!("  my vote: {vote:?}"));
    }
    for reviewer in &overview.reviewers {
        ctx.format.line(&format!(
            "  reviewer: {} vote {:?}{}{}",
            reviewer.person.name,
            reviewer.vote,
            if reviewer.required { " required" } else { "" },
            if reviewer.declined { " declined" } else { "" }
        ));
    }
    for check in &overview.checks {
        ctx.format.line(&format!(
            "  check: {} {:?}{}{}",
            check.name,
            check.state,
            if check.blocking { " blocking" } else { "" },
            if check.passes() { "" } else { " failing" }
        ));
    }
    if !overview.threads.is_empty() {
        ctx.format.line("threads:");
        for thread in &overview.threads {
            let place = thread.path.clone().unwrap_or_else(|| "whole pull request".into());
            let line = thread.first.map(|n| format!(":{n}")).unwrap_or_default();
            ctx.format.line(&format!("  [{}] {}{} {:?}", thread.id, place, line, thread.status));
            for comment in &thread.comments {
                ctx.format.line(&format!("    {}: {}", comment.author.name, comment.body));
            }
        }
    }
    for note in &overview.notes {
        ctx.format.line(&format!("note: {note}"));
    }
}

pub(crate) fn resolve_reviewer(ctx: &Context, place: &Project, wanted: &str) -> Result<Person, String> {
    let person = resolve_person(ctx, place, wanted)?.ok_or_else(|| format!("reviewer {wanted} not found"))?;
    if person.id.is_empty() {
        return Err(format!("{wanted} has no identity ID in this project; use `xtstack meta people` to find the exact account"));
    }
    Ok(person)
}

pub fn run(command: PrCmd, ctx: &Context) -> Result<(), String> {
    match command {
        PrCmd::List { mine, to_review, repo, creator, contributor, reviewer, status, all, search, top } => {
            let filters = PrListFilters::new(PrListArgs { mine, to_review, repo, creator, contributor, reviewer, status, all, search })?;
            list(filters, top, ctx)
        }
        PrCmd::Show { id } => {
            let key = resolve_pr(ctx, &id)?;
            let view = overview(ctx, &key)?;
            print_overview(&view, ctx);
            Ok(())
        }
        PrCmd::Diff { id, from, to, file } => diff(id, from, to, file, ctx),
        PrCmd::Threads { id } => {
            let key = resolve_pr(ctx, &id)?;
            let view = overview(ctx, &key)?;
            if ctx.format.json {
                ctx.format.data(&view.threads)?;
            } else {
                for thread in &view.threads {
                    ctx.format.line(&format!(
                        "[{}] {} {:?}",
                        thread.id,
                        thread.path.clone().unwrap_or_else(|| "whole pull request".into()),
                        thread.status
                    ));
                    for comment in &thread.comments {
                        ctx.format.line(&format!("  {}: {}", comment.author.name, comment.body));
                    }
                }
            }
            Ok(())
        }
        PrCmd::Comment { id, text, text_file, reply, file, line, side } => comment(id, text, text_file, reply, file, line, side, ctx),
        PrCmd::Vote { id, vote } => vote_cmd(id, vote, ctx),
        PrCmd::Resolve { id, thread, status } => resolve_thread(id, thread, status, ctx),
        PrCmd::Create { repo, source, target, title, description, description_file, draft, reviewer, required_reviewer, work_item } => {
            create(repo, source, target, title, description, description_file, draft, reviewer, required_reviewer, work_item, ctx)
        }
        PrCmd::Edit { id, title, description, description_file, target, draft, publish } => {
            edit(id, title, description, description_file, target, draft, publish, ctx)
        }
        PrCmd::Complete { id, strategy: merge, delete_source, close_items, message, auto } => {
            complete(id, merge, delete_source, close_items, message, auto, ctx)
        }
        PrCmd::Abandon { id } => finish(id, Finish::Abandon, ctx),
        PrCmd::Reactivate { id } => finish(id, Finish::Reactivate, ctx),
        PrCmd::ReviewerAdd { id, person, required } => reviewer_add(id, person, required, ctx),
        PrCmd::ReviewerRemove { id, person } => reviewer_remove(id, person, ctx),
        PrCmd::Link { id, add, remove } => link_items(id, add, remove, ctx),
        PrCmd::Checks { id } => {
            let key = resolve_pr(ctx, &id)?;
            let view = overview(ctx, &key)?;
            if ctx.format.json {
                ctx.format.data(&view.checks)?;
            } else {
                for check in &view.checks {
                    ctx.format.line(&format!("{} [{:?}]{}", check.name, check.state, if check.blocking { " blocking" } else { "" }));
                }
            }
            Ok(())
        }
        PrCmd::Builds { id } => {
            let key = resolve_pr(ctx, &id)?;
            let Data::Builds(builds) = ctx.read(&Read::Builds(key))? else { return Err("unexpected build reply".into()) };
            if ctx.format.json {
                ctx.format.data(&builds)?;
            } else {
                let rows: Vec<Vec<String>> = builds
                    .iter()
                    .map(|b| vec![b.id.to_string(), b.name.clone(), b.number.clone(), b.status.clone(), b.result.clone(), b.url.clone()])
                    .collect();
                ctx.format.line_always(&text_columns(&rows, &["ID", "NAME", "NUMBER", "STATUS", "RESULT", "URL"]));
            }
            Ok(())
        }
        PrCmd::Repos => {
            let place = ctx.place(true)?;
            let Data::Repos(repos) = ctx.read(&Read::Repos(place))? else { return Err("unexpected repository reply".into()) };
            if ctx.format.json {
                ctx.format.data(&repos)?;
            } else {
                let rows: Vec<Vec<String>> = repos.iter().map(|r| vec![r.id.clone(), r.name.clone(), r.default_branch.clone()]).collect();
                ctx.format.line_always(&text_columns(&rows, &["ID", "NAME", "DEFAULT BRANCH"]));
            }
            Ok(())
        }
        PrCmd::Branches { repo, wanted } => {
            let place = ctx.place(true)?;
            let Data::Branches(branches) = ctx.read(&Read::Branches { place, repo, wanted })? else {
                return Err("unexpected branch reply".into());
            };
            if ctx.format.json {
                ctx.format.data(&branches)?;
            } else {
                let rows: Vec<Vec<String>> = branches.iter().map(|b| vec![b.name.clone(), b.commit.clone()]).collect();
                ctx.format.line_always(&text_columns(&rows, &["BRANCH", "COMMIT"]));
            }
            Ok(())
        }
    }
}
