use std::path::PathBuf;

use xtstack_core::data::read_dispatch::{Data, Read};
use xtstack_core::data::write_dispatch::Write;
use xtstack_core::data::write_edits::{Note, NoteTarget, Review};
use xtstack_core::model::{Side, ThreadStatus, Vote};

use crate::context::Context;
use crate::output::write_receipts::{write_error, write_ok};
use crate::pull_requests::cmd_prs::{overview, resolve_pr};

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

pub(crate) fn diff(id: String, from: Option<u32>, to: Option<u32>, file: Option<String>, ctx: &Context) -> Result<(), String> {
    let key = resolve_pr(ctx, &id)?;
    let view = overview(ctx, &key)?;
    let to = to.unwrap_or_else(|| view.latest());
    let from = from.unwrap_or(0);
    let Data::Compare(detail) = ctx.read(&Read::Compare { pr: Box::new(view.pr), from, to })? else {
        return Err("unexpected diff reply".into());
    };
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
        for line in crate::pull_requests::text_diff_lines::unified(&changed.path, &changed.old_text, &changed.new_text, from, to) {
            ctx.format.line_always(&line);
        }
    }
    for thread in &detail.threads {
        for comment in &thread.comments {
            ctx.format.line(&format!(
                "thread [{}] {}: {}",
                thread.id,
                thread.path.clone().unwrap_or_else(|| "whole PR".into()),
                comment.body
            ));
        }
    }
    for error in &detail.errors {
        ctx.format.line(&format!("note: {error}"));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn comment(
    id: String,
    text: Option<String>,
    text_file: Option<PathBuf>,
    reply: Option<u32>,
    file: Option<String>,
    line: Option<u32>,
    side: String,
    ctx: &Context,
) -> Result<(), String> {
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

pub(crate) fn vote_cmd(id: String, vote: String, ctx: &Context) -> Result<(), String> {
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

pub(crate) fn resolve_thread(id: String, thread: u32, status: String, ctx: &Context) -> Result<(), String> {
    let key = resolve_pr(ctx, &id)?;
    let status = thread_status(&status)?;
    ctx.format.line(&format!("Set thread {thread} on PR {} to {:?}", key.id, status));
    if !ctx.confirm("Update thread status.")? {
        return Ok(());
    }
    let receipt = ctx.write(&Write::Thread { pr: key, thread, status }).map_err(write_error)?;
    write_ok(ctx, &receipt)
}
