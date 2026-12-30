use std::path::PathBuf;

use clap::Subcommand;
use serde_json::json;
use xtstack_core::live::{
    HomeAsk, load_any_with, load_branches_with, load_builds_with, load_compare_with, load_home_with,
    load_overview_with, load_repos_with, parse_link, parse_remote, branch_item,
};
use xtstack_core::home::PrWatch;
use xtstack_core::model::{MergeStrategy, Person, PrKey, PrOverview, PrStatus, Project, Side, ThreadStatus, Vote};
use xtstack_core::store::Shelf;
use xtstack_core::write::{
    Finish, MergeOptions, NewPr, Note, NoteTarget, PrEdit, Review, Spot, Swap, Write,
};

use crate::context::{Context, normalise_org};
use crate::items::resolve_person;
use crate::output::text_columns;
use crate::util::{write_error, write_ok};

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

fn resolve_pr(ctx: &Context, typed: &str) -> Result<PrKey, String> {
    let link = parse_link(typed).ok_or_else(|| format!("{typed} is not a pull request ID or Azure DevOps URL"))?;
    let found = ctx.found()?;
    let matches = load_any_with(ctx.transport(), found, &link);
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
        let detail = if matches.notes.is_empty() { "it was not found, or the PR is hidden from your accounts".into() } else { matches.notes.join("; ") };
        return Err(format!("pull request {typed}: {detail}"));
    }
    if prs.len() > 1 {
        let places: Vec<String> = prs.iter().map(|p| format!("{} in {}/{}/{}", p.id, p.org, p.project, p.repo)).collect();
        return Err(format!("{typed} matches several pull requests ({}); pass --org, --project or --account", places.join(", ")));
    }
    Ok(prs.remove(0).key())
}

fn overview(ctx: &Context, key: &PrKey) -> Result<PrOverview, String> {
    let found = ctx.found()?;
    load_overview_with(ctx.transport(), found, key)
}

fn print_overview(overview: &PrOverview, ctx: &Context) {
    if ctx.format.json {
        let _ = ctx.format.data(overview);
        return;
    }
    let pr = &overview.pr;
    ctx.format.line(&format!("PR {} [{}] {} {}", pr.id, if pr.draft { "draft" } else { "active" }, pr.title, overview.url));
    ctx.format.line(&format!("  {}/{} repo {}: {} -> {}", pr.org, pr.project, pr.repo, pr.source_branch, pr.target_branch));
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
        let name = if !by.name.is_empty() { by.name.clone() } else if !by.unique.is_empty() { by.unique.clone() } else { by.id.clone() };
        let extra = if !by.unique.is_empty() && by.unique != name { format!(" ({})", by.unique) } else { String::new() };
        ctx.format.line(&format!("  auto-complete: set by {name}{extra}"));
    }
    if let Some(vote) = pr.my_vote {
        ctx.format.line(&format!("  my vote: {vote:?}"));
    }
    for reviewer in &overview.reviewers {
        ctx.format.line(&format!("  reviewer: {} vote {:?}{}{}", reviewer.person.name, reviewer.vote, if reviewer.required { " required" } else { "" }, if reviewer.declined { " declined" } else { "" }));
    }
    for check in &overview.checks {
        ctx.format.line(&format!("  check: {} {:?}{}{}", check.name, check.state, if check.blocking { " blocking" } else { "" }, if check.passes() { "" } else { " failing" }));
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

fn resolve_reviewer(ctx: &Context, place: &Project, wanted: &str) -> Result<Person, String> {
    let person = resolve_person(ctx, place, wanted)?.ok_or_else(|| format!("reviewer {wanted} not found"))?;
    if person.id.is_empty() {
        return Err(format!("{wanted} has no identity ID in this project; use `xtstack meta people` to find the exact account"));
    }
    Ok(person)
}

fn vote_of(text: &str) -> Result<Vote, String> {
    match text.trim().to_ascii_lowercase().replace('_', "-").as_str() {
        "approve" | "approved" => Ok(Vote::Approved),
        "approve-with-suggestions" | "suggestions" | "approvedwithsuggestions" => Ok(Vote::ApprovedWithSuggestions),
        "no-vote" | "novote" | "reset" => Ok(Vote::NoVote),
        "waiting" | "waiting-for-author" => Ok(Vote::Waiting),
        "reject" | "rejected" => Ok(Vote::Rejected),
        other => Err(format!("unknown vote {other}")),
    }
}

fn thread_status(text: &str) -> Result<ThreadStatus, String> {
    match text.trim().to_ascii_lowercase().replace(['_', '-'], "").as_str() {
        "active" => Ok(ThreadStatus::Active),
        "fixed" => Ok(ThreadStatus::Fixed),
        "wontfix" => Ok(ThreadStatus::WontFix),
        "closed" => Ok(ThreadStatus::Closed),
        "bydesign" => Ok(ThreadStatus::ByDesign),
        "pending" => Ok(ThreadStatus::Pending),
        other => Err(format!("unknown thread status {other}")),
    }
}

fn strategy(text: &str) -> Result<MergeStrategy, String> {
    match text.trim().to_ascii_lowercase().replace(['_', '-'], "").as_str() {
        "nofastforward" | "merge" => Ok(MergeStrategy::NoFastForward),
        "squash" => Ok(MergeStrategy::Squash),
        "rebase" => Ok(MergeStrategy::Rebase),
        "rebasemerge" => Ok(MergeStrategy::RebaseMerge),
        other => Err(format!("unknown merge strategy {other}")),
    }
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
                    ctx.format.line(&format!("[{}] {} {:?}", thread.id, thread.path.clone().unwrap_or_else(|| "whole pull request".into()), thread.status));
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
        PrCmd::Edit { id, title, description, description_file, target, draft, publish } => edit(id, title, description, description_file, target, draft, publish, ctx),
        PrCmd::Complete { id, strategy: merge, delete_source, close_items, message, auto } => complete(id, merge, delete_source, close_items, message, auto, ctx),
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
            let found = ctx.found()?;
            let builds = load_builds_with(ctx.transport(), found, &key)?;
            if ctx.format.json {
                ctx.format.data(&builds)?;
            } else {
                let rows: Vec<Vec<String>> = builds.iter().map(|b| vec![b.id.to_string(), b.name.clone(), b.number.clone(), b.status.clone(), b.result.clone(), b.url.clone()]).collect();
                ctx.format.line_always(&text_columns(&rows, &["ID", "NAME", "NUMBER", "STATUS", "RESULT", "URL"]));
            }
            Ok(())
        }
        PrCmd::Repos => {
            let place = ctx.place(true)?;
            let found = ctx.found()?;
            let repos = load_repos_with(ctx.transport(), found, &place)?;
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
            let found = ctx.found()?;
            let branches = load_branches_with(ctx.transport(), found, &place, &repo, &wanted)?;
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PrStatusFilter {
    Active,
    Draft,
    AutoComplete,
    Conflicts,
    Completed,
    Abandoned,
    Any,
}

fn parse_pr_status(raw: &str) -> Result<PrStatusFilter, String> {
    let key = raw.trim().to_lowercase().replace(['_', ' '], "-");
    match key.as_str() {
        "active" | "open" => Ok(PrStatusFilter::Active),
        "draft" | "drafts" | "wip" => Ok(PrStatusFilter::Draft),
        "auto-complete" | "autocomplete" | "auto" => Ok(PrStatusFilter::AutoComplete),
        "merge-conflicts" | "merge-conflict" | "conflicts" | "conflict" => Ok(PrStatusFilter::Conflicts),
        "completed" | "complete" | "merged" => Ok(PrStatusFilter::Completed),
        "abandoned" | "abandon" => Ok(PrStatusFilter::Abandoned),
        "all" | "any" => Ok(PrStatusFilter::Any),
        "" => Err("empty pull request status; use active, draft, auto-complete, merge-conflicts, completed, abandoned or all".into()),
        // An empty status list would silently mean "active only", so reject unknown names.
        other => Err(format!(
            "unknown pull request status {other:?}; use active, draft, auto-complete, merge-conflicts, completed, abandoned or all"
        )),
    }
}

struct PrListArgs {
    mine: bool,
    to_review: bool,
    repo: Vec<String>,
    creator: Vec<String>,
    contributor: Vec<String>,
    reviewer: Vec<String>,
    status: Vec<String>,
    all: bool,
    search: Option<String>,
}

#[derive(Clone, Debug, Default)]
struct PrListFilters {
    mine: bool,
    to_review: bool,
    repo: Vec<String>,
    creator: Vec<String>,
    contributor: Vec<String>,
    reviewer: Vec<String>,
    statuses: Vec<PrStatusFilter>,
    search: Option<String>,
}

fn clean_terms(values: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut out = Vec::new();
    for value in values {
        for part in value.split(',') {
            let part = part.trim().to_lowercase();
            if !part.is_empty() && !out.contains(&part) {
                out.push(part);
            }
        }
    }
    out
}

impl PrListFilters {
    fn new(args: PrListArgs) -> Result<Self, String> {
        let mut statuses = Vec::new();
        for raw in &args.status {
            for part in raw.split(',') {
                let parsed = parse_pr_status(part)?;
                if !statuses.contains(&parsed) {
                    statuses.push(parsed);
                }
            }
        }
        if args.all && !statuses.contains(&PrStatusFilter::Any) {
            statuses.push(PrStatusFilter::Any);
        }
        let search = args.search.map(|text| text.trim().to_lowercase()).filter(|text| !text.is_empty());
        Ok(Self {
            mine: args.mine,
            to_review: args.to_review,
            repo: clean_terms(args.repo),
            creator: clean_terms(args.creator),
            contributor: clean_terms(args.contributor),
            reviewer: clean_terms(args.reviewer),
            statuses,
            search,
        })
    }

    fn needs_closed(&self) -> bool {
        self.statuses.iter().any(|status| matches!(status, PrStatusFilter::Completed | PrStatusFilter::Abandoned | PrStatusFilter::Any))
    }

    fn matches_status(&self, w: &PrWatch) -> bool {
        let one = |status: PrStatusFilter| match status {
            PrStatusFilter::Any => true,
            PrStatusFilter::Active => w.pr.status == PrStatus::Active,
            PrStatusFilter::Draft => w.pr.status == PrStatus::Active && w.pr.draft,
            PrStatusFilter::AutoComplete => w.pr.status == PrStatus::Active && (w.pr.auto_complete || w.auto_complete),
            PrStatusFilter::Conflicts => w.pr.status == PrStatus::Active && w.pr.conflicts,
            PrStatusFilter::Completed => w.pr.status == PrStatus::Completed,
            PrStatusFilter::Abandoned => w.pr.status == PrStatus::Abandoned,
        };
        if self.statuses.is_empty() {
            // No status filter: keep the historical list of active pull requests.
            return one(PrStatusFilter::Active);
        }
        self.statuses.iter().any(|status| one(*status))
    }

    fn matches(&self, w: &PrWatch) -> bool {
        if self.mine && !w.mine {
            return false;
        }
        if self.to_review && !w.pr.required {
            return false;
        }
        if !any_contains(&self.repo, &[&w.pr.repo]) {
            return false;
        }
        if !any_contains(&self.creator, &[&w.pr.author]) {
            return false;
        }
        if !any_contains(&self.contributor, &[&w.pr.main_contributor]) {
            return false;
        }
        if !self.reviewer.is_empty() {
            let reviewer_match = w.reviewers.iter().any(|r| any_contains(&self.reviewer, &[&r.person.name, &r.person.unique]));
            if !reviewer_match {
                return false;
            }
        }
        if !self.matches_status(w) {
            return false;
        }
        if let Some(search) = &self.search {
            let id = w.pr.id.to_string();
            let status_words = pr_status_words(w);
            let haystack = [
                w.pr.org.as_str(),
                w.pr.project.as_str(),
                w.pr.repo.as_str(),
                id.as_str(),
                w.pr.title.as_str(),
                w.pr.author.as_str(),
                w.pr.account.as_str(),
                w.pr.main_contributor.as_str(),
                w.pr.source_branch.as_str(),
                w.pr.target_branch.as_str(),
                status_words.as_str(),
            ];
            if !haystack.iter().any(|value| value.to_lowercase().contains(search)) {
                return false;
            }
        }
        true
    }
}

fn any_contains(filters: &[String], values: &[&str]) -> bool {
    filters.is_empty()
        || filters.iter().any(|needle| {
            let needle = needle.to_lowercase();
            values.iter().any(|value| value.to_lowercase().contains(&needle))
        })
}

fn pr_status_words(w: &PrWatch) -> String {
    let mut words = Vec::new();
    match w.pr.status {
        PrStatus::Active => {
            words.push("active");
            if w.pr.draft {
                words.push("draft");
            }
            if w.pr.auto_complete || w.auto_complete {
                words.push("auto-complete");
            }
            if w.pr.conflicts {
                words.push("merge-conflicts");
            }
        }
        PrStatus::Completed => words.push("completed"),
        PrStatus::Abandoned => words.push("abandoned"),
    }
    words.join(" ")
}

fn list(filters: PrListFilters, top: Option<usize>, ctx: &Context) -> Result<(), String> {
    let found = ctx.found()?;
    let emails = Shelf::new(&ctx.folders.data).settings().map(|s| s.emails).unwrap_or_default();
    let ask = HomeAsk { emails, prs_only: true, include_closed: filters.needs_closed(), ..HomeAsk::default() };
    let data = load_home_with(ctx.transport(), found, &ask).data;
    let mut prs: Vec<&PrWatch> = data
        .prs
        .iter()
        .filter(|w| ctx.options.org.as_ref().is_none_or(|org| w.pr.org.eq_ignore_ascii_case(org) || w.pr.org.eq_ignore_ascii_case(&crate::context::normalise_org(org).unwrap_or_default())))
        .filter(|w| ctx.options.project.as_ref().is_none_or(|project| w.pr.project.eq_ignore_ascii_case(project)))
        .filter(|w| filters.matches(w))
        .collect();
    if let Some(top) = top {
        prs.truncate(top);
    }
    if ctx.format.json {
        ctx.format.data(&prs)?;
        return Ok(());
    }
    let rows: Vec<Vec<String>> = prs
        .iter()
        .map(|w| {
            let state = match w.pr.status {
                PrStatus::Completed => "completed",
                PrStatus::Abandoned => "abandoned",
                PrStatus::Active if w.pr.draft => "draft",
                PrStatus::Active => "active",
            };
            vec![
                w.pr.org.clone(),
                w.pr.project.clone(),
                w.pr.repo.clone(),
                w.pr.id.to_string(),
                w.pr.title.clone(),
                w.pr.author.clone(),
                w.pr.main_contributor.clone(),
                state.into(),
                if w.pr.auto_complete || w.auto_complete { "auto".into() } else { String::new() },
                if w.mine { "mine".into() } else { String::new() },
                if w.pr.required { "required".into() } else { String::new() },
                if w.pr.conflicts { "conflict".into() } else { String::new() },
            ]
        })
        .collect();
    if rows.is_empty() {
        ctx.format.line("No pull requests found.");
    } else {
        ctx.format.line_always(&text_columns(
            &rows,
            &["ORG", "PROJECT", "REPO", "ID", "TITLE", "AUTHOR", "CONTRIBUTOR", "STATE", "AUTO", "MINE", "REVIEW", "CONFLICT"],
        ));
    }
    for problem in &data.problems {
        ctx.format.line(problem);
    }
    Ok(())
}

fn diff(id: String, from: Option<u32>, to: Option<u32>, file: Option<String>, ctx: &Context) -> Result<(), String> {
    let key = resolve_pr(ctx, &id)?;
    let view = overview(ctx, &key)?;
    let to = to.unwrap_or_else(|| view.latest());
    let from = from.unwrap_or(0);
    let found = ctx.found()?;
    let detail = load_compare_with(ctx.transport(), found, &view.pr, from, to, Default::default())?;
    if ctx.format.json {
        ctx.format.data(&detail)?;
        return Ok(());
    }
    for changed in &detail.files {
        if let Some(wanted) = &file
            && !changed.path.eq_ignore_ascii_case(wanted)
            && !changed.path.trim_start_matches('/').eq_ignore_ascii_case(wanted.trim_start_matches('/'))
        {
            continue;
        }
        for line in crate::diff::unified(&changed.path, &changed.old_text, &changed.new_text, from, to) {
            ctx.format.line_always(&line);
        }
    }
    for thread in &detail.threads {
        for comment in &thread.comments {
            ctx.format.line(&format!("thread [{}] {}: {}", thread.id, thread.path.clone().unwrap_or_else(|| "whole PR".into()), comment.body));
        }
    }
    for error in &detail.errors {
        ctx.format.line(&format!("note: {error}"));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn comment(id: String, text: Option<String>, text_file: Option<PathBuf>, reply: Option<u32>, file: Option<String>, line: Option<u32>, side: String, ctx: &Context) -> Result<(), String> {
    let key = resolve_pr(ctx, &id)?;
    let view = overview(ctx, &key)?;
    let body = match (text, text_file) {
        (_, Some(path)) => std::fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?,
        (Some(text), None) => text,
        (None, None) => return Err("comment needs --text or --text-file".into()),
    };
    if body.trim().is_empty() {
        return Err("the comment is empty".into());
    }
    let target = if let Some(thread) = reply {
        NoteTarget::Reply(thread)
    } else if let Some(path) = file {
        if let Some(line) = line {
            let side = match side.to_ascii_lowercase().as_str() {
                "old" | "left" => Side::Old,
                _ => Side::New,
            };
            NoteTarget::Lines { path, side, first: line, last: line, last_width: 1 }
        } else {
            NoteTarget::File(path)
        }
    } else {
        NoteTarget::Pr
    };
    let seen = view.latest();
    let compared_from = (seen > 0 && matches!(target, NoteTarget::File(_) | NoteTarget::Lines { .. })).then_some(seen.saturating_sub(1));
    let review = Review { pr: key, seen, compared_from, notes: vec![Note { target, text: body }], vote: None, before: None };
    ctx.format.line("Posting review comment. New push check will refuse if the PR changed.");
    if !ctx.confirm("Post this comment.")? {
        return Ok(());
    }
    let receipt = ctx.write(&Write::Review(review)).map_err(write_error)?;
    write_ok(ctx, &receipt)
}

fn vote_cmd(id: String, vote: String, ctx: &Context) -> Result<(), String> {
    let key = resolve_pr(ctx, &id)?;
    let view = overview(ctx, &key)?;
    let wanted = vote_of(&vote)?;
    ctx.format.line(&format!("Set vote {:?} on PR {}", wanted, key.id));
    if !ctx.confirm("Send this vote.")? {
        return Ok(());
    }
    let receipt = ctx.write(&Write::Vote { pr: key, seen: view.latest(), vote: wanted }).map_err(write_error)?;
    write_ok(ctx, &receipt)
}

fn resolve_thread(id: String, thread: u32, status: String, ctx: &Context) -> Result<(), String> {
    let key = resolve_pr(ctx, &id)?;
    let status = thread_status(&status)?;
    ctx.format.line(&format!("Set thread {thread} on PR {} to {:?}", key.id, status));
    if !ctx.confirm("Update thread status.")? {
        return Ok(());
    }
    let receipt = ctx.write(&Write::Thread { pr: key, thread, status }).map_err(write_error)?;
    write_ok(ctx, &receipt)
}

#[allow(clippy::too_many_arguments)]
fn create(
    repo: Option<String>,
    source: Option<String>,
    target: String,
    title: Option<String>,
    description: Option<String>,
    description_file: Option<PathBuf>,
    draft: bool,
    reviewer: Vec<String>,
    required_reviewer: Vec<String>,
    mut work_item: Vec<u32>,
    ctx: &Context,
) -> Result<(), String> {
    let source = match source {
        Some(source) => source,
        None => {
            let branch = git(&["branch", "--show-current"]).map_err(|e| format!("pass --source: {e}"))?;
            if branch.is_empty() {
                return Err("not on a branch; pass --source".into());
            }
            if work_item.is_empty() {
                work_item.extend(branch_item(&branch));
            }
            branch
        }
    };
    let (place, repo) = match repo {
        Some(repo) => (ctx.write_place(true)?, repo),
        None => {
            let url = git(&["remote", "get-url", "origin"]).map_err(|e| format!("pass --repo: {e}"))?;
            // The URL is not echoed: it can hold a password.
            let remote = parse_remote(&url).ok_or("origin is not an Azure DevOps repository; pass --repo")?;
            let org = normalise_org(ctx.options.org.as_deref().unwrap_or(&remote.org))?;
            let project = ctx.options.project.clone().unwrap_or(remote.project);
            (ctx.write_place_for(&org, &project, true)?, remote.repo)
        }
    };
    let title = match title {
        Some(title) => title,
        None => git(&["log", "-1", "--format=%s", "--end-of-options", &source, "--"]).map_err(|e| format!("pass --title: {e}"))?,
    };
    let description = match (description, description_file) {
        (_, Some(path)) => std::fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?,
        (Some(text), None) => text,
        (None, None) => String::new(),
    };
    let mut reviewers = Vec::new();
    for wanted in reviewer {
        reviewers.push((resolve_reviewer(ctx, &place, &wanted)?, false));
    }
    for wanted in required_reviewer {
        reviewers.push((resolve_reviewer(ctx, &place, &wanted)?, true));
    }
    let new = NewPr { place, repo, source, target, title, description, draft, reviewers, items: work_item };
    if ctx.format.json && ctx.options.dry_run {
        return ctx.format.data(&json!({
            "dry_run": true,
            "action": "create",
            "writing_as": new.place.account,
            "org": new.place.org,
            "project": new.place.project,
            "repo": new.repo,
            "source": new.source,
            "target": new.target,
            "title": new.title,
            "draft": new.draft,
            "work_items": new.items,
        }));
    }
    ctx.format.line(&format!("Create pull request {} -> {} in {}/{}/{} as {}", new.source, new.target, new.place.org, new.place.project, new.repo, new.place.account));
    ctx.format.line(&format!("  title: {}", new.title));
    if !new.items.is_empty() {
        let ids: Vec<String> = new.items.iter().map(|id| format!("#{id}")).collect();
        ctx.format.line(&format!("  work items: {}", ids.join(", ")));
    }
    if !ctx.confirm("Create this pull request.")? {
        return Ok(());
    }
    let receipt = ctx.write(&Write::CreatePr(new)).map_err(write_error)?;
    write_ok(ctx, &receipt)
}

fn git(args: &[&str]) -> Result<String, String> {
    let out = std::process::Command::new("git").args(args).output().map_err(|e| format!("cannot run git: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

#[allow(clippy::too_many_arguments)]
fn edit(id: String, title: Option<String>, description: Option<String>, description_file: Option<PathBuf>, target: Option<String>, draft: bool, publish: bool, ctx: &Context) -> Result<(), String> {
    let key = resolve_pr(ctx, &id)?;
    let view = overview(ctx, &key)?;
    let description = match (description, description_file) {
        (_, Some(path)) => Some(std::fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?),
        (Some(text), None) => Some(text),
        (None, None) => None,
    };
    let edit = PrEdit {
        title: title.map(|new| Swap { old: view.pr.title.clone(), new }),
        description: description.map(|new| Swap { old: view.description.clone(), new }),
        target: target.map(|new| Swap { old: view.pr.target_branch.clone(), new }),
        draft: if publish { Some(false) } else if draft { Some(true) } else { None },
    };
    if edit.title.is_none() && edit.description.is_none() && edit.target.is_none() && edit.draft.is_none() {
        return Err("nothing to change; pass --title, --description, --target, --draft or --publish".into());
    }
    ctx.format.line(&format!("Edit pull request {} as {}", key.id, key.place.account));
    if !ctx.confirm("Save this pull request edit.")? {
        return Ok(());
    }
    let receipt = ctx.write(&Write::EditPr { pr: key, edit }).map_err(write_error)?;
    write_ok(ctx, &receipt)
}

fn strategy_label(strategy: MergeStrategy) -> &'static str {
    match strategy {
        MergeStrategy::NoFastForward => "merge commit",
        MergeStrategy::Squash => "squash",
        MergeStrategy::Rebase => "rebase",
        MergeStrategy::RebaseMerge => "rebase with merge commit",
    }
}

fn complete(id: String, strategy_text: String, delete_source: bool, close_items: bool, message: Option<String>, auto: bool, ctx: &Context) -> Result<(), String> {
    let key = resolve_pr(ctx, &id)?;
    let view = overview(ctx, &key)?;
    let options = MergeOptions { strategy: strategy(&strategy_text)?, delete_source, close_items, message };
    let seen = view.latest();
    let action = if auto { "auto_complete" } else { "complete" };
    if ctx.format.json && ctx.options.dry_run {
        ctx.format.data(&json!({
            "dry_run": true,
            "action": action,
            "writing_as": key.place.account,
            "org": key.place.org,
            "project": key.place.project,
            "repo": key.repo,
            "pr": key.id,
            "options": &options,
        }))?;
        return Ok(());
    }
    ctx.format.line(&format!("{} pull request {} as {}", if auto { "Set auto-complete on" } else { "Complete" }, key.id, key.place.account));
    ctx.format.line(&format!("  merge strategy: {}", strategy_label(options.strategy)));
    ctx.format.line(&format!("  delete source branch: {}", if delete_source { "yes" } else { "no" }));
    ctx.format.line(&format!("  close work items: {}", if close_items { "yes" } else { "no" }));
    if let Some(message) = options.message.as_deref().filter(|m| !m.trim().is_empty()) {
        ctx.format.line(&format!("  merge message: {message}"));
    }
    if !ctx.confirm("Send this pull request update.")? {
        return Ok(());
    }
    let how = if auto { Finish::AutoComplete { seen, options } } else { Finish::Complete { seen, options } };
    let receipt = ctx.write(&Write::Finish { pr: key, how }).map_err(write_error)?;
    write_ok(ctx, &receipt)
}

fn finish(id: String, how: Finish, ctx: &Context) -> Result<(), String> {
    let key = resolve_pr(ctx, &id)?;
    let view = overview(ctx, &key)?;
    let how = match how {
        Finish::Complete { .. } | Finish::AutoComplete { .. } => return Err("use `pr complete`".into()),
        other => other,
    };
    let _ = view.latest();
    let action = match &how {
        Finish::Abandon => "abandon",
        Finish::Reactivate => "reactivate",
        _ => "update",
    };
    if ctx.format.json && ctx.options.dry_run {
        ctx.format.data(&json!({
            "dry_run": true,
            "action": action,
            "writing_as": key.place.account,
            "org": key.place.org,
            "project": key.place.project,
            "repo": key.repo,
            "pr": key.id,
        }))?;
        return Ok(());
    }
    ctx.format.line(&format!("{:?} pull request {} as {}", how, key.id, key.place.account));
    if !ctx.confirm("Update this pull request.")? {
        return Ok(());
    }
    let receipt = ctx.write(&Write::Finish { pr: key, how }).map_err(write_error)?;
    write_ok(ctx, &receipt)
}

fn reviewer_add(id: String, person: String, required: bool, ctx: &Context) -> Result<(), String> {
    let key = resolve_pr(ctx, &id)?;
    let place = ctx.write_place_for(&key.place.org, &key.place.project, true)?;
    let person = resolve_reviewer(ctx, &place, &person)?;
    ctx.format.line(&format!("Add reviewer {} to PR {} as {}", person.name, key.id, place.account));
    if !ctx.confirm("Add this reviewer.")? {
        return Ok(());
    }
    let receipt = ctx.write(&Write::AddReviewer { pr: key, person, required }).map_err(write_error)?;
    write_ok(ctx, &receipt)
}

fn reviewer_remove(id: String, person: String, ctx: &Context) -> Result<(), String> {
    let key = resolve_pr(ctx, &id)?;
    let place = ctx.write_place_for(&key.place.org, &key.place.project, true)?;
    let person = resolve_reviewer(ctx, &place, &person)?;
    ctx.format.line(&format!("Remove reviewer {} from PR {} as {}", person.name, key.id, place.account));
    if !ctx.confirm("Remove this reviewer.")? {
        return Ok(());
    }
    let receipt = ctx.write(&Write::RemoveReviewer { pr: key, person }).map_err(write_error)?;
    write_ok(ctx, &receipt)
}

fn link_items(id: String, add: Vec<u32>, remove: Vec<u32>, ctx: &Context) -> Result<(), String> {
    let key = resolve_pr(ctx, &id)?;
    let place = ctx.write_place_for(&key.place.org, &key.place.project, false)?;
    let add: Vec<Spot> = add.into_iter().map(|id| Spot { place: place.clone(), id }).collect();
    let remove: Vec<Spot> = remove.into_iter().map(|id| Spot { place: place.clone(), id }).collect();
    if add.is_empty() && remove.is_empty() {
        return Err("pass --add and/or --remove with work item IDs".into());
    }
    ctx.format.line(&format!("Link work items on PR {} as {}", key.id, place.account));
    if !ctx.confirm("Update linked work items.")? {
        return Ok(());
    }
    let receipt = ctx.write(&Write::LinkItems { pr: key, add, remove, before: vec![] }).map_err(write_error)?;
    write_ok(ctx, &receipt)
}

#[cfg(test)]
mod tests {
    use super::*;
    use xtstack_core::model::{PullRequest, Reviewer};

    fn watch(id: u32, title: &str, author: &str, contributor: &str, status: PrStatus, draft: bool, conflicts: bool, auto: bool) -> PrWatch {
        PrWatch {
            pr: PullRequest {
                org: "contoso".into(),
                project: "Alpha".into(),
                repo: if id % 2 == 0 { "web-demo".into() } else { "api-demo".into() },
                account: "me@example.com".into(),
                id,
                title: title.into(),
                author: author.into(),
                source_branch: format!("feature/{id}"),
                target_branch: "develop".into(),
                created: "2026-01-01T00:00:00Z".into(),
                updated: "2026-01-02T00:00:00Z".into(),
                status,
                draft,
                auto_complete: auto,
                my_vote: None,
                required: false,
                conflicts,
                open_threads: 0,
                threads_loaded: true,
                main_contributor: contributor.into(),
                main_contributor_commits: 3,
                contributors_loaded: true,
            },
            status,
            creator: format!("{author}-id"),
            repo_id: format!("repo-{id}"),
            project_id: "proj-id".into(),
            head: format!("head-{id}"),
            mine: author == "Me",
            auto_complete: auto,
            reviewers: Vec::new(),
            checks: None,
            threads: None,
            my_last: None,
            pushed: None,
            closed: None,
        }
    }

    fn args(status: &[&str]) -> PrListArgs {
        PrListArgs {
            mine: false,
            to_review: false,
            repo: Vec::new(),
            creator: Vec::new(),
            contributor: Vec::new(),
            reviewer: Vec::new(),
            status: status.iter().map(|s| (*s).to_owned()).collect(),
            all: false,
            search: None,
        }
    }

    fn filters(status: &[&str]) -> PrListFilters {
        PrListFilters::new(args(status)).unwrap()
    }

    fn sample() -> Vec<PrWatch> {
        let mut reviewer = watch(2, "Fix conflict in calendar", "Bob", "Bob", PrStatus::Active, false, true, true);
        reviewer.reviewers.push(Reviewer {
            person: Person { id: "dana-id".into(), name: "Dana Dev".into(), unique: "dana@example.com".into() },
            vote: Vote::NoVote,
            required: false,
            declined: false,
            me: false,
        });
        vec![
            watch(1, "Draft change", "Me", "Alice", PrStatus::Active, true, false, false),
            reviewer,
            watch(3, "Merged work", "Me", "Carol", PrStatus::Completed, false, false, false),
            watch(4, "Abandoned work", "Bob", "Alice", PrStatus::Abandoned, false, false, false),
        ]
    }

    fn kept(list: &[PrWatch], filters: &PrListFilters) -> Vec<u32> {
        list.iter().filter(|w| filters.matches(w)).map(|w| w.pr.id).collect()
    }

    #[test]
    fn status_names_and_aliases_parse_to_filters() {
        assert_eq!(parse_pr_status("active"), Ok(PrStatusFilter::Active));
        assert_eq!(parse_pr_status("OPEN"), Ok(PrStatusFilter::Active));
        assert_eq!(parse_pr_status("draft"), Ok(PrStatusFilter::Draft));
        assert_eq!(parse_pr_status("auto_complete"), Ok(PrStatusFilter::AutoComplete));
        assert_eq!(parse_pr_status("conflicts"), Ok(PrStatusFilter::Conflicts));
        assert_eq!(parse_pr_status("merge-conflicts"), Ok(PrStatusFilter::Conflicts));
        assert_eq!(parse_pr_status("completed"), Ok(PrStatusFilter::Completed));
        assert_eq!(parse_pr_status("merged"), Ok(PrStatusFilter::Completed));
        assert_eq!(parse_pr_status("abandoned"), Ok(PrStatusFilter::Abandoned));
        assert_eq!(parse_pr_status("all"), Ok(PrStatusFilter::Any));
        let error = parse_pr_status("bogus").unwrap_err();
        assert!(error.contains("unknown pull request status") && error.contains("merge-conflicts"), "{error}");
    }

    #[test]
    fn default_list_keeps_active_rows_and_status_filters_are_or_like() {
        let list = sample();
        assert_eq!(kept(&list, &filters(&[])), [1, 2]);
        assert_eq!(kept(&list, &filters(&["draft"])), [1]);
        assert_eq!(kept(&list, &filters(&["merge-conflicts"])), [2]);
        assert_eq!(kept(&list, &filters(&["auto-complete"])), [2]);
        assert_eq!(kept(&list, &filters(&["draft", "conflicts"])), [1, 2]);
        assert_eq!(kept(&list, &filters(&["completed"])), [3]);
        assert_eq!(kept(&list, &filters(&["abandoned"])), [4]);
        assert_eq!(kept(&list, &filters(&["draft,completed"])), [1, 3]);
        assert_eq!(kept(&list, &filters(&["all"])), [1, 2, 3, 4]);
        assert!(filters(&["completed"]).needs_closed());
        assert!(filters(&["abandoned"]).needs_closed());
        assert!(filters(&["all"]).needs_closed());
        assert!(!filters(&["draft"]).needs_closed());
        assert!(!filters(&[]).needs_closed());
        let all = PrListFilters::new(PrListArgs { all: true, ..args(&[]) }).unwrap();
        assert_eq!(kept(&list, &all), [1, 2, 3, 4]);
    }

    #[test]
    fn text_filters_combine_with_and_and_accept_repeats() {
        let list = sample();
        let mut query = filters(&["all"]);
        query.repo = vec!["web".into()];
        assert_eq!(kept(&list, &query), [2, 4]);
        query.repo = vec!["API".into()];
        assert_eq!(kept(&list, &query), [1, 3]);
        query.repo.clear();

        query.creator = vec!["me".into()];
        assert_eq!(kept(&list, &query), [1, 3]);
        query.contributor = vec!["alice".into()];
        assert_eq!(kept(&list, &query), [1], "AND across different filter kinds");
        query.contributor = vec!["alice".into(), "bob".into()];
        assert_eq!(kept(&list, &query), [1], "creator=me AND (alice OR bob)");
        query.creator.clear();
        assert_eq!(kept(&list, &query), [1, 2, 4], "repeat contributor combines with OR");
        query.contributor.clear();
        query.repo = vec!["web".into()];
        assert_eq!(kept(&list, &query), [2, 4]);

        let mut reviewer = filters(&[]);
        reviewer.reviewer = vec!["dana".into()];
        assert_eq!(kept(&list, &reviewer), [2]);
        reviewer.reviewer = vec!["dana@example.com".into()];
        assert_eq!(kept(&list, &reviewer), [2]);
        reviewer.reviewer = vec!["nobody".into()];
        assert!(kept(&list, &reviewer).is_empty());
    }

    #[test]
    fn mine_required_and_search_filters_work() {
        let mut list = sample();
        list[1].pr.required = true;
        let mut query = filters(&["all"]);
        query.mine = true;
        assert_eq!(kept(&list, &query), [1, 3]);
        let mut review = filters(&["all"]);
        review.to_review = true;
        assert_eq!(kept(&list, &review), [2]);

        let mut search = filters(&["all"]);
        search.search = Some("calendar".into());
        assert_eq!(kept(&list, &search), [2]);
        search.search = Some("feature/1".into());
        assert_eq!(kept(&list, &search), [1]);
        search.search = Some("alice".into());
        assert_eq!(kept(&list, &search), [1, 4]);
        search.search = Some("merged".into());
        assert_eq!(kept(&list, &search), [3]);
        search.search = Some("contoso".into());
        assert_eq!(kept(&list, &search), [1, 2, 3, 4]);
    }

    #[test]
    fn repeated_and_comma_values_are_cleaned() {
        let parsed = PrListFilters::new(PrListArgs {
            repo: vec![" Web ".into(), "api,web".into()],
            contributor: vec!["Alice, Bob".into()],
            status: vec!["draft,conflicts".into(), "completed".into()],
            ..args(&[])
        })
        .unwrap();
        assert_eq!(parsed.repo, ["web", "api"]);
        assert_eq!(parsed.contributor, ["alice", "bob"]);
        assert_eq!(parsed.statuses, [PrStatusFilter::Draft, PrStatusFilter::Conflicts, PrStatusFilter::Completed]);
    }
}
