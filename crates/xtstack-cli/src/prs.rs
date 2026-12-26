use std::path::PathBuf;

use clap::Subcommand;
use xtstack_core::live::{
    HomeAsk, load_any_with, load_branches_with, load_builds_with, load_compare_with, load_home_with,
    load_overview_with, load_repos_with, parse_link,
};
use xtstack_core::model::{MergeStrategy, Person, PrKey, PrOverview, Project, Side, ThreadStatus, Vote};
use xtstack_core::store::Shelf;
use xtstack_core::write::{
    Finish, MergeOptions, NewPr, Note, NoteTarget, PrEdit, Review, Spot, Swap, Write,
};

use crate::context::Context;
use crate::items::resolve_person;
use crate::output::text_columns;
use crate::util::{write_error, write_ok};

#[derive(Subcommand, Debug)]
pub enum PrCmd {
    /// List pull requests from Home
    List {
        #[arg(long)]
        mine: bool,
        #[arg(long)]
        to_review: bool,
        #[arg(long)]
        top: Option<usize>,
    },
    /// Show a pull request overview
    Show { id: String },
    /// Show changed files and threads
    Diff {
        id: String,
        #[arg(long)]
        from: Option<u32>,
        #[arg(long)]
        to: Option<u32>,
        #[arg(long)]
        file: Option<String>,
    },
    /// List review threads
    Threads { id: String },
    /// Comment on a pull request, file, line, or reply to a thread
    Comment {
        id: String,
        #[arg(long)]
        text: Option<String>,
        #[arg(long)]
        text_file: Option<PathBuf>,
        #[arg(long)]
        reply: Option<u32>,
        #[arg(long)]
        file: Option<String>,
        #[arg(long)]
        line: Option<u32>,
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
        #[arg(long)]
        thread: u32,
        /// active, fixed, wontfix, closed, bydesign, pending
        #[arg(long, default_value = "fixed")]
        status: String,
    },
    /// Create a pull request
    Create {
        #[arg(long)]
        repo: String,
        #[arg(long)]
        source: String,
        #[arg(long)]
        target: String,
        #[arg(long)]
        title: String,
        #[arg(long)]
        description: Option<String>,
        #[arg(long)]
        description_file: Option<PathBuf>,
        #[arg(long)]
        draft: bool,
        #[arg(long)]
        reviewer: Vec<String>,
        #[arg(long)]
        required_reviewer: Vec<String>,
        #[arg(long = "work-item")]
        work_item: Vec<u32>,
    },
    /// Edit a pull request title, description, target branch, or draft state
    Edit {
        id: String,
        #[arg(long)]
        title: Option<String>,
        #[arg(long)]
        description: Option<String>,
        #[arg(long)]
        description_file: Option<PathBuf>,
        #[arg(long)]
        target: Option<String>,
        #[arg(long)]
        draft: bool,
        #[arg(long)]
        publish: bool,
    },
    /// Complete a pull request
    Complete {
        id: String,
        #[arg(long, default_value = "squash")]
        strategy: String,
        #[arg(long)]
        delete_source: bool,
        #[arg(long)]
        close_items: bool,
        #[arg(long)]
        message: Option<String>,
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
        #[arg(long)]
        person: String,
        #[arg(long)]
        required: bool,
    },
    /// Remove a reviewer
    ReviewerRemove {
        id: String,
        #[arg(long)]
        person: String,
    },
    /// Link or unlink work items
    Link {
        id: String,
        #[arg(long)]
        add: Vec<u32>,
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
        #[arg(long)]
        repo: String,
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
        PrCmd::List { mine, to_review, top } => list(mine, to_review, top, ctx),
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

fn list(mine: bool, to_review: bool, top: Option<usize>, ctx: &Context) -> Result<(), String> {
    let found = ctx.found()?;
    let emails = Shelf::new(&ctx.folders.data).settings().map(|s| s.emails).unwrap_or_default();
    let ask = HomeAsk { emails, prs_only: true, ..HomeAsk::default() };
    let data = load_home_with(ctx.transport(), found, &ask).data;
    let mut prs: Vec<&xtstack_core::home::PrWatch> = data
        .prs
        .iter()
        .filter(|w| ctx.options.org.as_ref().is_none_or(|org| w.pr.org.eq_ignore_ascii_case(org) || w.pr.org.eq_ignore_ascii_case(&crate::context::normalise_org(org).unwrap_or_default())))
        .filter(|w| ctx.options.project.as_ref().is_none_or(|project| w.pr.project.eq_ignore_ascii_case(project)))
        .filter(|w| !mine || w.mine)
        .filter(|w| !to_review || w.pr.required)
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
            vec![
                w.pr.org.clone(),
                w.pr.project.clone(),
                w.pr.repo.clone(),
                w.pr.id.to_string(),
                w.pr.title.clone(),
                w.pr.author.clone(),
                if w.pr.draft { "draft".into() } else { "active".into() },
                if w.mine { "mine".into() } else { String::new() },
                if w.pr.required { "required".into() } else { String::new() },
                if w.pr.conflicts { "conflict".into() } else { String::new() },
            ]
        })
        .collect();
    ctx.format.line_always(&text_columns(&rows, &["ORG", "PROJECT", "REPO", "ID", "TITLE", "AUTHOR", "STATE", "MINE", "REVIEW", "CONFLICT"]));
    for problem in &data.problems {
        ctx.format.line(problem);
    }
    Ok(())
}

fn diff(id: String, from: Option<u32>, to: Option<u32>, file: Option<String>, ctx: &Context) -> Result<(), String> {
    let key = resolve_pr(ctx, &id)?;
    let view = overview(ctx, &key)?;
    let to = to.unwrap_or_else(|| view.latest());
    let from = from.unwrap_or_else(|| to.saturating_sub(1));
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
        ctx.format.line(&format!("--- {} ({} -> {})", changed.path, from, to));
        if !changed.old_text.is_empty() {
            ctx.format.line(&format!("- {}", changed.old_text));
        }
        if !changed.new_text.is_empty() {
            ctx.format.line(&format!("+ {}", changed.new_text));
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
    repo: String,
    source: String,
    target: String,
    title: String,
    description: Option<String>,
    description_file: Option<PathBuf>,
    draft: bool,
    reviewer: Vec<String>,
    required_reviewer: Vec<String>,
    work_item: Vec<u32>,
    ctx: &Context,
) -> Result<(), String> {
    let place = ctx.write_place(true)?;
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
    ctx.format.line(&format!("Create pull request {} -> {} in {}/{} as {}", new.source, new.target, new.place.org, new.place.project, new.place.account));
    if !ctx.confirm("Create this pull request.")? {
        return Ok(());
    }
    let receipt = ctx.write(&Write::CreatePr(new)).map_err(write_error)?;
    write_ok(ctx, &receipt)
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

fn complete(id: String, strategy_text: String, delete_source: bool, close_items: bool, message: Option<String>, auto: bool, ctx: &Context) -> Result<(), String> {
    let key = resolve_pr(ctx, &id)?;
    let view = overview(ctx, &key)?;
    let options = MergeOptions { strategy: strategy(&strategy_text)?, delete_source, close_items, message };
    let seen = view.latest();
    let how = if auto { Finish::AutoComplete { seen, options } } else { Finish::Complete { seen, options } };
    ctx.format.line(&format!("{} pull request {} as {}", if auto { "Set auto-complete on" } else { "Complete" }, key.id, key.place.account));
    if !ctx.confirm("Send this pull request update.")? {
        return Ok(());
    }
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
