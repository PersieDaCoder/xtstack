use std::path::PathBuf;

use serde_json::json;
use xtstack_core::data::write_dispatch::Write;
use xtstack_core::data::write_edits::{Finish, MergeOptions, NewPr, PrEdit, Spot, Swap};
use xtstack_core::model::MergeStrategy;
use xtstack_core::work_items::search_items::{branch_item, parse_remote};

use crate::context::{Context, named, normalise_org};
use crate::output::write_receipts::{write_error, write_ok};
use crate::pull_requests::cmd_prs::{overview, resolve_pr, resolve_reviewer};

pub(crate) fn strategy(text: &str) -> Result<MergeStrategy, String> {
    match text.trim().to_ascii_lowercase().replace(['_', '-'], "").as_str() {
        "nofastforward" | "merge" => Ok(MergeStrategy::NoFastForward),
        "squash" => Ok(MergeStrategy::Squash),
        "rebase" => Ok(MergeStrategy::Rebase),
        "rebasemerge" => Ok(MergeStrategy::RebaseMerge),
        other => Err(format!("unknown merge strategy {other}")),
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn create(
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
            let remote = parse_remote(&url).ok_or("origin is not a repository of Azure DevOps, GitHub or GitLab; pass --repo")?;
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
    ctx.format.line(&format!(
        "Create pull request {} -> {} in {}/{} as {}",
        new.source,
        new.target,
        named(&new.place.org, &new.place.project),
        new.repo,
        new.place.account
    ));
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
pub(crate) fn edit(
    id: String,
    title: Option<String>,
    description: Option<String>,
    description_file: Option<PathBuf>,
    target: Option<String>,
    draft: bool,
    publish: bool,
    ctx: &Context,
) -> Result<(), String> {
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
        draft: if publish {
            Some(false)
        } else if draft {
            Some(true)
        } else {
            None
        },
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

pub(crate) fn complete(
    id: String,
    strategy_text: String,
    delete_source: bool,
    close_items: bool,
    message: Option<String>,
    auto: bool,
    ctx: &Context,
) -> Result<(), String> {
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
    ctx.format.line(&format!(
        "{} pull request {} as {}",
        if auto { "Set auto-complete on" } else { "Complete" },
        key.id,
        key.place.account
    ));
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

pub(crate) fn finish(id: String, how: Finish, ctx: &Context) -> Result<(), String> {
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

pub(crate) fn reviewer_add(id: String, person: String, required: bool, ctx: &Context) -> Result<(), String> {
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

pub(crate) fn reviewer_remove(id: String, person: String, ctx: &Context) -> Result<(), String> {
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

pub(crate) fn link_items(id: String, add: Vec<u32>, remove: Vec<u32>, ctx: &Context) -> Result<(), String> {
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
