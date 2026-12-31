use std::path::PathBuf;

use clap::Subcommand;
use serde_json::json;
use xtstack_core::connectors::dispatch;
use xtstack_core::connectors::provider::item_name;
use xtstack_core::data::read_dispatch::{Data, Read};
use xtstack_core::dates::local_iso;
use xtstack_core::html::to_text;
use xtstack_core::model::WorkItem;

use crate::context::Context;
use crate::work_items::cmd_items_edit::{attach, comment, create, delete, delete_comment, download, edit_comment, restore, update};
use crate::work_items::cmd_items_list::{ItemListArgs, list, search};

#[derive(Subcommand, Debug)]
pub enum ItemCmd {
    /// Show one work item and its details (ID, KEY-12 of Jira, or URL)
    Show { id: String },
    /// List work items
    #[command(long_about = "List work items.\
\n\nFilters combine with AND; repeated or comma-separated values of the same filter combine with OR.\
\nBy default only open items assigned to you are listed. --all includes closed items and items \
assigned to anyone. --open still excludes closed items unless --state is given. Explicit \
--state and --assignee values replace the matching defaults. --query and --search ignore these filters.\
\n\nExamples:\n  xtstack item list --state Active --state Resolved --type Task --json\n  xtstack item list --assignee alice@example.com,bob@example.com --top 20\n  xtstack item list --tags backend,api --all --json")]
    List {
        /// Raw WIQL query; filters below are ignored with --query
        #[arg(long)]
        query: Option<String>,
        /// Search in title and description
        #[arg(long)]
        search: Option<String>,
        /// Only items assigned to you (the default)
        #[arg(long, conflicts_with = "all")]
        mine: bool,
        /// Drop the default open-only and assigned-to-me filters (see --open and --state)
        #[arg(long)]
        all: bool,
        /// Exclude closed and removed items (default unless --all; explicit --state takes precedence)
        #[arg(long)]
        open: bool,
        /// Only items in one of these states (repeatable or comma-separated; any state matches)
        #[arg(long, value_delimiter = ',', value_name = "STATE")]
        state: Vec<String>,
        /// Only items of one of these work item types (repeatable or comma-separated; any type matches)
        #[arg(long = "type", value_delimiter = ',', value_name = "TYPE")]
        kind: Vec<String>,
        /// Only items assigned to one of these people (repeatable or comma-separated; any assignee matches)
        #[arg(long, value_delimiter = ',', value_name = "ASSIGNEE")]
        assignee: Vec<String>,
        /// Only items in one of these iterations (repeatable or comma-separated; short names or full paths)
        #[arg(long, value_delimiter = ',', value_name = "ITERATION")]
        iteration: Vec<String>,
        /// Only items with any of these tags (repeatable or comma-separated)
        #[arg(long, value_delimiter = ',', value_name = "TAG")]
        tags: Vec<String>,
        /// Show at most this many items
        #[arg(long)]
        top: Option<usize>,
    },
    /// Search work items by words or ID
    Search {
        /// Words from the title or description, or a work item ID
        words: String,
        /// Show at most this many items
        #[arg(long)]
        top: Option<usize>,
    },
    /// Create a work item
    Create {
        /// Work item type, for example Task or Bug
        #[arg(long = "type")]
        kind: String,
        /// Work item title
        #[arg(long)]
        title: String,
        /// Description text or HTML (Markdown on GitHub and GitLab)
        #[arg(long)]
        description: Option<String>,
        /// Read the description from a file
        #[arg(long)]
        description_file: Option<PathBuf>,
        /// Parent work item ID
        #[arg(long)]
        parent: Option<u32>,
        /// Assignee email address or name
        #[arg(long)]
        assignee: Option<String>,
        /// Acceptance criteria text or HTML
        #[arg(long)]
        acceptance: Option<String>,
        /// Original estimate in hours
        #[arg(long)]
        estimate: Option<String>,
        /// Extra field as FIELD=VALUE (repeatable)
        #[arg(long, value_name = "FIELD=VALUE")]
        field: Vec<String>,
        /// Hyperlink URL to add (repeatable)
        #[arg(long)]
        hyperlink: Vec<String>,
    },
    /// Update fields and links of a work item
    Update {
        id: String,
        /// New title
        #[arg(long)]
        title: Option<String>,
        /// New state
        #[arg(long)]
        state: Option<String>,
        /// New assignee email address or name
        #[arg(long)]
        assignee: Option<String>,
        /// Field to change as FIELD=VALUE (repeatable)
        #[arg(long, value_name = "FIELD=VALUE")]
        field: Vec<String>,
        /// Parent work item ID to set
        #[arg(long)]
        parent: Option<u32>,
        /// Remove the parent link
        #[arg(long)]
        no_parent: bool,
        /// Hyperlink URL to add (repeatable)
        #[arg(long)]
        hyperlink: Vec<String>,
        /// Work item link as REL:ID (repeatable)
        #[arg(long, value_name = "REL:ID")]
        link: Vec<String>,
    },
    /// Add a comment to a work item
    Comment {
        id: String,
        /// Comment text (Markdown on GitHub and GitLab)
        #[arg(long)]
        text: Option<String>,
        /// Read the comment text from a file
        #[arg(long)]
        text_file: Option<PathBuf>,
        /// Treat the text as raw HTML
        #[arg(long)]
        html: bool,
    },
    /// Edit a comment written by the writing account
    EditComment {
        id: String,
        /// Comment ID to edit
        #[arg(long)]
        comment: u32,
        /// New comment text (Markdown on GitHub and GitLab)
        #[arg(long)]
        text: Option<String>,
        /// Read the new comment text from a file
        #[arg(long)]
        text_file: Option<PathBuf>,
    },
    /// Delete a comment written by the writing account
    DeleteComment {
        id: String,
        /// Comment ID to delete
        #[arg(long)]
        comment: u32,
    },
    /// Delete a work item to the Recycle Bin
    Delete {
        id: String,
        /// Must match the numeric work item ID
        #[arg(long)]
        confirm: Option<u32>,
    },
    /// Restore a work item from the Recycle Bin
    Restore { id: String },
    /// Attach files to a work item
    Attach {
        id: String,
        /// File to attach (repeatable)
        #[arg(long, required = true)]
        file: Vec<PathBuf>,
    },
    /// Download an attachment
    Download {
        id: String,
        /// Attachment file name (defaults when there is only one)
        #[arg(long)]
        name: Option<String>,
        /// Output file path
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Show the change history of a work item
    History { id: String },
}

pub fn run(command: ItemCmd, ctx: &Context) -> Result<(), String> {
    match command {
        ItemCmd::Show { id } => show(&id, ctx),
        ItemCmd::List { query, search, all, mine: _, open, state, kind, assignee, iteration, tags, top } => {
            let args = ItemListArgs { all, open, state, kind, assignee, iteration, tags };
            list(args, query, search, top, ctx)
        }
        ItemCmd::Search { words, top } => search(words, top, ctx),
        ItemCmd::Create {
            kind,
            title,
            description,
            description_file,
            parent,
            assignee,
            acceptance,
            estimate,
            field: fields,
            hyperlink,
        } => create(kind, title, description, description_file, parent, assignee, acceptance, estimate, fields, hyperlink, ctx),
        ItemCmd::Update { id, title, state, assignee, field: fields, parent, no_parent, hyperlink, link } => {
            update(id, title, state, assignee, fields, parent, no_parent, hyperlink, link, ctx)
        }
        ItemCmd::Comment { id, text, text_file, html } => comment(id, text, text_file, html, ctx),
        ItemCmd::EditComment { id, comment, text, text_file } => edit_comment(id, comment, text, text_file, ctx),
        ItemCmd::DeleteComment { id, comment } => delete_comment(id, comment, ctx),
        ItemCmd::Delete { id, confirm } => delete(id, confirm, ctx),
        ItemCmd::Restore { id } => restore(id, ctx),
        ItemCmd::Attach { id, file } => attach(id, file, ctx),
        ItemCmd::Download { id, name, out } => download(id, name, out, ctx),
        ItemCmd::History { id } => history(&id, ctx),
    }
}

pub fn resolve_item(ctx: &Context, typed: &str) -> Result<WorkItem, String> {
    let link = ctx.link_of(typed, false).ok_or_else(|| format!("{typed} is not a work item ID or URL"))?;
    let Data::Any(matches) = ctx.read(&Read::Any(link))? else { return Err("unexpected search reply".into()) };
    let mut items: Vec<WorkItem> = matches.items;
    if let Some(org) = &ctx.options.org {
        let org = crate::context::normalise_org(org).unwrap_or_else(|_| org.clone());
        items.retain(|i| i.org.eq_ignore_ascii_case(&org));
    }
    if let Some(account) = &ctx.options.account {
        items.retain(|i| i.account.eq_ignore_ascii_case(account));
    }
    if items.is_empty() {
        let detail =
            if matches.notes.is_empty() { "it was not found, or it is hidden from your accounts".into() } else { matches.notes.join("; ") };
        return Err(format!("work item {typed}: {detail}"));
    }
    if items.len() > 1 {
        let places: Vec<String> = items.iter().map(|i| format!("{} on {}", i.id, i.org)).collect();
        return Err(format!("{typed} matches several work items ({}); pass --org or --account", places.join(", ")));
    }
    Ok(items.remove(0))
}

fn show(id: &str, ctx: &Context) -> Result<(), String> {
    let item = resolve_item(ctx, id)?;
    let found = ctx.found()?;
    let detail = dispatch::item_detail(ctx.transport(), found.clone(), &item.reference())?;
    let form = match ctx.read(&Read::Form(item.reference()))? {
        Data::Form(form) => Some(*form),
        _ => None,
    };
    if ctx.format.json {
        let mut value = serde_json::to_value(&detail).map_err(|e| e.to_string())?;
        if let Some(form) = &form {
            value["fields"] = json!(form.fields);
            value["files"] = serde_json::to_value(&form.files).map_err(|e| e.to_string())?;
            value["markdown"] = json!(form.markdown);
            value["notes"] = json!(form.notes);
        }
        ctx.format.value(&value);
        return Ok(());
    }
    let w = &detail.item;
    ctx.format.line(&format!("{} {} [{}] {}", w.kind, item_name(&w.org, w.id), w.state, w.title));
    ctx.format.line(&format!("  org/project: {}", crate::context::named(&w.org, &w.project)));
    if !w.assigned_to.is_empty() {
        ctx.format.line(&format!("  assignee: {}", w.assigned_to));
    }
    if !w.iteration.is_empty() {
        ctx.format.line(&format!("  iteration: {}", w.iteration));
    }
    if !w.area.is_empty() {
        ctx.format.line(&format!("  area: {}", w.area));
    }
    if let Some(parent) = &detail.parent {
        ctx.format.line(&format!("  parent: {} {}", parent.id, parent.title));
    }
    if !detail.children.is_empty() {
        ctx.format.line("  children:");
        for child in &detail.children {
            ctx.format.line(&format!("    {} [{}] {}", child.id, child.state, child.title));
        }
    }
    if let Some(form) = &form {
        for (name, value) in &form.fields {
            let shown = display_field(name, value);
            if !value.is_empty() && !SKIP_FIELDS.contains(&name.as_str()) {
                ctx.format.line(&format!("  {name}: {shown}"));
            }
        }
        if !w.description_html.is_empty() {
            ctx.format.line("description:");
            ctx.format.line_always(&to_text(&w.description_html));
        }
        if !w.acceptance_html.is_empty() {
            ctx.format.line("acceptance criteria:");
            ctx.format.line_always(&to_text(&w.acceptance_html));
        }
        if !form.files.is_empty() {
            ctx.format.line("attachments:");
            for file in &form.files {
                ctx.format.line(&format!("  {} ({} bytes)", file.name, file.size));
            }
        }
    }
    if !detail.comments.is_empty() {
        ctx.format.line("comments:");
        for comment in &detail.comments {
            ctx.format.line(&format!("  [{}] {}: {}", local_iso(&comment.when), comment.author, to_text(&comment.body)));
        }
    }
    for note in &detail.errors {
        ctx.format.line(&format!("note: {note}"));
    }
    Ok(())
}

const SKIP_FIELDS: [&str; 10] = [
    "System.Title",
    "System.State",
    "System.WorkItemType",
    "System.AssignedTo",
    "System.IterationPath",
    "System.AreaPath",
    "System.Tags",
    "System.Description",
    "Microsoft.VSTS.Common.AcceptanceCriteria",
    "System.TeamProject",
];

fn history(id: &str, ctx: &Context) -> Result<(), String> {
    let item = resolve_item(ctx, id)?;
    let found = ctx.found()?;
    let detail = dispatch::item_detail(ctx.transport(), found, &item.reference())?;
    if ctx.format.json {
        ctx.format.data(&detail.history)?;
        return Ok(());
    }
    for entry in &detail.history {
        ctx.format.line(&format!("{} {}", local_iso(&entry.when), entry.author));
        for change in &entry.changes {
            let old = display_change(&change.field, &change.old);
            let new = display_change(&change.field, &change.new);
            ctx.format.line(&format!("  {}: {} -> {}", change.field, old, new));
        }
    }
    Ok(())
}

fn display_field(name: &str, value: &str) -> String {
    if value.get(10..11) != Some("T") {
        return value.to_owned();
    }
    if name.starts_with("Microsoft.VSTS.Scheduling.") {
        return value.get(..10).unwrap_or(value).to_owned();
    }
    local_iso(value)
}

fn display_change(field: &str, value: &str) -> String {
    if field.to_lowercase().ends_with("date") && value.get(10..11) == Some("T") {
        return value.get(..10).unwrap_or(value).to_owned();
    }
    display_field(field, value)
}
