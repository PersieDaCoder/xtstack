use serde_json::{Value, json};
use xtstack_core::connectors::dispatch::typed_markdown;
use xtstack_core::connectors::provider::{item_name, revision};
use xtstack_core::data::write_dispatch::{Receipt, ReviewReport, Row};
use xtstack_core::data::write_errors::WriteError;

use crate::context::Context;

/// The HTML of typed text. GitHub and GitLab keep Markdown, so there it is read as Markdown.
pub fn html_from_text(org: &str, text: &str) -> Result<String, String> {
    let text = text.trim();
    if text.starts_with('<') && text.ends_with('>') {
        return Ok(text.to_string());
    }
    Ok(typed_markdown(org, text)?.unwrap_or_else(|| paragraphs(text)))
}

fn paragraphs(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        out.push_str("<p>");
        out.push_str(&xtstack_core::html::escape(line.trim_end()));
        out.push_str("</p>");
    }
    if out.is_empty() {
        out.push_str(&xtstack_core::html::escape(text));
    }
    out
}

pub fn receipt_value(receipt: &Receipt) -> Value {
    match receipt {
        Receipt::Item { item, notes } => json!({"kind": "item", "item": item, "notes": notes}),
        Receipt::Items(items) => json!({
            "kind": "items",
            "items": items.iter().map(|row| match row {
                Row::Done(item) => json!({"status": "done", "item": item}),
                Row::Failed(error) => json!({"status": "failed", "error": error.to_string()}),
                Row::Unsure(error) => json!({"status": "unsure", "error": error.to_string()}),
                Row::NotSent => json!({"status": "not_sent"}),
            }).collect::<Vec<_>>()
        }),
        Receipt::Comment(comment) => json!({"kind": "comment", "comment": comment}),
        Receipt::Gone(id) => json!({"kind": "gone", "id": id}),
        Receipt::Restored(id) => json!({"kind": "restored", "id": id}),
        Receipt::File(file) => json!({"kind": "file", "file": file}),
        Receipt::Review(report) => review_value(report),
        Receipt::Vote(vote) => json!({"kind": "vote", "vote": vote}),
        Receipt::Thread(status) => json!({"kind": "thread", "status": status}),
        Receipt::Links(links) => json!({
            "kind": "links",
            "links": links.iter().map(|row| match row {
                Row::Done(id) => json!({"status": "done", "id": id}),
                Row::Failed(error) => json!({"status": "failed", "error": error.to_string()}),
                Row::Unsure(error) => json!({"status": "unsure", "error": error.to_string()}),
                Row::NotSent => json!({"status": "not_sent"}),
            }).collect::<Vec<_>>()
        }),
        Receipt::Pr(pr) => json!({
            "kind": "pull_request", "id": pr.id, "repo": pr.repo, "status": pr.status, "draft": pr.draft,
            "merge": pr.merge, "url": pr.url, "auto_complete": pr.auto_complete,
        }),
    }
}

fn review_value(report: &ReviewReport) -> Value {
    let notes: Vec<Value> = report
        .notes
        .iter()
        .map(|row| match row {
            Row::Done(id) => json!({"status": "done", "id": id}),
            Row::Failed(error) => json!({"status": "failed", "error": error.to_string()}),
            Row::Unsure(error) => json!({"status": "unsure", "error": error.to_string()}),
            Row::NotSent => json!({"status": "not_sent"}),
        })
        .collect();
    let vote = report.vote.as_ref().map(|row| match row {
        Row::Done(vote) => json!({"status": "done", "vote": vote}),
        Row::Failed(error) => json!({"status": "failed", "error": error.to_string()}),
        Row::Unsure(error) => json!({"status": "unsure", "error": error.to_string()}),
        Row::NotSent => json!({"status": "not_sent"}),
    });
    json!({"kind": "review", "notes": notes, "vote": vote, "complete": report.complete()})
}

pub fn receipt_line(receipt: &Receipt) -> String {
    match receipt {
        Receipt::Item { item, notes } => {
            let mut line = format!("Saved item {}", item_name(&item.org, item.id));
            if let Some(rev) = revision(&item.org, item.rev) {
                line.push_str(&format!(" revision {rev}"));
            }
            for note in notes {
                line.push_str(&format!("\n{note}"));
            }
            line
        }
        Receipt::Items(rows) => {
            let mut out = Vec::new();
            for row in rows {
                match row {
                    Row::Done(item) => out.push(format!("created {}: {}", item.id, item.title)),
                    Row::Failed(error) => out.push(format!("failed: {error}")),
                    Row::Unsure(error) => out.push(format!("not sure: {error}")),
                    Row::NotSent => out.push("not sent".into()),
                }
            }
            out.join("\n")
        }
        Receipt::Comment(comment) => format!("Saved comment {}", comment.id),
        Receipt::Gone(id) => format!("Deleted item {id} to the Recycle Bin"),
        Receipt::Restored(id) => format!("Restored item {id}"),
        Receipt::File(file) => format!("Uploaded {} ({} bytes)", file.name, file.size),
        Receipt::Review(report) => {
            let mut out = Vec::new();
            for row in &report.notes {
                match row {
                    Row::Done(id) => out.push(format!("comment {id}: done")),
                    Row::Failed(error) => out.push(format!("comment failed: {error}")),
                    Row::Unsure(error) => out.push(format!("comment not sure: {error}")),
                    Row::NotSent => out.push("comment not sent".into()),
                }
            }
            if let Some(vote) = &report.vote {
                out.push(match vote {
                    Row::Done(vote) => format!("vote {vote:?}: done"),
                    Row::Failed(error) => format!("vote failed: {error}"),
                    Row::Unsure(error) => format!("vote not sure: {error}"),
                    Row::NotSent => "vote not sent".into(),
                });
            }
            out.join("\n")
        }
        Receipt::Vote(vote) => format!("Vote saved: {vote:?}"),
        Receipt::Thread(status) => format!("Thread set to {status:?}"),
        Receipt::Links(rows) => rows
            .iter()
            .map(|row| match row {
                Row::Done(id) => format!("item {id}: linked"),
                Row::Failed(error) => format!("failed: {error}"),
                Row::Unsure(error) => format!("not sure: {error}"),
                Row::NotSent => "not sent".into(),
            })
            .collect::<Vec<_>>()
            .join("\n"),
        Receipt::Pr(pr) => format!("Pull request {} ({})", pr.id, pr.url),
    }
}

pub fn write_ok(ctx: &Context, receipt: &Receipt) -> Result<(), String> {
    if ctx.format.json {
        ctx.format.data(&receipt_value(receipt))?;
    } else {
        ctx.format.line(&receipt_line(receipt));
    }
    Ok(())
}

pub fn write_error(error: WriteError) -> String {
    error.to_string()
}
